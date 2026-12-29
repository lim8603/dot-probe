//! One robot's VDA 5050 channel: what the fleet asks of it becomes messages, and
//! what it says becomes the fleet's reports. No I/O and no clock of its own: the
//! caller hands in what arrived and the time, and sends what comes out.
//!
//! The standard's `order`, `instantActions` and `state` travel at most once (level 0
//! in MQTT). So nothing counts as arrived until the robot says so, and whatever the
//! robot has not confirmed goes out again.
//!
//! The adapter takes the fleet's handover for the robot, which has no place for one
//! in the standard: it keeps the layout, and reports it as the robot's only while the
//! robot has that map switched on.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use chrono::{DateTime, SecondsFormat};
use probe_fleet_interface::handover::{
    CANCELLED, INITIALIZING, LAYOUT_MISMATCH, NO_HANDOVER, PATH_DROPPED, PATH_REFUSED,
    REJOIN_MAX_OFF_AXIS_RAD, REJOIN_NEEDS_TURN, ROUTE_DIFFERS, ROUTE_UNKNOWN, ReclaimAction,
    SyncOrder, TAKEN_OVER,
};
use probe_fleet_interface::state::{AlarmGrade, AlarmRecovery, HeldRoute, HeldRouteReport};
use probe_fleet_interface::{
    AdapterAck, AdapterError, BUSY, BundleNotice, DispatchReceipt, EMERGENCY_STOP, InitRobot,
    Interrupt, LayoutRef, LayoutSlot, PoseAnswer, PoseGiven, PoseReceipt, PoseRefusal, PoseRefused,
    ReportedAlarm, RobotAnnounce, RobotStateUpdated, RobotTaskEvent, ScanMoment, ScanReport,
    SyncRobot, SyncScope, TaskSpec, route_hash,
};
use uuid::Uuid;

use crate::facts::Facts;
use crate::layout::Layout;
use crate::messages::{
    Action, ActionState, ActionStatus, ActiveEmergencyStop, Connection, ConnectionState,
    ErrorLevel, Factsheet, Header, InstantActions, OperatingMode, State,
};
use crate::order::{
    CutShort, LEAST_NODES, OrderBook, Outcome, Route, at_cancel_in, called_off_in, cancelled_by,
    charges_for_order, cut_short_in, cut_short_once_still, finished_in, gives_up_in,
    open_cancel_in,
};
use crate::pose::{Given, INITIALIZE_POSITION, initialize_position};
use crate::report::{Progress, has_map, robot_state, stands_on};
use crate::work::{CANCEL_ORDER, CHARGE, ORDER_ID, PICK, instant, task_actions};

/// How long a dispatch waits for the robot to say it holds the order.
pub const ANSWER_WITHIN: Duration = Duration::from_secs(10);
/// How long a message waits to be confirmed before it goes out again.
pub(crate) const AGAIN_AFTER: Duration = Duration::from_secs(2);
/// How old the last state may get before the robot is asked for one. The standard
/// lets a robot stay quiet for 30 s; the fleet takes one quiet for a few seconds for
/// lost.
const ASK_STATE_AFTER: Duration = Duration::from_secs(2);
/// How often a robot that sent no factsheet is asked for it.
const ASK_FACTS_AFTER: Duration = Duration::from_secs(5);
/// How long a cancel may go without the robot ending the order before an alarm says
/// so.
const CANCEL_WITHIN: Duration = Duration::from_secs(10);
/// How long a stop may go without the robot taking it before an alarm says so.
const STOP_WITHIN: Duration = Duration::from_secs(5);
/// How long a robot is heard with no stop asked for until one it has not taken is given
/// up. The fleet asks each second for as long as it wants a robot it hears stopped.
const STOP_LAPSES: Duration = Duration::from_secs(5);
/// The longest a robot may leave between two reports and be given work, wherever the fleet
/// takes one quiet for longer than that for lost only later: on its way it learns of each
/// release as late as it reports, and holds up those behind it.
const REPORTS_APART_AT_MOST: Duration = Duration::from_secs(10);
/// How much later than it may speak again a robot's report is in: it is asked for one at the
/// next look after that, and the question and the answer take a moment on their way.
const REPORT_ON_ITS_WAY: Duration = Duration::from_secs(1);
/// The longest a robot that is asked nothing says nothing, by the standard.
const SAYS_NOTHING_FOR: Duration = Duration::from_secs(30);
/// How long a robot may go unheard before the pause it is found in is taken for a
/// person's: one may have ended traffic's and set another meanwhile. A shorter break is
/// a dead spot, and calling a person for each would stop the site.
const UNHEARD: Duration = Duration::from_secs(10);
/// No message is on its way for longer.
const IN_FLIGHT: Duration = Duration::from_secs(30);
/// How many times the wait before asking again doubles for a robot that goes on
/// refusing: its list keeps an entry of each.
const DOUBLINGS: u32 = 4;
/// How many ended instant actions a robot may list before it is told to clear them:
/// it keeps every one until then, and each request for a state adds one.
const CLEAR_AFTER: usize = 10;
/// How many it may list while one of them is still to be read for what became of it. The
/// list travels with each state, which the broker takes only up to a size.
const CLEAR_ANYWAY: usize = 100;
/// Finished tasks the robot's reports go on naming.
const FINISHED_KEPT: usize = 8;
/// Orders that ended other than well whose end is not told again.
const GIVEN_UP_KEPT: usize = 8;
/// The longest time between two orders that a robot is granted, whatever its factsheet
/// says: with a longer one every robot behind it would stand that long at each release.
const ORDERS_APART_AT_MOST: Duration = Duration::from_mins(1);

/// The robot takes no work: its factsheet, which says what it can do, has not come.
pub const NO_FACTSHEET: &str = "VDA5050_NO_FACTSHEET";
/// The robot calls itself by another serial number than the one it is entered under.
pub const SERIAL_MISMATCH: &str = "VDA5050_SERIAL_MISMATCH";
/// The robot does not have the fleet's current map switched on.
pub const MAP_NOT_ENABLED: &str = "VDA5050_MAP_NOT_ENABLED";
/// The robot leaves so long between two reports that it is out of contact for the fleet most
/// of the time. On its way it would learn of each release late, and hold up those behind it.
pub const REPORTS_RARELY: &str = "VDA5050_REPORTS_RARELY";
/// The robot was told to give its order up and has not.
pub const CANCEL_UNANSWERED: &str = "VDA5050_CANCEL_UNANSWERED";
/// The robot says an emergency stop stands on it.
pub const EMERGENCY_STOPPED: &str = "VDA5050_EMERGENCY_STOPPED";
/// The fleet stopped the robot by a pause, the nearest the standard has to an
/// emergency stop. It goes on once the fleet resumes it.
pub const STOPPED_BY_PAUSE: &str = "VDA5050_STOPPED_BY_PAUSE";
/// The robot refused the pause of the fleet's emergency stop, or says nothing of it: it
/// may be driving.
pub const STOP_NOT_TAKEN: &str = "VDA5050_STOP_NOT_TAKEN";
/// The robot stands in a pause that a person set, or may have: only a person ends it.
pub const PAUSED_AT_ROBOT: &str = "VDA5050_PAUSED_AT_ROBOT";
/// The robot refused a pause of traffic's, or says nothing of it.
pub const PAUSE_NOT_TAKEN: &str = "VDA5050_PAUSE_NOT_TAKEN";
/// The fleet lets the robot go, and it stays in the fleet's pause.
pub const PAUSE_NOT_ENDED: &str = "VDA5050_PAUSE_NOT_ENDED";

/// Marks the id of a pause: for traffic, which the fleet itself ends.
const HOLD: &str = "hold";
/// Marks the id of a pause standing in for an emergency stop.
const STOP: &str = "stop";
/// Marks the id of the end of a pause.
const GO: &str = "go";
/// Marks the id of any other request.
const ASK: &str = "ask";
/// Marks the id of a request for the state of a robot that stands in a pause and does not say
/// so. The robot's list keeps it when it no longer keeps the pause: the next fleet run knows by
/// it that the robot stands in one.
const STOOD: &str = "stood";

/// The bytes of a layout by its hash; `None` when it is not at hand.
pub type Layouts = Arc<dyn Fn(&str) -> Option<Arc<[u8]>> + Send + Sync>;

/// The time a call is made at.
#[derive(Debug, Clone, Copy)]
pub struct Now {
    /// What waits are measured by.
    pub at: Instant,
    /// Unix ms, UTC: what messages are stamped with.
    pub wall_ms: i64,
}

/// What the caller is to pass on.
#[derive(Debug)]
pub enum Out {
    /// To the robot, on `order`.
    Order(Vec<u8>),
    /// To the robot, on `instantActions`.
    Instant(Vec<u8>),
    State(Box<RobotStateUpdated>),
    Event(RobotTaskEvent),
    Announce(Box<RobotAnnounce>),
}

/// The robot's answer to a dispatch, or that there is none.
type Answer = Result<AdapterAck, AdapterError>;

/// The way `task` has the robot drive, from where it stands.
fn way_of(task: &TaskSpec, state: &State, layout: &Layout, facts: &Facts) -> Result<Route, Answer> {
    let ids = match (&task.route[..], &task.equipment, &task.target) {
        ([], Some(step), _) => vec![step.contact_node.clone()],
        ([], None, Some(target)) => vec![target.place().to_owned()],
        (route, ..) => route.to_vec(),
    };
    let position = state.mobile_robot_position.as_ref();
    let Some(at) = position.filter(|p| p.localized) else {
        return Err(refused("the robot does not say where it is"));
    };
    let route = layout
        .route(&ids, Some((at.x, at.y)), facts)
        .map_err(|why| refused(&why))?;
    // Work with no way to it is done where the drive before it ended. Its order is released
    // whole and the fleet keeps no way clear for it, so it must not fetch a robot that people
    // moved meanwhile.
    if task.route.is_empty()
        && !ids
            .last()
            .is_some_and(|node| layout.stands_at(node, (at.x, at.y)))
    {
        return Err(refused(&format!(
            "the robot does not stand at `{}`, where its work is",
            ids.concat()
        )));
    }
    // Brought back onto the network, the robot must not turn on the spot where it stands.
    if task.rejoin && route.lead_in {
        let way = (route.nodes[1].y - at.y).atan2(route.nodes[1].x - at.x);
        let off = way - at.theta;
        if off.sin().atan2(off.cos()).abs() > REJOIN_MAX_OFF_AXIS_RAD {
            return Err(refused(REJOIN_NEEDS_TURN));
        }
    }
    Ok(route)
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "a refusal is an answer, as the port has it"
)]
fn refused(reason: &str) -> Answer {
    Ok(AdapterAck::Rejected {
        reason: reason.to_owned(),
    })
}

/// The order under way, and the fleet's side of it.
struct Job {
    task: Uuid,
    attempt: u32,
    order: OrderBook,
    /// The route as the fleet names it; `None` on an order taken up from the robot's
    /// report, which does not say the nodes behind it.
    held: Option<(HeldRoute, Vec<String>)>,
    /// The releases taken, as their number and the route index each reaches.
    releases: Vec<(u32, u32)>,
    sent_at: Option<Instant>,
    /// It went out to the robot, or was taken up from its report.
    out: bool,
    /// Where the dispatch's answer goes, until it is given.
    answer: Option<mpsc::Sender<Answer>>,
    answer_by: Instant,
    /// Why the order is being given up, as the fleet hears it once it is.
    ending: Option<String>,
    /// Since when the robot is told to give it up and does not come to the end of that. One
    /// that took the cancel drives on to its next node first, however long that is: the time
    /// counts from when it stands.
    ending_since: Option<Instant>,
    /// The same of a robot heard to be giving the order up as a run before told it to. That
    /// may never end, and this run asked for nothing.
    leaving_since: Option<Instant>,
    /// `ending` is what the robot said went wrong, and not the fleet's word.
    went_wrong: bool,
    /// Why the fleet wants the order given up, whether that went wrong first or not.
    called_off: Option<&'static str>,
    /// The robot said that a person has it, with the order given up for what went wrong.
    by_hand: bool,
}

/// An order that is over, with an ask for its end that named none and may still get to the
/// robot. It is asked for again until the robot is through with the last, and the robot gets
/// no other order meanwhile.
struct Past {
    task: Uuid,
    order: OrderBook,
    sent_at: Option<Instant>,
    /// Since when the robot could have answered.
    since: Instant,
}

impl Past {
    /// Whether the robot of `state` is through with the last ask.
    fn is_settled_in(&mut self, state: &State) -> bool {
        self.order.note_loose(state);
        !self.order.cancel_on_its_way()
    }
}

/// A pick the robot carried out: what a load it names once aboard is read as.
struct Picked {
    order_id: String,
    task: Uuid,
    attempt: u32,
}

impl Picked {
    /// What `state` says was read of this pick's payload: the id of the one load
    /// aboard. The standard does not say which load an action took on, so with
    /// more than one, or once the robot is on another order, nothing is read. An
    /// empty id is a load not identified yet.
    fn reading(&self, state: &State) -> Option<ScanReport> {
        let [load] = state.loads.as_deref()? else {
            return None;
        };
        let id = load.load_id.as_ref().filter(|id| !id.is_empty())?;
        (state.order_id == self.order_id).then(|| ScanReport {
            task_id: self.task,
            attempt: self.attempt,
            slot: None,
            id: Some(id.clone()),
            source: None,
            tries: 0,
            moment: ScanMoment::Seated,
        })
    }
}

/// A pause or its end, until the robot lists it.
struct Asked {
    action: Action,
    sent_at: Instant,
}

/// The pause, or end of one, asked for last.
struct LastAsk {
    id: String,
    at: Instant,
    refused: bool,
}

/// A pause taken back before the robot listed it: it may have got there.
struct TakenBack {
    id: String,
    /// The number of the last action made by then: any after it went out later.
    after: u64,
    at: Instant,
}

/// The fleet's emergency stop on the robot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stop {
    None,
    /// Asked for; the robot has not said a word of it.
    Asked,
    /// The robot stands in it, or brakes for it. The fleet ends it once it let go of it
    /// ([`RobotLink::release_stop`]), and a person at the robot at any time.
    Stands,
    /// The robot refused it. Asked for again for as long as the fleet wants it.
    Refused,
    /// Wanted no more, and not known whether it got to the robot.
    TakenBack,
}

/// One robot's channel. See the module.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each holds of the robot or not, apart from the others"
)]
pub struct RobotLink {
    robot_id: Uuid,
    /// The serial the robot is entered under.
    serial: String,
    /// How long the fleet lets the robot stay silent before it takes it for lost.
    offline_after: Duration,
    /// Stands for the robot's boot, which the standard does not tell: one for the
    /// life of this channel. A robot that restarted shows it by the order it lost.
    boot_id: String,
    /// How often it may have restarted meanwhile (see [`Self::note_boot`]).
    untold_boots: u32,
    /// Its connection changed since its last state.
    link_changed: bool,
    layouts: Layouts,

    /// Who the robot says it is: every message to it repeats it.
    named: Option<(String, String)>,
    online_since: Option<Instant>,
    facts: Option<Facts>,
    asked_facts: Option<Instant>,
    state: Option<State>,
    heard: Option<Instant>,
    asked_state: Option<Instant>,
    cleared: Option<Instant>,

    sync_order: SyncOrder,
    /// The fleet run whose handover the robot has.
    epoch: Option<String>,
    /// The robot connected again since the last handover.
    rejoined: bool,
    current: Option<BundleNotice>,
    next: Option<BundleNotice>,
    active: Option<Layout>,
    ready: Option<Layout>,

    job: Option<Job>,
    past: Option<Past>,
    /// Since when the robot is kept from its next order by a cancel it lists alone (see
    /// [`Self::cancel_for_any_in`]).
    kept_since: Option<Instant>,
    finished: VecDeque<Uuid>,
    /// The last pick carried out, until the next dispatch.
    picked: Option<Picked>,
    pause: Option<Asked>,
    stop: Stop,
    /// Since when a stop the robot has not taken is asked for.
    stop_since: Option<Instant>,
    /// The fleet let go of its last stop, and the robot has not gone on since: a resume
    /// ends that stop's pause too, and any only once nothing stands in the robot's way.
    released: bool,
    /// When the robot was first heard after the fleet last asked for a stop.
    unwanted_since: Option<Instant>,
    /// The pauses known to be over: the last number of each fleet run.
    over: BTreeMap<String, u64>,
    /// The robot is there: it said it connected, or lists what was asked of it since it
    /// left. What it says before that it may have kept from while it was away.
    connected: bool,
    /// The number of the last action made when the robot left.
    away_after: u64,
    /// When it was first heard since, though it did not say it connected.
    away_since: Option<Instant>,
    /// When the robot last said how it stands.
    known: Option<Instant>,
    /// The robot gave a state since it connected.
    said: bool,
    /// Traffic wants the robot to drive: a pause of traffic's it reports is ended,
    /// however late the pause got to it.
    let_go: bool,
    /// The robot stands in a pause the fleet did not ask for: a person set it, and
    /// only a person ends it.
    by_person: bool,
    /// The pause the robot stands in was found after it went unheard.
    in_doubt: bool,
    /// Since when the robot brakes for such a pause, which only a person ends.
    brakes_since: Option<Instant>,
    /// The robot has said whether it is paused: that it leaves this out says that it is not.
    says_paused: bool,
    /// Traffic wants the robot to stand once the pause it stands in is over, which is
    /// not traffic's.
    owes_hold: bool,
    last_ask: Option<LastAsk>,
    /// How often in a row the robot refused what `last_ask` is for.
    refusals: u32,
    taken_back: Option<TakenBack>,
    /// When the robot was last asked for a word that shows what got to it before.
    asked_after: Option<Instant>,
    /// The end of a pause that a pause after it took the place of before the robot listed
    /// it: it may have got there.
    passed_go: Option<Asked>,
    /// That end of a pause, told again, and the last pause asked for by then: which of the
    /// two the robot did last does not show in its list.
    told_again: Option<(String, u64)>,
    /// Since when the robot is asked to stand for traffic and has not.
    hold_since: Option<Instant>,
    /// Whether the robot stands in a pause of traffic's that this run read in its list,
    /// which may be cleared since.
    stands_for_traffic: bool,
    /// Since when the robot is asked to leave traffic's pause and has not.
    go_since: Option<Instant>,
    /// The orders that ended last other than well, the latest last. More than one: a robot
    /// that never got the orders after the one it gave up names that one still.
    given_up: VecDeque<String>,
    /// Where a person last said the robot stands, until it answers.
    given: Option<Given>,
    /// The order the fleet called off when the robot had let it go, and nobody had been
    /// told yet.
    called_off: Option<String>,

    orders_sent: u32,
    /// When the last order or update went to the robot, or the first report of one of a run
    /// before came in: when that one went is not told.
    ordered_at: Option<Instant>,
    instants_sent: u32,
    actions_made: u64,
}

impl std::fmt::Debug for RobotLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RobotLink")
            .field("robot_id", &self.robot_id)
            .field("serial", &self.serial)
            .finish_non_exhaustive()
    }
}

impl RobotLink {
    #[must_use]
    pub fn new(robot_id: Uuid, serial: impl Into<String>, layouts: Layouts) -> Self {
        Self {
            robot_id,
            serial: serial.into(),
            offline_after: REPORTS_APART_AT_MOST,
            // In the order of the fleet's runs, which the robot's list does not tell.
            boot_id: Uuid::now_v7().to_string(),
            untold_boots: 0,
            link_changed: false,
            layouts,
            named: None,
            online_since: None,
            facts: None,
            asked_facts: None,
            state: None,
            heard: None,
            asked_state: None,
            cleared: None,
            sync_order: SyncOrder::default(),
            epoch: None,
            rejoined: false,
            current: None,
            next: None,
            active: None,
            ready: None,
            job: None,
            past: None,
            kept_since: None,
            finished: VecDeque::new(),
            picked: None,
            pause: None,
            stop: Stop::None,
            stop_since: None,
            released: false,
            unwanted_since: None,
            over: BTreeMap::new(),
            connected: false,
            away_after: 0,
            away_since: None,
            known: None,
            said: false,
            let_go: false,
            by_person: false,
            in_doubt: false,
            brakes_since: None,
            says_paused: false,
            owes_hold: false,
            last_ask: None,
            refusals: 0,
            taken_back: None,
            asked_after: None,
            passed_go: None,
            told_again: None,
            hold_since: None,
            stands_for_traffic: false,
            go_since: None,
            given_up: VecDeque::new(),
            given: None,
            called_off: None,
            orders_sent: 0,
            ordered_at: None,
            instants_sent: 0,
            actions_made: 0,
        }
    }

    /// The fleet lets the robot stay silent for `offline_after`, from now on.
    pub const fn set_offline_after(&mut self, offline_after: Duration) {
        self.offline_after = offline_after;
    }

    /// The time between two reports from which on a robot is given no work: asked for its
    /// state, it may still be unheard as long as one that is gone.
    fn too_far_apart(&self) -> Duration {
        self.offline_after.min(REPORTS_APART_AT_MOST)
    }

    /// Whether the robot leaves so long between two reports that one of them may be in only
    /// after the fleet took it for lost.
    fn reports_rarely(&self) -> bool {
        self.ask_pace() + REPORT_ON_ITS_WAY > self.too_far_apart()
    }

    /// The time within which the robot's next report is in, with nothing wrong. Off the broker
    /// it is no longer than for any robot.
    #[must_use]
    pub fn reports_within(&self) -> Duration {
        let apart = if self.online_since.is_some() {
            self.reports_apart()
        } else {
            ASK_STATE_AFTER
        };
        apart + REPORT_ON_ITS_WAY
    }

    /// The longest between two reports: as long as it is before the robot is asked for one, and
    /// what the standard leaves it where it may not be asked.
    fn reports_apart(&self) -> Duration {
        let asked = self.state.as_ref().is_none_or(takes_requests);
        let least = if asked {
            Duration::ZERO
        } else {
            SAYS_NOTHING_FOR
        };
        self.ask_pace().max(least)
    }

    // --- what the robot says -----------------------------------------------------

    /// Takes a message the robot published on `topic`, the last part of its name.
    /// One that cannot be read is logged and left.
    pub fn hear(&mut self, topic: &str, payload: &[u8], now: Now) -> Vec<Out> {
        let mut out = Vec::new();
        let read = match topic {
            "connection" => serde_json::from_slice::<Connection>(payload)
                .map(|m| self.hear_connection(&m, now, &mut out)),
            "factsheet" => serde_json::from_slice::<Factsheet>(payload)
                .map(|m| self.hear_factsheet(&m, now, &mut out)),
            "state" => {
                serde_json::from_slice::<State>(payload).map(|m| self.hear_state(m, now, &mut out))
            }
            _ => Ok(()),
        };
        if let Err(e) = read {
            tracing::warn!(robot = %self.serial, %topic, error = %e, "a VDA5050 message could not be read");
        }
        out
    }

    fn hear_connection(&mut self, message: &Connection, now: Now, out: &mut Vec<Out>) {
        self.name(&message.header);
        self.link_changed = true;
        self.connected = message.connection_state == ConnectionState::Online;
        // A person may do anything to it before it is heard again.
        self.said = false;
        self.unwanted_since = None;
        if self.connected {
            // The link may have dropped and come back with the last will still on its
            // way, so every one of these is a robot that connected.
            self.online_since = Some(now.at);
            self.rejoined = true;
            self.asked_state = None;
            self.asked_facts = None;
            self.announce(now, out);
        } else {
            self.online_since = None;
            self.away_after = self.actions_made;
            self.away_since = None;
        }
    }

    fn hear_factsheet(&mut self, message: &Factsheet, now: Now, out: &mut Vec<Out>) {
        self.name(&message.header);
        let facts = Facts::of(message);
        if self.facts.as_ref() != Some(&facts) {
            self.facts = Some(facts);
            self.announce(now, out);
        }
    }

    fn hear_state(&mut self, mut state: State, now: Now, out: &mut Vec<Out>) {
        self.says_paused |= state.paused.is_some();
        if !self.says_paused {
            state.paused = Some(self.pause_by_its_list(&state));
        }
        self.name(&state.header);
        let gap = self.unheard(now) && !self.said_nothing_since(&state);
        let taken_over = self.may_be_taken_over(&state, gap);
        self.note_boot(&state, now);
        self.online_since.get_or_insert(now.at);
        self.heard = Some(now.at);
        self.asked_state = None;
        self.pause
            .take_if(|asked| status_of(&state, &asked.action.action_id).is_some());
        // The pause that took its place got there after it, if it got there.
        let last = self.last_ask.as_ref();
        if last.is_some_and(|last| status_of(&state, &last.id).is_some()) {
            self.passed_go = None;
        }
        if !self.connected {
            let since = *self.away_since.get_or_insert(now.at);
            self.connected = self.lists_later(&state, self.away_after)
                || now.at.saturating_duration_since(since) >= IN_FLIGHT;
        }
        // Messages keep their order: with a later one on the robot, one it does not list
        // never got there.
        let settled = self.taken_back.as_ref().is_some_and(|back| {
            status_of(&state, &back.id).is_some()
                || self.lists_later(&state, back.after)
                || self.connected && now.at.saturating_duration_since(back.at) >= IN_FLIGHT
        });
        if settled {
            self.taken_back = None;
        }
        self.given.take_if(|given| given.read(&state));
        self.note_refusal(&state);
        self.note_over(&state);
        self.note_stop(&state, now);
        self.said = self.connected;
        if self.said {
            let brakes = !state.is_paused() && pauses(&state);
            self.in_doubt = (state.is_paused() || brakes) && (self.in_doubt || gap);
            if brakes && self.in_doubt {
                self.brakes_since.get_or_insert(now.at);
            } else {
                self.brakes_since = None;
            }
            self.known = Some(now.at);
            self.unwanted_since.get_or_insert(now.at);
        }
        self.note_pause(&state, now);
        if self.said {
            self.settle_pause(&state, now, out);
        }
        // It drives one sent before by another way. That is the order taken up below, and the
        // fleet asks no more of the new one.
        if let Some(job) = self.job.take_if(|job| job.goes_another_way_in(&state))
            && let Some(answer) = job.answer
        {
            tracing::info!(robot = %self.serial, task = %job.task, "the robot drives an order sent before, by another way");
            let _ = answer.send(refused(ROUTE_DIFFERS));
        }
        if self.job.is_none()
            && self.goes_on_in(&state)
            && let Some(order) = OrderBook::resumed(&state)
            && let Some((task, attempt)) = crate::order::task_of(order.id())
        {
            tracing::info!(robot = %self.serial, %task, "an order taken up from the robot's report");
            self.ordered_at.get_or_insert(now.at);
            self.job = Some(Job {
                task,
                attempt,
                order,
                held: None,
                releases: Vec::new(),
                sent_at: None,
                out: true,
                answer: None,
                answer_by: now.at,
                ending: None,
                ending_since: None,
                leaving_since: None,
                went_wrong: false,
                called_off: None,
                by_hand: false,
            });
        }
        self.past.take_if(|past| past.is_settled_in(&state));
        self.read_order(&state, taken_over, gap, now, out);
        if let Some(job) = &mut self.job {
            job.note_leaving(&state, now);
        }
        // Heard of only after the stop, which ends every order.
        if self.stopped()
            && !self.take_back_unsent(EMERGENCY_STOP)
            && let Some(job) = &mut self.job
        {
            job.call_off(EMERGENCY_STOP, now);
        }
        self.read_end_unheard(&state, taken_over, out);
        self.note_kept(&state, now);
        self.state = Some(state);
        self.switch_layout();
        self.learn_way();
        self.go_on(now, out);
        self.report(now, out);
    }

    /// Whether the robot of `state`, which never said whether it is paused, is, by what it
    /// lists of the pauses the fleet asked for: through with one the robot stands and is
    /// paused, and through with the end of one it is not. What was read stays with the list
    /// cleared, and for the next fleet run too (see [`STOOD`]).
    ///
    /// A pause ended by another than the fleet does not show there. The robot is out of it
    /// once it drives, or its key is back on automatic after a person had it: they are the
    /// only one who ends a pause the fleet may not.
    fn pause_by_its_list(&self, state: &State) -> bool {
        let last = self.state.as_ref();
        let was = last.is_some_and(State::is_paused);
        let set_off = last.is_none_or(|last| !last.driving) && state.driving;
        let given_back = last.is_some_and(by_hand) && !by_hand(state);
        if (was || last.is_none()) && (set_off || given_back) {
            return false;
        }
        let listed = state.instant_action_states.iter();
        let done = listed
            .filter(|a| through_with_pause(a) && !self.is_over(a))
            .filter_map(|a| {
                let (run, number) = asked_as(&a.action_id, &[HOLD, STOP, GO, STOOD])?;
                let ours = run == self.boot_id;
                // This run has what it read, and one of its own may be from before it changed.
                (!ours || !is_for(&a.action_id, STOOD)).then_some(((ours, run, number), a))
            });
        done.max_by(|(a, _), (b, _)| a.cmp(b))
            .map_or(was, |(_, a)| !is_for(&a.action_id, GO))
    }

    /// Whether the robot of `state` is still at the order it names, so that it is taken up.
    ///
    /// An order let go of for a cancel it is still at is not over: the fleet asks for that
    /// cancel once more, and one refused would make it forget why it was sent. One whose end
    /// was told is: what is left of its cancels is kept beside it (see [`Past`]). Started late,
    /// one told to be over is taken up all the same.
    fn goes_on_in(&self, state: &State) -> bool {
        under_way(state)
            || charges_for_order(state)
            || at_cancel_in(state) && !self.told_end_of(&state.order_id)
    }

    /// Whether this run has told the fleet how the order of this id ended.
    fn told_end_of(&self, order_id: &str) -> bool {
        let past = self.past.as_ref();
        past.is_some_and(|past| past.order.id() == order_id)
            || self.is_given_up(order_id)
            || crate::order::task_of(order_id)
                .is_some_and(|(task, _)| self.finished.contains(&task))
    }

    /// The cancel in the list of `state` that would end the robot's next order, whichever it
    /// was sent for: the robot is not through with it and takes no order id with one. The robot
    /// tells of those this run did not send, or no longer keeps (see [`Past`]).
    fn cancel_for_any_in<'a>(&self, state: &'a State) -> Option<&'a ActionState> {
        let unnamed = self.facts.is_some() && !self.names_order();
        open_cancel_in(state).filter(|_| unnamed)
    }

    /// Takes back an order not sent yet that such a cancel would end, and notes since when the
    /// robot stands without work for one. The time does not run while something else keeps the
    /// robot busy: it drives to its next node with the cancel first, and a person who has it
    /// sees to it.
    fn note_kept(&mut self, state: &State, now: Now) {
        let mut kept = self.cancel_for_any_in(state).is_some();
        if kept {
            self.take_back_unsent(BUSY);
        }
        kept &= takes_requests(state) && !under_way(state) && !state.driving;
        kept &= self.job.as_ref().is_none_or(|job| !job.order.taken());
        self.kept_since = kept.then(|| self.kept_since.unwrap_or(now.at));
    }

    /// Reads how the order the robot still names ended while no fleet ran, so that no order
    /// here told of it.
    fn read_end_unheard(&mut self, state: &State, taken_over: bool, out: &mut Vec<Out>) {
        if self.job.is_none() && !self.is_given_up(&state.order_id) {
            if let Some(task) = finished_in(state) {
                self.note_finished(task);
                self.note_picked_unheard(state, task);
            } else if let Some((task_id, attempt, how)) = cut_short_in(state)
                && !self.finished.contains(&task_id)
            {
                self.note_given_up(&state.order_id);
                let called_off = self.called_off.take_if(|id| *id == state.order_id);
                let error = if self.stopped() {
                    EMERGENCY_STOP
                } else if how == CutShort::Told || called_off.is_some() {
                    CANCELLED
                } else if let CutShort::Charge(why) = &how {
                    why
                } else if taken_over {
                    TAKEN_OVER
                } else if self.stopped_itself(state) {
                    EMERGENCY_STOP
                } else if !called_off_in(state) {
                    // Nobody heard it let the order go. The standard has a robot do that of
                    // itself for a person alone.
                    TAKEN_OVER
                } else {
                    PATH_DROPPED
                };
                tracing::info!(robot = %self.serial, task = %task_id, error, "the robot gave an order up while no fleet heard it");
                out.push(Out::Event(RobotTaskEvent::TaskFailed {
                    robot_id: self.robot_id,
                    task_id,
                    error: error.to_owned(),
                    handshake: None,
                    door: None,
                    attempt,
                }));
            }
        }
    }

    /// Whether a person may have taken the robot over by the time of `state`, so that an
    /// order it let go of itself is one it cleared for that. It says so now or did in the
    /// state before; it names no last node, as one moved by hand; or there was a `gap` in
    /// what was heard of it, so long that the switch may have been turned and turned back,
    /// whether the order had been heard of before or was taken in that time. The last two are
    /// guesses: an emergency stop of its own, which it does say, comes before them.
    fn may_be_taken_over(&self, state: &State, gap: bool) -> bool {
        let last = self.state.as_ref();
        let same_order = last.is_some_and(|last| last.order_id == state.order_id);
        // One that took an order was on a node of it.
        let moved = state.last_node_id.is_empty() && !state.order_id.is_empty();
        by_hand(state)
            || last.is_some_and(by_hand)
            || !self.stopped_itself(state)
                && (moved && (same_order || last.is_none()) || last.is_some() && gap)
    }

    /// Whether the robot stands in an emergency stop of its own by `state`, or did by the
    /// state before: an order it let go of in between ended for that, and not on its way.
    fn stopped_itself(&self, state: &State) -> bool {
        let stop = |state: &State| state.safety_state.active_emergency_stop;
        let mut states = std::iter::once(state).chain(&self.state);
        states.any(|state| stop(state) != ActiveEmergencyStop::None)
    }

    /// Counts that the robot may have restarted between its last state and `state`, which
    /// the standard gives no word for: it starts up, counts its states anew, or connected
    /// again after longer than a dead spot takes. The last looks the same for one that drove
    /// on out of reach, so what this is read for must hold for that one too. `boot_id`
    /// stands: what the fleet handed over and sent a robot that never went off is still
    /// good.
    fn note_boot(&mut self, state: &State, now: Now) {
        let link_changed = std::mem::replace(&mut self.link_changed, false);
        let Some(last) = &self.state else {
            return;
        };
        let starts = |state: &State| state.operating_mode == OperatingMode::Startup;
        if starts(state) && !starts(last)
            || state.header.header_id < last.header.header_id
            || link_changed && self.unheard(now)
        {
            self.untold_boots += 1;
        }
    }

    /// Notes whether the robot refused the pause, or end of one, asked for last.
    fn note_refusal(&mut self, state: &State) {
        // What it refused under one mode it may take under another.
        let before = self.state.as_ref().map(|state| state.operating_mode);
        if before.is_some_and(|mode| mode != state.operating_mode) {
            self.refusals = 0;
        }
        let Some(last) = &mut self.last_ask else {
            return;
        };
        match status_of(state, &last.id) {
            Some(ActionStatus::Failed) if !last.refused => {
                last.refused = true;
                self.refusals += 1;
                self.owes_hold |= !self.let_go && is_for(&last.id, HOLD);
            }
            Some(ActionStatus::Finished) => self.refusals = 0,
            _ => {}
        }
    }

    /// Whether the robot refused what was last asked for, that being `why`.
    fn refused_last(&self, why: &str) -> bool {
        let last = self.last_ask.as_ref();
        last.is_some_and(|last| last.refused && is_for(&last.id, why))
    }

    /// Whether to wait before asking for `why` again, the robot having refused it. Longer
    /// each time, but for the stop: what kept the robot from it may be over at any time.
    fn waits_to_ask(&self, why: &str, now: Now) -> bool {
        let doublings = match why {
            STOP => 0,
            _ => self.refusals.saturating_sub(1).min(DOUBLINGS),
        };
        let after = AGAIN_AFTER * 2_u32.pow(doublings);
        self.refused_last(why)
            && self
                .last_ask
                .as_ref()
                .is_some_and(|last| now.at.saturating_duration_since(last.at) < after)
    }

    /// Notes which of the pauses the robot lists are over: those it lists while it is not
    /// paused.
    ///
    /// The first report a fleet run hears may list a stop of an earlier run. It was over
    /// if a run after that one has since asked for a pause of traffic's, or the end of
    /// one, which no run does while a stop stands. A stop that turns up later was on its
    /// way, and stands whatever its number.
    fn note_over(&mut self, state: &State) {
        let listed = || state.instant_action_states.iter();
        let first = self.state.is_none();
        let later_run = |run: &str| {
            listed()
                .filter(|a| a.action_status != ActionStatus::Failed)
                .filter_map(|a| asked_as(&a.action_id, &[HOLD, GO]))
                .any(|(other, _)| other > run)
        };
        let over = listed()
            .filter(|a| through_with_pause(a))
            .filter(|a| {
                let stop = asked_as(&a.action_id, &[STOP]);
                !state.is_paused() || first && stop.is_some_and(|(run, _)| later_run(run))
            })
            .filter_map(|a| asked_as(&a.action_id, &[HOLD, STOP, STOOD]));
        for (run, number) in over {
            let last = self.over.entry(run.to_owned()).or_default();
            *last = number.max(*last);
        }
        // Taken for the last the robot did: should it have been the pause after all, a
        // person is called to end it.
        let done = |(id, _): &mut (String, u64)| {
            status_of(state, id).is_some_and(|status| status == ActionStatus::Finished)
        };
        if let Some((_, number)) = self.told_again.take_if(done) {
            let last = self.over.entry(self.boot_id.clone()).or_default();
            *last = number.max(*last);
        }
    }

    /// Whether a pause the robot lists is known to be over.
    fn is_over(&self, listed: &ActionState) -> bool {
        ended(listed.action_status)
            && asked_as(&listed.action_id, &[HOLD, STOP, STOOD])
                .is_some_and(|(run, number)| self.over.get(run).is_some_and(|last| *last >= number))
    }

    /// Follows the emergency stop on the robot. Until the robot lists the pause asked
    /// for, what it says is from before the stop. From then on the stop stands while
    /// the robot is paused or brakes for it, and is over once it is neither.
    ///
    /// So a fleet that just started learns of a stop of a run before.
    fn note_stop(&mut self, state: &State, now: Now) {
        let asked = self.pause.as_ref();
        if asked.is_some_and(|asked| is_for(&asked.action.action_id, STOP)) {
            return;
        }
        let mut listed = state.instant_action_states.iter();
        let stands = listed.any(|a| {
            is_for(&a.action_id, STOP)
                && a.action_status != ActionStatus::Failed
                && (state.is_paused() || !ended(a.action_status))
                && !self.is_over(a)
                // While a stop stands, its run asks for no pause of traffic's nor its end.
                && last_of_its_run(state, &a.action_id)
        });
        // A stop that stands may be cleared from the list, but not refused after all.
        let listed = state.instant_action_states.iter();
        let mut stops = listed.filter(|a| is_for(&a.action_id, STOP)).peekable();
        let refused =
            stops.peek().is_some() && stops.all(|a| a.action_status == ActionStatus::Failed);
        if stands {
            self.stop = Stop::Stands;
            // Until it stands in it, it is one the robot has yet to take.
            if state.is_paused() {
                self.stop_since = None;
            } else {
                self.stop_since.get_or_insert(now.at);
            }
        } else if self.stop == Stop::Stands && self.went_on(state) {
            // Still paused, it stands in one a person set since.
            self.stop = Stop::None;
        } else if self
            .taken_back
            .as_ref()
            .is_some_and(|b| is_for(&b.id, STOP))
        {
            self.stop = Stop::TakenBack;
        } else if !matches!(self.stop, Stop::None | Stop::TakenBack) && self.refused_last(STOP) {
            self.stop = Stop::Refused;
        } else if self.stop != Stop::Stands || !state.is_paused() || refused {
            self.stop = Stop::None;
            self.stop_since = None;
        }
    }

    /// Notes whose pause the robot stands in. The standard has one pause for all who
    /// ask, so one a person sets while traffic's stands cannot be told from it.
    fn note_pause(&mut self, state: &State, now: Now) {
        let by_traffic = self.held_by_traffic(state);
        if !state.is_paused() {
            self.by_person = false;
        } else if (!by_traffic || self.in_doubt) && !matches!(self.stop, Stop::Asked | Stop::Stands)
        {
            self.by_person = true;
        }
        // What is not on the robot yet would be taken for the reason it stands, or end
        // the pause.
        if self.by_person && self.take_back(HOLD, now) {
            self.owes_hold = true;
        }
        if state.is_paused() {
            self.hold_since = None;
        } else if by_traffic && !self.let_go {
            self.hold_since.get_or_insert(now.at);
        }
        self.stands_for_traffic =
            state.is_paused() && by_traffic && !self.by_person && !self.in_doubt && !self.stopped();
        if self.by_person || !by_traffic && !self.ends_stop() {
            self.pause.take_if(|p| is_for(&p.action.action_id, GO));
            self.passed_go = None;
            self.go_since = None;
        }
        if self.let_go && !state.is_paused() && !self.stopped() {
            self.released = false;
        }
        if !self.may_go(state) || state.safety_state.field_violation {
            self.go_since = None;
        }
        if !takes_requests(state) {
            self.hold_since = None;
        }
    }

    /// Whether the fleet may end the robot's pause by what `state` says, told the first time or
    /// again. Its mode has to let it: elsewhere a person has taken it over, and may stand by
    /// it. A stop of the fleet's ends on automatic alone, and with no stop or fault of the
    /// robot's own. See ADR-088.
    fn may_go(&self, state: &State) -> bool {
        if self.released {
            state.operating_mode == OperatingMode::Automatic && free_to_go(state)
        } else {
            drives_itself(state)
        }
    }

    /// Whether `action`, a pause of traffic's or the end of one, is to wait for the robot or a
    /// person at it (see [`Self::may_go`]). A stop does not.
    fn is_kept_back(&self, action: &Action) -> bool {
        self.state.as_ref().is_some_and(|state| {
            is_for(&action.action_id, GO) && !self.may_go(state)
                || is_for(&action.action_id, HOLD) && !takes_requests(state)
        })
    }

    /// Counts the time in which the robot is asked to leave the pause and has not. While
    /// something is in its protective field it may not drive, whether it left the pause or not.
    fn count_going(&mut self, state: &State, now: Now) {
        if !state.safety_state.field_violation {
            self.go_since.get_or_insert(now.at);
        }
    }

    /// Whether the end of a pause the robot was asked for last is done.
    fn went_on(&self, state: &State) -> bool {
        self.last_ask.as_ref().is_some_and(|last| {
            is_for(&last.id, GO) && status_of(state, &last.id) == Some(ActionStatus::Finished)
        })
    }

    /// Whether the pause of the fleet's emergency stop is to end: the fleet let go of the
    /// stop and resumed the robot since. Not one whose pause may be a person's by now.
    fn ends_stop(&self) -> bool {
        self.stop == Stop::Stands
            && self.released
            && self.let_go
            && !self.by_person
            && !self.in_doubt
    }

    /// Whether the robot stands in the pause of a stop the fleet let go of, and a person may
    /// have set one since: they end it.
    fn stop_in_doubt(&self) -> bool {
        self.stop == Stop::Stands && self.released && self.in_doubt
    }

    /// Takes back the pause asked for as `why` if the robot has not listed it, and says
    /// whether there was one.
    fn take_back(&mut self, why: &str, now: Now) -> bool {
        let asked = self.pause.take_if(|p| is_for(&p.action.action_id, why));
        let there_was = asked.is_some();
        if let Some(asked) = asked {
            self.taken_back = Some(TakenBack {
                id: asked.action.action_id,
                after: self.actions_made,
                at: now.at,
            });
            self.asked_after = None;
        }
        there_was
    }

    /// Gives up a stop the robot has not taken: the fleet wants none now. Should it have
    /// got to the robot, the robot's list brings it back.
    fn let_stop_go(&mut self, now: Now) {
        if matches!(self.stop, Stop::Asked | Stop::Refused) {
            self.stop = if self.take_back(STOP, now) {
                Stop::TakenBack
            } else {
                Stop::None
            };
            self.stop_since = None;
        }
    }

    /// Asks for what traffic wants and the robot does not do yet.
    fn settle_pause(&mut self, state: &State, now: Now, out: &mut Vec<Out>) {
        let ends_stop = self.ends_stop();
        if self.stopped() && !ends_stop || self.pause.is_some() || self.unheard(now) {
            return;
        }
        let leaving = leaves(state);
        let ours = ends_stop || self.held_by_traffic(state);
        if self.let_go && !self.by_person && !self.in_doubt && ours {
            if !self.may_go(state) {
                return;
            }
            self.count_going(state, now);
            if !leaving && !self.waits_to_ask(GO, now) {
                self.ask_pause("stopPause", GO, now, out);
            }
        } else if self.owes_hold && !state.is_paused() && takes_requests(state) {
            self.hold(true, now, out);
        }
    }

    /// Whether the pause the robot stands in, or still brakes for, is one of traffic's:
    /// the last pause, or end of one, that any fleet run asked for and the robot did not
    /// refuse. The end of one counts once it is done: until then the robot may refuse it.
    /// The standard promises no order of the list, so the ids tell which was last. A
    /// pause a person set at the robot is not listed.
    fn held_by_traffic(&self, state: &State) -> bool {
        let listed = state.instant_action_states.iter();
        let ours = listed
            .filter(|a| match a.action_status {
                ActionStatus::Failed => false,
                ActionStatus::Finished => true,
                _ => !is_for(&a.action_id, GO),
            })
            .filter_map(|a| {
                let (run, number) = asked_as(&a.action_id, &[HOLD, STOP, GO])?;
                // No run is later than this one, whatever the clock did.
                Some(((run == self.boot_id, run, number), a))
            });
        let last = ours.max_by(|(a, _), (b, _)| a.cmp(b));
        // The list was cleared since this run read it there.
        if last.is_none() {
            return state.is_paused() && self.stands_for_traffic;
        }
        last.is_some_and(|(_, a)| {
            is_for(&a.action_id, HOLD)
                && (state.is_paused() || !ended(a.action_status))
                && !self.is_over(a)
        })
    }

    /// Has the robot stand for traffic, at once or once a pause that is not traffic's
    /// is over. A robot that has said nothing since it connected may stand in such a
    /// one. One a person has is asked once they give it back.
    fn hold_for_traffic(&mut self, now: Now, out: &mut Vec<Out>) {
        let takes = self.state.as_ref().is_none_or(takes_requests);
        self.hold(takes, now, out);
    }

    /// [`Self::hold_for_traffic`] of a robot that `takes` requests, or does not by now.
    fn hold(&mut self, takes: bool, now: Now, out: &mut Vec<Out>) {
        self.let_go = false;
        self.go_since = None;
        // Asked for each tick by some: one on its way, or that stands, is enough.
        let coming = self.pause.as_ref();
        if coming.is_some_and(|p| is_for(&p.action.action_id, HOLD)) {
            return;
        }
        // Not to be told again now, whether the pause goes out at once or not.
        let go = self.pause.take_if(|p| is_for(&p.action.action_id, GO));
        self.passed_go = go.or_else(|| self.passed_go.take());
        self.owes_hold = self.by_person
            || !takes
            || self.stopped()
            || !self.said
            || self.unheard(now)
            || self.waits_to_ask(HOLD, now);
        let ending = self.passed_go.is_some();
        let stands = |state: &State| self.held_by_traffic(state) && !leaves(state);
        let stands = !ending && self.state.as_ref().is_some_and(stands);
        if !self.owes_hold && !stands {
            self.hold_since.get_or_insert(now.at);
            self.ask_pause("startPause", HOLD, now, out);
        }
    }

    /// Lets the robot drive as far as traffic goes: a pause of traffic's the robot lists
    /// is ended, and no other. One the robot has not listed is told no more, and ended
    /// should it turn up: the robot may stand in a pause of a person's by then.
    fn let_traffic_go(&mut self, now: Now, out: &mut Vec<Out>) {
        self.let_go = true;
        self.owes_hold = false;
        self.hold_since = None;
        self.take_back(HOLD, now);
        if !self.said || self.stopped() && !self.ends_stop() || self.unheard(now) {
            return;
        }
        // Told as the same action: a new one, should the first have got there, could end
        // a pause a person set since.
        if self.pause.is_none()
            && let Some(go) = self.passed_go.take()
        {
            self.told_again = Some((go.action.action_id.clone(), self.actions_made));
            if self.is_kept_back(&go.action) {
                // Goes out with the next tick that finds nothing to wait for.
                self.pause = Some(go);
            } else {
                self.send_pause(go.action, now, out);
            }
        }
        if let Some(state) = self.state.take() {
            self.settle_pause(&state, now, out);
            self.state = Some(state);
        }
    }

    /// Whether the robot has not said for long how it stands, or ever to this fleet run.
    fn unheard(&self, now: Now) -> bool {
        let long = UNHEARD.max(2 * self.ask_pace());
        self.known
            .is_none_or(|at| now.at.saturating_duration_since(at) >= long)
    }

    /// Whether `state` is the next the robot made after the last one heard, of a robot that was
    /// asked for none in between: it had nothing new to say, however long that took, and nothing
    /// it did was missed. One that connected anew may have kept quiet of what it did before.
    fn said_nothing_since(&self, state: &State) -> bool {
        let last = self.state.as_ref().filter(|last| !takes_requests(last));
        let next = last.map(|last| last.header.header_id.wrapping_add(1));
        !self.link_changed && next == Some(state.header.header_id)
    }

    /// Whether the robot lists an action of this fleet run made after number `after`.
    fn lists_later(&self, state: &State, after: u64) -> bool {
        let mut listed = state.instant_action_states.iter();
        listed.any(|a| {
            asked_as(&a.action_id, &[HOLD, STOP, GO, ASK, STOOD])
                .is_some_and(|(run, number)| run == self.boot_id && number > after)
        })
    }

    fn name(&mut self, header: &Header) {
        let named = (header.manufacturer.clone(), header.serial_number.clone());
        if self.named.as_ref() != Some(&named) {
            if named.1 != self.serial {
                tracing::warn!(robot = %self.serial, says = %named.1, "a VDA5050 robot names another serial number than its own topics");
            }
            self.named = Some(named);
        }
    }

    /// Reads what became of the order, and lets it go once it is over. One the robot
    /// cleared for a person ([`Self::may_be_taken_over`]) short of its work is let go and
    /// has not failed; with work begun nobody can tell from here how far that got.
    ///
    /// A robot says that it is on manual only once it stands with the order cleared. What it
    /// had yet to do may fail before, and an update that comes meanwhile is refused: neither
    /// is why the order ended, once the robot is heard to have a person at it.
    ///
    /// `gap` says that the robot was not heard for long before `state`.
    fn read_order(
        &mut self,
        state: &State,
        taken_over: bool,
        gap: bool,
        now: Now,
        out: &mut Vec<Out>,
    ) {
        let own_stop = self.stopped_itself(state);
        let names_order = self.names_order();
        let Some(job) = self.job.as_mut() else {
            return;
        };
        let mut outcome = job.order.read(state);
        // The robot started one of the fleet's before it late. No cancel gets past that to this
        // one (see [`Self::send_cancel`]), which the robot takes no more: it is over, and the
        // one before is taken up from the robot's report.
        let kept_out = !names_order && !job.order.taken() && on_another_order(state, job);
        if kept_out && job.ending.is_some() && crate::order::task_of(&state.order_id).is_some() {
            outcome = Outcome::Cancelled;
        }
        job.by_hand |= job.went_wrong && by_hand(state);
        if job.order.taken()
            && let Some(answer) = job.answer.take()
        {
            let _ = answer.send(Ok(AdapterAck::Accepted));
        }
        let ended = match outcome {
            Outcome::Unheard | Outcome::UnderWay => return,
            Outcome::Done => None,
            Outcome::Dropped | Outcome::Failed(_)
                if (taken_over || own_stop)
                    && !under_way(state)
                    && job.order.let_go_short(state, gap) =>
            {
                let why = if taken_over {
                    TAKEN_OVER
                } else {
                    EMERGENCY_STOP
                };
                Some(why.to_owned())
            }
            Outcome::Refused(why) if !job.order.taken() => {
                if let Some(answer) = job.answer.take() {
                    let _ = answer.send(Ok(AdapterAck::Rejected { reason: why }));
                    self.end_job(now);
                    return;
                }
                Some(why)
            }
            // The robot drives on to the end of what it holds and takes no more: it
            // is called off, and the fleet hears of it once it stands.
            Outcome::Refused(why) => {
                tracing::warn!(robot = %self.serial, task = %job.task, %why, "the robot refused an update of its order");
                job.fail(PATH_REFUSED, now);
                return;
            }
            Outcome::Failed(why) => {
                if under_way(state) {
                    job.fail(&why, now);
                    return;
                }
                Some(why)
            }
            Outcome::Cancelled if job.by_hand && job.order.let_go_short(state, gap) => {
                Some(job.called_off.unwrap_or(TAKEN_OVER).to_owned())
            }
            Outcome::Cancelled => Some(job.ending.take().unwrap_or_else(|| CANCELLED.to_owned())),
            Outcome::Dropped if own_stop => Some(EMERGENCY_STOP.to_owned()),
            Outcome::Dropped => Some(PATH_DROPPED.to_owned()),
        };
        let (robot_id, task_id, attempt) = (self.robot_id, job.task, job.attempt);
        let order_id = job.order.id().to_owned();
        if ended.is_none() && job.order.does(PICK) {
            self.picked = Some(Picked {
                order_id: order_id.clone(),
                task: task_id,
                attempt,
            });
        }
        self.end_job(now);
        match ended {
            None => {
                self.given_up.retain(|id| *id != order_id);
                self.note_finished(task_id);
            }
            Some(error) => {
                self.note_given_up(&order_id);
                out.push(Out::Event(RobotTaskEvent::TaskFailed {
                    robot_id,
                    task_id,
                    error,
                    handshake: None,
                    door: None,
                    attempt,
                }));
            }
        }
    }

    /// Lets the job go, and keeps what may still end the robot's next order (see [`Past`]).
    fn end_job(&mut self, now: Now) {
        let job = self.job.take();
        if let Some(job) = job.filter(|job| job.order.cancel_on_its_way()) {
            self.past = Some(Past {
                task: job.task,
                order: job.order,
                sent_at: job.sent_at,
                since: job.ending_since.unwrap_or(now.at),
            });
        }
    }

    /// Notes a pick done while no fleet run watched it, where the robot says which
    /// of its actions it was.
    fn note_picked_unheard(&mut self, state: &State, task: Uuid) {
        let ours = format!("{}.", state.order_id);
        let picks = state
            .action_states
            .iter()
            .any(|a| a.action_id.starts_with(&ours) && a.action_type.as_deref() == Some(PICK));
        if let Some((_, attempt)) = crate::order::task_of(&state.order_id).filter(|_| picks) {
            self.picked = Some(Picked {
                order_id: state.order_id.clone(),
                task,
                attempt,
            });
        }
    }

    fn is_given_up(&self, order_id: &str) -> bool {
        self.given_up.iter().any(|id| id == order_id)
    }

    /// Keeps that the order of this id ended other than well. The one the robot last named
    /// stays, however many ended since: its end is the one the robot's reports go on telling.
    fn note_given_up(&mut self, order_id: &str) {
        self.given_up.retain(|id| id != order_id);
        if self.given_up.len() == GIVEN_UP_KEPT {
            let named = self.state.as_ref().map(|state| state.order_id.as_str());
            let mut kept = self.given_up.iter();
            let oldest = kept.position(|id| Some(id.as_str()) != named);
            self.given_up.remove(oldest.unwrap_or_default());
        }
        self.given_up.push_back(order_id.to_owned());
    }

    fn note_finished(&mut self, task: Uuid) {
        if self.finished.contains(&task) {
            return;
        }
        if self.finished.len() == FINISHED_KEPT {
            self.finished.pop_front();
        }
        self.finished.push_back(task);
    }

    // --- what the fleet asks -----------------------------------------------------

    /// Sends `task` as an order, once the robot takes another ([`Self::order_wait`]). The
    /// answer comes once the robot says it holds the order or refuses it.
    pub fn dispatch(&mut self, task: &TaskSpec, now: Now) -> (DispatchReceipt, Vec<Out>) {
        let mut out = Vec::new();
        let wait = self.order_wait(now);
        let answer_by = now.at + wait + ANSWER_WITHIN;
        let receipt = match self.take_task(task, answer_by) {
            Ok(Some(answer)) => {
                if wait.is_zero() {
                    self.send_order(now, &mut out);
                }
                DispatchReceipt::due(answer, answer_by)
            }
            Ok(None) => DispatchReceipt::answered(Ok(AdapterAck::Accepted)),
            Err(answer) => DispatchReceipt::answered(answer),
        };
        (receipt, out)
    }

    /// What the robot last said and what it can do, or why it is sent no order,
    /// whatever that is.
    fn ready_for_work(&self) -> Result<(&State, &Facts), Answer> {
        if self.online_since.is_none() || self.named.is_none() {
            return Err(Err(AdapterError::NotConnected(
                "the robot is not connected".to_owned(),
            )));
        }
        let state = self.state.as_ref().ok_or_else(|| refused(INITIALIZING))?;
        if self.epoch.is_none() {
            return Err(refused(NO_HANDOVER));
        }
        if self.stopped() {
            return Err(refused(EMERGENCY_STOP));
        }
        let facts = self.facts.as_ref().ok_or_else(|| refused(NO_FACTSHEET))?;
        if self.reports_rarely() {
            return Err(refused(REPORTS_RARELY));
        }
        let mut job = self.job.iter();
        if self.past.is_some() || job.any(|job| job.order.cancel_on_its_way()) {
            return Err(refused(BUSY));
        }
        Ok((state, facts))
    }

    /// Takes `task` up as the order to send, which the robot is to answer by `answer_by`, and
    /// says where its answer will come; `None` when the robot has it already. `Err` holds the
    /// answer to give instead.
    fn take_task(
        &mut self,
        task: &TaskSpec,
        answer_by: Instant,
    ) -> Result<Option<mpsc::Receiver<Answer>>, Answer> {
        let (state, facts) = self.ready_for_work()?;
        let hash = route_hash(
            task.layout.as_ref(),
            task.starts_on_link,
            task.rejoin,
            &task.route,
        );
        if let Some(job) = self.job.as_ref().filter(|job| job.order.taken()) {
            if job.task != task.task_id || job.ending.is_some() {
                return Err(refused(BUSY));
            }
            let same = job.attempt == task.attempt
                && job.held.as_ref().is_some_and(|(held, _)| held.hash == hash);
            return if same {
                Ok(None)
            } else {
                Err(refused(ROUTE_DIFFERS))
            };
        }
        if under_way(state) || self.cancel_for_any_in(state).is_some() {
            return Err(refused(BUSY));
        }
        let Some(layout) = self
            .active
            .as_ref()
            .filter(|layout| task.layout.as_ref() == Some(layout.reference()))
        else {
            return Err(refused(LAYOUT_MISMATCH));
        };
        if has_map(state, &layout.reference().map) != Some(true) {
            return Err(refused(MAP_NOT_ENABLED));
        }
        if task.starts_on_link || task.released_beyond_mm > 0 {
            return Err(refused("a VDA5050 order starts and ends on a node"));
        }
        // A payload aboard is put down whatever the robot lists by now.
        if let Some(kind) = task.payload.as_deref()
            && task.task_type == PICK
            && !facts.handles(kind)
        {
            return Err(refused(&format!(
                "the robot's factsheet lists no load of type `{kind}`"
            )));
        }
        let names_load = |kind: &str| facts.takes_load_type(&task.task_type, kind);
        let takes = |key: &str| facts.takes(&task.task_type, key);
        let actions = task_actions(task, takes, names_load).map_err(|e| refused(&e.to_string()))?;
        if let Some(action) = actions.iter().find(|a| !facts.does_on_node(&a.action_type)) {
            return Err(refused(&format!(
                "the robot's factsheet lists no action `{}` on a node",
                action.action_type
            )));
        }
        if task.task_type == CHARGE && !facts.charges() {
            return Err(refused(
                "the robot's factsheet does not list stopCharging as an instant action, so the fleet could not end the charge",
            ));
        }
        let route = way_of(task, state, layout, facts)?;
        if let Some(most) = facts.most_nodes.filter(|most| *most < LEAST_NODES)
            && route.nodes.len() > most as usize
        {
            return Err(refused(&format!(
                "the robot takes only {most} nodes of an order"
            )));
        }
        let released = task.released_until.unwrap_or(u32::MAX);
        let mut order = OrderBook::new(task.task_id, task.attempt, route, actions, released)
            .map_err(|e| refused(&e.to_string()))?;
        order.limit_nodes(facts.most_nodes);
        let (answer, answers) = mpsc::channel();
        // A reading is carried until the next dispatch.
        self.picked = None;
        self.job = Some(Job {
            task: task.task_id,
            attempt: task.attempt,
            order,
            held: Some((
                HeldRoute {
                    attempt: task.attempt,
                    hash,
                    layout: task.layout.clone(),
                    starts_on_link: task.starts_on_link,
                    rejoin: task.rejoin,
                },
                task.route.clone(),
            )),
            releases: Vec::new(),
            sent_at: None,
            out: false,
            answer: Some(answer),
            answer_by,
            ending: None,
            ending_since: None,
            leaving_since: None,
            went_wrong: false,
            called_off: None,
            by_hand: false,
        });
        Ok(Some(answers))
    }

    /// Carries out `interrupt`. Accepted is on its way: the robot's reports say what
    /// came of it, and until they do it is sent again.
    pub fn interrupt(&mut self, interrupt: &Interrupt, now: Now) -> (AdapterAck, Vec<Out>) {
        let mut out = Vec::new();
        let accepted = match interrupt {
            Interrupt::CancelTask { task_id } => {
                let its = self.job.as_ref().is_some_and(|job| job.task == *task_id);
                if its && self.take_back_unsent(CANCELLED) {
                    Err("the order had not gone out to the robot")
                } else if let Some(job) = self.job.as_mut().filter(|_| its) {
                    job.call_off(CANCELLED, now);
                    self.send_cancel(now, &mut out);
                    Ok(())
                } else if let Some(order) = self.let_go_untold(*task_id) {
                    self.called_off = Some(order);
                    Ok(())
                } else {
                    Err("the robot does not hold the task")
                }
            }
            Interrupt::EmergencyStop => {
                self.stop(now, &mut out);
                Ok(())
            }
            Interrupt::Pause => {
                self.hold_for_traffic(now, &mut out);
                Ok(())
            }
            Interrupt::Resume => {
                self.let_traffic_go(now, &mut out);
                if self.stopped() && !self.ends_stop() {
                    Err(
                        "stopped by the fleet's emergency stop, which the fleet has not let go of or a person may have taken over",
                    )
                } else {
                    Ok(())
                }
            }
            Interrupt::Release {
                task_id,
                attempt,
                revision,
                released_until,
                route_hash,
                ..
            } => {
                let job = self.job.as_mut().filter(|job| {
                    job.task == *task_id
                        && job.attempt == *attempt
                        && job
                            .held
                            .as_ref()
                            .is_none_or(|(held, _)| held.hash == *route_hash)
                });
                if let Some(job) = job {
                    job.order.release(*released_until);
                    // Told again until the robot says it holds it.
                    let told = (*revision, *released_until);
                    if job.releases.last() != Some(&told) {
                        job.releases.push(told);
                    }
                    self.go_on(now, &mut out);
                }
                Ok(())
            }
            Interrupt::SayRoute => {
                out.push(Out::Event(self.route_report()));
                Ok(())
            }
            Interrupt::SpeedCap { .. } => {
                Err("a VDA5050 order cannot slow a stretch already released")
            }
            _ => Err("a VDA5050 channel has no way to say it"),
        };
        let ack = match accepted {
            Ok(()) => AdapterAck::Accepted,
            Err(why) => AdapterAck::Rejected {
                reason: why.to_owned(),
            },
        };
        (ack, out)
    }

    /// Takes the order back that has not gone out to the robot yet, for `why`, and says whether
    /// there was one: the robot is asked for nothing, and the dispatch was not taken.
    fn take_back_unsent(&mut self, why: &str) -> bool {
        let Some(job) = self.job.take_if(|job| !job.out) else {
            return false;
        };
        if let Some(answer) = job.answer {
            let _ = answer.send(refused(why));
        }
        true
    }

    /// Whether the robot can be told where it stands: its factsheet says that it does the
    /// standard's action for it. `None` until that has come.
    #[must_use]
    pub fn takes_pose(&self) -> Option<bool> {
        let facts = self.facts.as_ref();
        facts.map(|facts| facts.does_at_once(INITIALIZE_POSITION))
    }

    /// Tells the robot where a person says it stands, in place of what it was told before.
    /// Told again until the robot lists it.
    ///
    /// # Errors
    ///
    /// [`AdapterError::NotConnected`] with the robot off the broker.
    pub fn send_pose(
        &mut self,
        given: &PoseGiven,
        now: Now,
    ) -> (Result<PoseReceipt, AdapterError>, Vec<Out>) {
        let mut out = Vec::new();
        self.given = None;
        // Before its factsheet has come only the robot can say whether it takes one.
        if self.takes_pose() == Some(false) {
            let refused = PoseRefused::because(PoseRefusal::NotSupported);
            return (Ok(PoseReceipt::answered(PoseAnswer::Refused(refused))), out);
        }
        if self.online_since.is_none() || self.named.is_none() {
            let gone = AdapterError::NotConnected("the robot is not connected".to_owned());
            return (Err(gone), out);
        }
        let layout = self.active.as_ref();
        let node = layout
            .filter(|layout| layout.reference().map == given.map)
            .and_then(|layout| layout.node_at((given.x, given.y)))
            .unwrap_or_default()
            .to_owned();
        let action = initialize_position(given, &node, self.action_id(ASK));
        let (given, receipt) = Given::sent(action.clone(), now.at);
        self.given = Some(given);
        self.send_instant(action, now, &mut out);
        (Ok(receipt), out)
    }

    /// The order for `task` that the robot let go of and nobody was told of yet, as it still
    /// drives by a person's hand: its end is told once it stands.
    fn let_go_untold(&self, task: Uuid) -> Option<String> {
        let state = self.state.as_ref().filter(|_| self.job.is_none())?;
        let untold = !self.is_given_up(&state.order_id)
            && !self.finished.contains(&task)
            && cut_short_once_still(state).is_some_and(|(gone, ..)| gone == task);
        untold.then(|| state.order_id.clone())
    }

    /// The fleet lets go of its emergency stop, and the robot stands on. One in that stop's
    /// pause is told nothing: only the resume ends it. One that did not take the stop, or a
    /// person let go of it, is held as by traffic; not while a person has it. See ADR-088.
    pub fn release_stop(&mut self, now: Now) -> Vec<Out> {
        let mut out = Vec::new();
        self.released = true;
        self.let_go = false;
        self.let_stop_go(now);
        if self.stop != Stop::Stands {
            self.hold_for_traffic(now, &mut out);
        }
        self.report(now, &mut out);
        out
    }

    /// The nearest the standard has to an emergency stop: the robot stops driving and
    /// gives its order up. Its own safety functions stay what they are.
    fn stop(&mut self, now: Now, out: &mut Vec<Out>) {
        self.unwanted_since = None;
        let coming = self.pause.as_ref();
        let coming = coming.is_some_and(|p| is_for(&p.action.action_id, STOP));
        // The end of the pause it stands in may be on its way: the new one goes out after it.
        let ending = std::mem::take(&mut self.released) && self.let_go;
        let anew = matches!(self.stop, Stop::None | Stop::TakenBack) || ending;
        // One it stands in already, or that is on its way, is not asked for as another: a
        // person would have to end it twice. Off the broker it is taken to stand in it
        // until it says otherwise, and the fleet asks again then.
        let stands = self.stop == Stop::Stands && !ending;
        if !coming && !stands && (anew || !self.waits_to_ask(STOP, now)) {
            if anew {
                self.stop = Stop::Asked;
                self.refusals = 0;
            }
            self.stop_since.get_or_insert(now.at);
            self.passed_go = None;
            self.owes_hold |= self.take_back(HOLD, now);
            self.ask_pause("startPause", STOP, now, out);
        }
        self.take_back_unsent(EMERGENCY_STOP);
        if let Some(job) = self.job.as_mut() {
            job.call_off(EMERGENCY_STOP, now);
        }
        if self.cancel_due(now) {
            self.send_cancel(now, out);
        }
    }

    /// Whether the robot is to be told again to give its order up. That is an instant action,
    /// which the interval the robot asks for between orders does not hold back.
    fn cancel_due(&self, now: Now) -> bool {
        self.job
            .as_ref()
            .is_some_and(|job| job.ending.is_some() && asks_again(&job.order, job.sent_at, now))
    }

    /// Asks once more for the end of an order that is over, where that is due (see [`Past`]).
    /// Not while the robot takes no requests, nor while it has an order: that would end it.
    fn settle_past(&mut self, now: Now, out: &mut Vec<Out>) {
        let names_order = self.names_order();
        let state = self.state.as_ref();
        let Some(past) = &mut self.past else {
            return;
        };
        if state.is_none_or(|state| !takes_requests(state) || under_way(state)) {
            past.since = now.at;
        } else if asks_again(&past.order, past.sent_at, now) {
            past.sent_at = Some(now.at);
            let action = past.order.cancel(names_order);
            self.send_instant(action, now, out);
        }
    }

    /// Whether the fleet's emergency stop is on the robot, from when it is asked for.
    /// One the robot refused counts: traffic's pause may be what has the robot standing.
    const fn stopped(&self) -> bool {
        !matches!(self.stop, Stop::None)
    }

    /// Takes the fleet's handover for the robot.
    pub fn init(&mut self, init: &InitRobot, now: Now) -> Vec<Out> {
        let mut out = Vec::new();
        if init.boot_id != self.boot_id {
            return out;
        }
        let current = self.sync_order.take_init(init);
        // The same handover sent again must not undo a pause asked for since.
        let again = !std::mem::take(&mut self.rejoined)
            && self.epoch.as_deref() == Some(init.fleet_epoch.as_str());
        self.epoch = Some(init.fleet_epoch.clone());
        if current.layout {
            self.current.clone_from(&init.layout_current);
            self.next.clone_from(&init.layout_next);
        }
        let verdict = self.job.as_ref().and_then(|job| {
            init.reclaim
                .iter()
                .find(|v| v.task_id == job.task)
                .map(|v| v.action)
        });
        if !init.emergency_stop {
            self.let_stop_go(now);
        }
        if init.emergency_stop {
            self.stop(now, &mut out);
        } else if verdict == Some(ReclaimAction::Cancel) && !self.take_back_unsent(CANCELLED) {
            if let Some(job) = self.job.as_mut() {
                job.give_up(CANCELLED, now);
            }
            self.send_cancel(now, &mut out);
        }
        // Kept for once the stop is over, where one stands.
        if !again {
            if init.paused || verdict == Some(ReclaimAction::Hold) {
                self.hold_for_traffic(now, &mut out);
            } else {
                self.let_traffic_go(now, &mut out);
            }
        }
        self.settle_layout(now, &mut out);
        out
    }

    /// Takes the fleet's update of the layout. Robot settings are left: the standard
    /// has no place for them, and the robot reports none.
    pub fn sync(&mut self, sync: &SyncRobot, now: Now) -> Vec<Out> {
        let mut out = Vec::new();
        if self.sync_order.take(sync)
            && let SyncScope::Layout { current, next } = &sync.scope
        {
            self.current.clone_from(current);
            self.next.clone_from(next);
            self.settle_layout(now, &mut out);
        }
        out
    }

    fn settle_layout(&mut self, now: Now, out: &mut Vec<Out>) {
        self.switch_layout();
        self.learn_way();
        self.go_on(now, out);
        self.report(now, out);
    }

    // --- time --------------------------------------------------------------------

    /// Sends again what the robot has not confirmed, and asks for what it owes.
    pub fn tick(&mut self, now: Now) -> Vec<Out> {
        let mut out = Vec::new();
        if self.online_since.is_none() {
            return out;
        }
        let due = |at: Option<Instant>, after: Duration| {
            at.is_none_or(|at| now.at.saturating_duration_since(at) >= after)
        };
        // The standard has nothing asked of a robot that a person has. It says how it stands of
        // its own accord, and would refuse each request and keep it in its list.
        let asks = self.state.as_ref().is_none_or(takes_requests);
        if asks && self.facts.is_none() && due(self.asked_facts, ASK_FACTS_AFTER) {
            self.asked_facts = Some(now.at);
            self.ask("factsheetRequest", now, &mut out);
        }
        let pace = self.ask_pace();
        if asks && due(self.heard, pace) && due(self.asked_state, pace) {
            self.asked_state = Some(now.at);
            self.ask_state(now, &mut out);
        }
        // From its first word on: the fleet asks nothing of a robot it does not hear, though
        // it wants it stopped.
        if self.unwanted_since.is_some() && due(self.unwanted_since, STOP_LAPSES) {
            self.let_stop_go(now);
        }
        let doubts = self.taken_back.is_some() || !self.connected;
        if asks && doubts && due(self.asked_after, pace) {
            self.asked_after = Some(now.at);
            self.ask_state(now, &mut out);
        }
        // What traffic asked for before the robot connected waits for its first word: it
        // may stand in a pause of a person's by now. A stop does not wait.
        if let Some(asked) = &self.pause
            && (self.said && !self.unheard(now) || is_for(&asked.action.action_id, STOP))
            && due(Some(asked.sent_at), AGAIN_AFTER)
            && !self.is_kept_back(&asked.action)
        {
            let action = asked.action.clone();
            if is_for(&action.action_id, GO)
                && let Some(state) = self.state.take()
            {
                self.count_going(&state, now);
                self.state = Some(state);
            }
            self.send_pause(action, now, &mut out);
        }
        if self.said
            && let Some(state) = self.state.take()
        {
            self.settle_pause(&state, now, &mut out);
            self.state = Some(state);
        }
        // Never heard of again, long after the fleet was told so. Should the robot
        // have it after all, its report brings the order back.
        let given_up = now.at.checked_sub(ANSWER_WITHIN);
        self.job.take_if(|job| {
            !job.order.taken()
                && job.ending.is_none()
                && given_up.is_some_and(|at| at >= job.answer_by)
        });
        self.settle_past(now, &mut out);
        let state = self.state.as_ref();
        let kept = state.is_some_and(|state| self.cancel_for_any_in(state).is_some());
        if self.cancel_due(now) {
            self.send_cancel(now, &mut out);
        } else if let Some(job) = &self.job
            && job.ending.is_none()
            && self.order_wait(now).is_zero()
        {
            if !job.order.awaits_word() {
                // What was released while the robot took no other order.
                self.go_on(now, &mut out);
            } else if due(job.sent_at, AGAIN_AFTER)
                && (job.order.taken() || now.at < job.answer_by && !kept)
            {
                self.send_order(now, &mut out);
            }
        }
        self.given.take_if(|given| given.is_lost(now.at));
        let again = self.given.as_mut();
        if let Some(action) = again.and_then(|given| given.once_more(now.at)) {
            self.send_instant(action, now, &mut out);
        }
        if asks {
            self.clear_instants(now, &mut out);
        }
        out
    }

    /// How long yet until the robot takes another order message, by the interval it asks for
    /// between two: a new order, an update and one told again are each one. Instant actions,
    /// by which it is stopped, paused and told to give an order up, are none.
    fn order_wait(&self, now: Now) -> Duration {
        let (Some(facts), Some(last)) = (&self.facts, self.ordered_at) else {
            return Duration::ZERO;
        };
        let most = ORDERS_APART_AT_MOST.as_secs_f64();
        let apart = Duration::from_secs_f64(facts.min_order_interval.min(most));
        apart.saturating_sub(now.at.saturating_duration_since(last))
    }

    /// How long between two requests for the robot's state: no less than it asks for.
    fn ask_pace(&self) -> Duration {
        self.facts.as_ref().map_or(ASK_STATE_AFTER, |facts| {
            Duration::from_secs_f64(facts.min_state_interval.min(60.0)).max(ASK_STATE_AFTER)
        })
    }

    /// Tells the robot to clear its ended instant actions once they pile up. Not
    /// while one of them is still to be read for what became of it, nor by a report from
    /// before the robot connected: a pause may have got to it since.
    fn clear_instants(&mut self, now: Now, out: &mut Vec<Out>) {
        let unread = matches!(self.stop, Stop::Asked | Stop::Refused)
            || self.given.is_some()
            || self.past.is_some()
            || self.job.as_ref().is_some_and(|j| j.ending.is_some());
        let waits = !self.said
            || self.pause.is_some()
            || self.taken_back.is_some()
            || self.stop == Stop::TakenBack;
        let piled = self.state.as_ref().is_some_and(|state| {
            let count = state
                .instant_action_states
                .iter()
                .filter(|a| ended(a.action_status))
                .count();
            // One that is over must not be read, by the next fleet run, as one that stands.
            let over = [STOP, HOLD, STOOD].iter().any(|why| lists_for(state, why));
            // Any pause may stand for hours. Whose it is this run remembers once it has read
            // it, and a run after it has a person end the pause, whatever is listed. That there
            // is one is told again right after (see [`STOOD`]).
            let known = self.by_person || self.stop == Stop::Stands || self.stands_for_traffic;
            let kept = state.is_paused() && !known;
            let mut listed = state.instant_action_states.iter();
            let brakes = listed.any(|a| {
                asked_as(&a.action_id, &[HOLD, STOP, GO]).is_some() && !ended(a.action_status)
            });
            // Before the robot's own limit: one whose list is full may take no more of them.
            let most = self.facts.as_ref().and_then(|facts| facts.most_instants);
            let half = most.map_or(usize::MAX, |most| (most as usize / 2).max(1));
            let piled = if unread {
                count >= CLEAR_ANYWAY.min(half)
            } else {
                count >= CLEAR_AFTER.min(half) || over && !state.is_paused()
            };
            piled && !kept && !brakes
        });
        let clears = self
            .facts
            .as_ref()
            .is_some_and(|f| f.does_at_once("clearInstantActions"));
        let paced = self
            .cleared
            .is_none_or(|at| now.at.saturating_duration_since(at) >= ASK_FACTS_AFTER);
        if piled && clears && paced && !waits {
            self.cleared = Some(now.at);
            self.ask("clearInstantActions", now, out);
            if self.stands_unsaid() {
                self.ask_state(now, out);
            }
        }
    }

    // --- layout and way ----------------------------------------------------------

    /// Takes up the layouts the fleet named, the current one only while the robot
    /// carries no order planned on another.
    fn switch_layout(&mut self) {
        let read = |notice: &BundleNotice| {
            let bytes = (self.layouts)(&notice.hash)?;
            let reference = LayoutRef {
                map: notice.map.clone(),
                hash: notice.hash.clone(),
            };
            Layout::read(reference, &bytes)
                .inspect_err(|e| tracing::warn!(robot = %self.serial, hash = %notice.hash, error = %e, "a layout could not be read"))
                .ok()
        };
        let is = |layout: &Option<Layout>, notice: &BundleNotice| {
            layout
                .as_ref()
                .is_some_and(|l| l.reference().hash == notice.hash)
        };
        if let Some(next) = self.next.as_ref().filter(|n| !is(&self.ready, n)) {
            self.ready = read(next);
        }
        let Some(current) = self.current.as_ref().filter(|c| !is(&self.active, c)) else {
            return;
        };
        if self.active.is_some() && self.job.is_some() {
            return;
        }
        if let Some(layout) = self.ready.take_if(|l| l.reference().hash == current.hash) {
            self.active = Some(layout);
        } else if let Some(layout) = read(current) {
            self.active = Some(layout);
        }
    }

    /// Finds the way ahead of an order taken up from the robot's report.
    fn learn_way(&mut self) {
        if let (Some(job), Some(layout), Some(facts)) = (&mut self.job, &self.active, &self.facts)
            && let Some(ahead) = job.order.unknown_ahead()
            && let Ok(route) = layout.route(&ahead, None, facts)
        {
            job.order.limit_nodes(facts.most_nodes);
            job.order.learn(route);
        }
    }

    /// Sends the next update if the fleet released more and the robot takes another order by
    /// now ([`Self::order_wait`]), or gives the order up where it cannot be told more.
    fn go_on(&mut self, now: Now, out: &mut Vec<Out>) {
        let takes_order = self.order_wait(now).is_zero();
        let Some(job) = self.job.as_mut() else {
            return;
        };
        if job.ending.is_some() {
            if job.sent_at.is_none() {
                self.send_cancel(now, out);
            }
        } else if takes_order && job.order.advance() {
            self.send_order(now, out);
        } else if job.order.cannot_grow() && self.active.is_some() && self.facts.is_some() {
            tracing::warn!(robot = %self.serial, task = %job.task, "the way of an order taken up from the robot is not known: it is called off");
            // The run before had called it off, and what the robot reports ends there.
            let before = self.state.as_ref().is_some_and(called_off_in);
            job.give_up(if before { CANCELLED } else { ROUTE_UNKNOWN }, now);
            self.send_cancel(now, out);
        }
    }

    // --- what goes out -----------------------------------------------------------

    fn announce(&self, now: Now, out: &mut Vec<Out>) {
        if let Some(facts) = self.facts.as_ref().filter(|_| self.online_since.is_some()) {
            let announce = facts.announce(self.robot_id, &self.boot_id, now.wall_ms);
            out.push(Out::Announce(Box::new(announce)));
        }
    }

    fn header(&self, count: u32, now: Now) -> Option<Header> {
        let (manufacturer, serial) = self.named.as_ref()?;
        let at = DateTime::from_timestamp_millis(now.wall_ms)?;
        Some(Header::new(
            count,
            at.to_rfc3339_opts(SecondsFormat::Millis, true),
            manufacturer,
            serial,
        ))
    }

    fn send_order(&mut self, now: Now, out: &mut Vec<Out>) {
        let Some(header) = self.header(self.orders_sent, now) else {
            return;
        };
        let Some(job) = self.job.as_mut() else {
            return;
        };
        let order = job.order.message(header);
        job.sent_at = Some(now.at);
        job.out = true;
        self.ordered_at = Some(now.at);
        if let Ok(payload) = serde_json::to_vec(&order) {
            self.orders_sent = self.orders_sent.wrapping_add(1);
            out.push(Out::Order(payload));
        }
    }

    /// Whether the robot takes the id of the order with a cancel, as far as it has said.
    fn names_order(&self) -> bool {
        let facts = self.facts.as_ref();
        facts.is_some_and(|facts| facts.takes(CANCEL_ORDER, ORDER_ID))
    }

    /// Tells the robot to give its order up, by name where it takes that. One that is on an
    /// order of others is not told without: it would end that.
    fn send_cancel(&mut self, now: Now, out: &mut Vec<Out>) {
        // Each that names no order is one more the robot has to be through with.
        let mut job = self.job.iter();
        let asked = job.any(|job| job.order.cancel_on_its_way() || job.order.at_loose_cancel());
        if asked && !self.cancel_due(now) {
            return;
        }
        let names_order = self.names_order();
        let state = self.state.as_ref();
        if let Some(job) = self.job.as_mut().filter(|job| job.ending.is_some()) {
            job.sent_at = Some(now.at);
            if !names_order && state.is_some_and(|state| on_another_order(state, job)) {
                return;
            }
            let action = job.order.cancel(names_order);
            self.send_instant(action, now, out);
        }
    }

    fn ask(&mut self, action: &str, now: Now, out: &mut Vec<Out>) {
        let id = self.action_id(ASK);
        self.send_instant(instant(action, id), now, out);
    }

    /// Asks the robot for its state. The id keeps what the robot does not say (see [`STOOD`]).
    fn ask_state(&mut self, now: Now, out: &mut Vec<Out>) {
        let why = if self.stands_unsaid() { STOOD } else { ASK };
        let id = self.action_id(why);
        self.send_instant(instant("stateRequest", id), now, out);
    }

    /// Whether the robot stands in a pause, does not say so, and is asked for no change of that:
    /// the end of one may be on its way.
    fn stands_unsaid(&self) -> bool {
        let settled = self.pause.is_none() && self.passed_go.is_none() && self.taken_back.is_none();
        let paused = self.state.as_ref().is_some_and(State::is_paused);
        settled && !self.says_paused && paused
    }

    /// Asks for a pause or its end, in place of one the robot has not listed yet.
    fn ask_pause(&mut self, action: &str, why: &str, now: Now, out: &mut Vec<Out>) {
        let action = instant(action, self.action_id(why));
        let another = |last: &LastAsk| !is_for(&last.id, why);
        if self.last_ask.as_ref().is_none_or(another) {
            self.refusals = 0;
        }
        self.send_pause(action, now, out);
    }

    fn send_pause(&mut self, action: Action, now: Now, out: &mut Vec<Out>) {
        self.last_ask = Some(LastAsk {
            id: action.action_id.clone(),
            at: now.at,
            refused: false,
        });
        self.pause = Some(Asked {
            action: action.clone(),
            sent_at: now.at,
        });
        self.send_instant(action, now, out);
    }

    /// An id no other action sent to the robot has, by this fleet run or another.
    fn action_id(&mut self, why: &str) -> String {
        self.actions_made += 1;
        format!("{}.{why}.{}", self.boot_id, self.actions_made)
    }

    fn send_instant(&mut self, action: Action, now: Now, out: &mut Vec<Out>) {
        let Some(header) = self.header(self.instants_sent, now) else {
            return;
        };
        let message = InstantActions {
            header,
            actions: vec![action],
        };
        if let Ok(payload) = serde_json::to_vec(&message) {
            self.instants_sent = self.instants_sent.wrapping_add(1);
            out.push(Out::Instant(payload));
        }
    }

    fn route_report(&self) -> RobotTaskEvent {
        let job = self.job.as_ref().filter(|job| job.order.taken());
        let held = job.and_then(|job| job.held.as_ref());
        RobotTaskEvent::RouteReport {
            robot_id: self.robot_id,
            task_id: job.map(|job| job.task),
            route: held.map(|(held, _)| Box::new(held.clone())),
            nodes: held.map(|(_, nodes)| nodes.clone()).unwrap_or_default(),
        }
    }

    /// Reports the robot as its last state has it.
    fn report(&self, now: Now, out: &mut Vec<Out>) {
        let Some(state) = &self.state else {
            return;
        };
        // The factsheet comes with the connection: a state that overtakes it waits a
        // moment, rather than show a robot that can do nothing.
        let waited = self
            .online_since
            .is_some_and(|at| now.at.saturating_duration_since(at) >= ASK_FACTS_AFTER);
        if self.facts.is_none() && !waited {
            return;
        }
        let job = self.job.as_ref().filter(|job| job.order.taken());
        let progress = job.map_or_else(Progress::default, |job| {
            let released = job.order.released_to_robot();
            let revision = released.map_or(0, |held| {
                let reached = job.releases.iter().filter(|(_, until)| *until <= held);
                reached.map(|(revision, _)| *revision).max().unwrap_or(0)
            });
            Progress {
                next: job.order.next(),
                released,
                revision,
            }
        });
        let mut robot = robot_state(state, self.robot_id, progress);
        // At a cancel with its nodes let go, it is still at the task until that is through.
        if let Some(job) = job.filter(|job| job.order.charging() || at_cancel_in(state)) {
            robot.executing_task = Some(job.task);
        }
        robot.completed_tasks = self.finished.iter().copied().collect();
        robot.last_scan = self
            .picked
            .as_ref()
            .and_then(|picked| picked.reading(state));
        robot.held_route = job
            .and_then(|job| job.held.as_ref())
            .map(|(held, _)| HeldRouteReport {
                route: Some(held.clone()),
            });
        robot.handover.boot_id = Some(self.boot_id.clone());
        robot.handover.untold_boots = self.untold_boots;
        robot.handover.handover_boot_id = self.epoch.is_some().then(|| self.boot_id.clone());
        robot.handover.wall_clock_ms = DateTime::parse_from_rfc3339(&state.header.timestamp)
            .ok()
            .map(|at| at.timestamp_millis());
        let on_map = |layout: &Layout| has_map(state, &layout.reference().map) == Some(true);
        let slot = |layout: Option<&Layout>| {
            Some(LayoutSlot {
                layout: layout.map(|l| l.reference().clone()),
            })
        };
        robot.handover.layout_active = slot(self.active.as_ref().filter(|l| on_map(l)));
        robot.handover.layout_ready = slot(self.ready.as_ref());
        robot.alarms.extend(self.own_alarms(state, now));
        out.push(Out::State(Box::new(robot)));
    }

    /// What stands between the fleet and this robot, as the robot's alarms: said here
    /// since the robot does not know of it.
    fn own_alarms(&self, state: &State, now: Now) -> Vec<ReportedAlarm> {
        let mut alarms = Vec::new();
        let mut raise = |code: &str, blocks: bool, message: &str, params: &[(&str, &str)]| {
            alarms.push(alarm(code, blocks, message, params));
        };
        if self.facts.is_none() {
            raise(
                NO_FACTSHEET,
                true,
                "the robot has not sent its factsheet, so what it can do is not known and it is given no work - check that its VDA 5050 software answers factsheetRequest",
                &[],
            );
        }
        if let Some((_, says)) = self.named.as_ref().filter(|(_, says)| *says != self.serial) {
            raise(
                SERIAL_MISMATCH,
                true,
                "the robot calls itself by another serial number than it is entered under, so it is given no work - check its settings and its certificate",
                &[("says", says), ("entered", &self.serial)],
            );
        }
        let map = self.active.as_ref().map(|layout| &layout.reference().map);
        let map = map.filter(|map| has_map(state, map) != Some(true));
        if let Some(map) = map
            && let Some(on) = stands_on(state).filter(|on| on != map)
        {
            raise(
                MAP_NOT_ENABLED,
                false,
                "the robot stands on another map than the fleet's current one, so it is given no work and the others are kept from the place it says - switch it over on the robot, or take it off the roster if it is on another floor",
                &[("variant", "elsewhere"), ("map", map), ("stands_on", on)],
            );
        } else if let Some(map) = map {
            raise(
                MAP_NOT_ENABLED,
                false,
                "the robot does not have the fleet's current map switched on, so it is given no work - load the map on the robot or switch it on",
                &[("map", map)],
            );
        }
        if let Some(facts) = self.facts.as_ref().filter(|_| self.reports_rarely()) {
            raise(
                REPORTS_RARELY,
                true,
                "the robot leaves so long between two reports that the fleet takes it for lost in between, or that it would hold up the robots behind it, so it is given no work - shorten its minimumStateInterval, or lengthen the fleet's offline threshold if that is shorter still",
                &[
                    (
                        "seconds",
                        &format!("{:.0}", facts.min_state_interval.ceil()),
                    ),
                    ("limit", &self.too_far_apart().as_secs().to_string()),
                ],
            );
        }
        let late = |since: Instant| now.at.saturating_duration_since(since) >= CANCEL_WITHIN;
        let told = self.job.as_ref();
        let told = told.and_then(|job| job.ending_since.map(|since| (job.task, since)));
        let told = told.or_else(|| self.past.as_ref().map(|past| (past.task, past.since)));
        if let Some((task, _)) = told.filter(|(_, since)| late(*since)) {
            raise(
                CANCEL_UNANSWERED,
                true,
                "the robot was told to give up its order and has not said it did - it is told again; check the robot",
                &[("task", &task.to_string())],
            );
        } else if let Some((what, id)) = self.unended_before(state, late) {
            raise(
                CANCEL_UNANSWERED,
                true,
                "the robot was told to give up its order before the fleet was started and has not come to the end of that, so it takes no work - check the robot, or clear the order there",
                &[("variant", "before_restart"), (what, &id)],
            );
        }
        if state.safety_state.active_emergency_stop != ActiveEmergencyStop::None {
            raise(
                EMERGENCY_STOPPED,
                true,
                "the robot stands in an emergency stop - release it at the robot once it is safe",
                &[],
            );
        }
        self.pause_alarms(now, raise);
        alarms
    }

    /// What the robot of `state` is at a cancel of and does not come to the end of, by when
    /// `late` says so, where this run does not wait for that cancel itself: the task, or the
    /// cancel where it is for no order of this fleet.
    fn unended_before(
        &self,
        state: &State,
        late: impl Fn(Instant) -> bool,
    ) -> Option<(&'static str, String)> {
        let job = self.job.as_ref();
        if let Some(job) = job.filter(|job| job.leaving_since.is_some_and(&late)) {
            return Some(("task", job.task.to_string()));
        }
        self.kept_since.filter(|since| late(*since))?;
        let id = &self.cancel_for_any_in(state)?.action_id;
        Some(
            cancelled_by(id)
                .map_or_else(|| ("cancel", id.clone()), |task| ("task", task.to_string())),
        )
    }

    /// What stands between the fleet and this robot of pauses and the stop.
    fn pause_alarms(&self, now: Now, mut raise: impl FnMut(&str, bool, &str, &[(&str, &str)])) {
        let late = |since: Instant| now.at.saturating_duration_since(since) >= CANCEL_WITHIN;
        let unheard = |since: Instant| now.at.saturating_duration_since(since) >= STOP_WITHIN;
        let paused = self.state.as_ref().is_some_and(State::is_paused);
        let begun = self.stop == Stop::Stands && !paused;
        if self.stop == Stop::Refused
            || (self.stop == Stop::Asked || begun) && self.stop_since.is_some_and(unheard)
        {
            raise(
                STOP_NOT_TAKEN,
                true,
                "the robot has not taken the fleet's emergency stop and may be driving - stop it at the robot; the fleet goes on asking",
                &[],
            );
        }
        if (self.by_person || self.stop_in_doubt()) && !self.says_paused {
            raise(
                PAUSED_AT_ROBOT,
                true,
                "the robot does not say whether it is paused; it stood in a pause while the fleet did not hear it, and a person may have set it - once it is safe, end the pause at the robot and turn its key off automatic and back",
                &[("variant", "unsaid")],
            );
        } else if self.by_person || self.stop_in_doubt() || self.brakes_since.is_some_and(late) {
            raise(
                PAUSED_AT_ROBOT,
                true,
                "the robot stands in a pause that a person set at it, or may have while the fleet did not hear it - once it is safe, end the pause at the robot",
                &[],
            );
        }
        if self.hold_since.is_some_and(late) {
            raise(
                PAUSE_NOT_TAKEN,
                true,
                "the robot was told to stand for traffic and does not take the pause - it is told again; check that it takes startPause",
                &[],
            );
        }
        if self.go_since.is_some_and(late) {
            raise(
                PAUSE_NOT_ENDED,
                true,
                "the robot was told to leave the pause the fleet held it in and has not - check that it takes stopPause, or end the pause at the robot",
                &[],
            );
        }
        if self.stop == Stop::Stands && paused && !self.stop_in_doubt() {
            raise(
                STOPPED_BY_PAUSE,
                true,
                "the fleet's emergency stop paused this robot - it goes on once the stop is released and all robots are resumed at the fleet",
                &[],
            );
        }
    }
}

impl Job {
    /// Whether the robot of `state` drives the order by another way than was sent (see
    /// [`OrderBook::goes_another_way_in`]). One it was told to give up it may still be told
    /// of, whichever way it goes.
    fn goes_another_way_in(&self, state: &State) -> bool {
        !self.order.taken()
            && !self.order.cancel_on_its_way()
            && self.order.goes_another_way_in(state)
    }

    /// Gives the order up as the fleet wants it to, for `why`.
    fn call_off(&mut self, why: &'static str, now: Now) {
        self.called_off.get_or_insert(why);
        self.give_up(why, now);
    }

    /// Notes since when the robot of `state` is at giving the order up and does not come to the
    /// end of it (see [`Self::ending_since`]).
    fn note_leaving(&mut self, state: &State, now: Now) {
        if at_cancel_in(state) && state.driving {
            self.leaving_since = None;
            self.ending_since = self.ending_since.map(|_| now.at);
        }
        let leaves = state.order_id == self.order.id() && gives_up_in(state);
        self.leaving_since = leaves.then(|| self.leaving_since.unwrap_or(now.at));
    }

    /// Gives the order up for `why`, which the robot says went wrong.
    fn fail(&mut self, why: &str, now: Now) {
        self.went_wrong |= self.ending.is_none();
        self.give_up(why, now);
    }

    /// Gives the order up, to be told to the fleet as `why` once the robot has. The
    /// first reason stands.
    fn give_up(&mut self, why: &str, now: Now) {
        if self.ending.is_none() {
            self.ending = Some(why.to_owned());
            self.ending_since = Some(now.at);
            self.sent_at = None;
        }
    }
}

fn alarm(code: &str, blocks: bool, message: &str, params: &[(&str, &str)]) -> ReportedAlarm {
    ReportedAlarm {
        code: code.to_owned(),
        grade: match code {
            EMERGENCY_STOPPED => AlarmGrade::Emergency,
            STOP_NOT_TAKEN => AlarmGrade::Danger,
            _ => AlarmGrade::Warning,
        },
        message: message.to_owned(),
        recovery: match code {
            EMERGENCY_STOPPED | STOPPED_BY_PAUSE | PAUSED_AT_ROBOT | STOP_NOT_TAKEN => {
                AlarmRecovery::Manual
            }
            _ => AlarmRecovery::Auto,
        },
        blocks_work: Some(blocks),
        category: None,
        params: params
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
    }
}

const fn ended(status: ActionStatus) -> bool {
    matches!(status, ActionStatus::Finished | ActionStatus::Failed)
}

/// Whether the robot says that a person has it.
const fn by_hand(state: &State) -> bool {
    matches!(
        state.operating_mode,
        OperatingMode::Manual
            | OperatingMode::Intervened
            | OperatingMode::Service
            | OperatingMode::TeachIn
    )
}

/// Whether the robot is in a mode in which the standard lets the fleet ask it for something.
/// One that starts up takes nothing either.
const fn takes_requests(state: &State) -> bool {
    !by_hand(state) && !matches!(state.operating_mode, OperatingMode::Startup)
}

/// Whether the robot says that it drives as the fleet tells it, rather than a person.
const fn drives_itself(state: &State) -> bool {
    matches!(
        state.operating_mode,
        OperatingMode::Automatic | OperatingMode::SemiAutomatic
    )
}

/// Whether no stop or fault of the robot's own is for a person to see to before it goes on.
/// What is in its protective field is none: the robot judges by itself when it may drive.
fn free_to_go(state: &State) -> bool {
    let mut errors = state.errors.iter();
    state.safety_state.active_emergency_stop == ActiveEmergencyStop::None
        && !errors.any(|e| e.error_level == ErrorLevel::Fatal)
}

/// Whether the robot still carries out the order it names.
fn under_way(state: &State) -> bool {
    let over = state.node_states.is_empty()
        && state.edge_states.is_empty()
        && state.action_states.iter().all(|a| ended(a.action_status));
    !state.order_id.is_empty() && !over
}

/// Whether the robot is to be asked again for the end of `order`, last asked for at `sent_at`.
fn asks_again(order: &OrderBook, sent_at: Option<Instant>, now: Now) -> bool {
    let after = if order.cancel_refused() {
        CANCEL_WITHIN
    } else {
        // The robot's word has to come before the next ask that names no order, or that is
        // the one waited for: they go out further and further apart.
        AGAIN_AFTER * (1 << order.loose_cancels().saturating_sub(1).min(2))
    };
    !order.at_loose_cancel()
        && sent_at.is_none_or(|at| now.at.saturating_duration_since(at) >= after)
}

/// Whether the robot carries out an order other than that of `job`.
fn on_another_order(state: &State, job: &Job) -> bool {
    state.order_id != job.order.id() && under_way(state)
}

/// Whether the robot lists an action the fleet asked for as `why`.
fn lists_for(state: &State, why: &str) -> bool {
    let mut listed = state.instant_action_states.iter();
    listed.any(|a| is_for(&a.action_id, why))
}

/// Whether the robot is through with a request that says whether it stands in a pause. One for
/// its state says so though it refused it.
fn through_with_pause(listed: &ActionState) -> bool {
    listed.action_status == ActionStatus::Finished
        || is_for(&listed.action_id, STOOD) && ended(listed.action_status)
}

/// Whether the robot brakes for a pause the fleet asked for.
fn pauses(state: &State) -> bool {
    let mut listed = state.instant_action_states.iter();
    listed.any(|a| asked_as(&a.action_id, &[HOLD, STOP]).is_some() && !ended(a.action_status))
}

/// Whether the robot is at the end of a pause and not through with it.
fn leaves(state: &State) -> bool {
    let mut listed = state.instant_action_states.iter();
    listed.any(|a| is_for(&a.action_id, GO) && !ended(a.action_status))
}

/// What the robot says of the instant action, if it lists it.
fn status_of(state: &State, action_id: &str) -> Option<ActionStatus> {
    let mut listed = state.instant_action_states.iter();
    listed
        .find(|a| a.action_id == action_id)
        .map(|a| a.action_status)
}

/// The fleet run and number in the id of an action asked for as one of `whys`.
fn asked_as<'a>(action_id: &'a str, whys: &[&str]) -> Option<(&'a str, u64)> {
    let mut parts = action_id.split('.');
    let (run, why, number) = (parts.next()?, parts.next()?, parts.next()?);
    let number = number.parse().ok()?;
    whys.contains(&why).then_some((run, number))
}

/// Whether the robot lists no later pause, or end of one, that the same fleet run asked
/// for than `action_id` and the robot did not refuse.
fn last_of_its_run(state: &State, action_id: &str) -> bool {
    let Some((run, number)) = asked_as(action_id, &[HOLD, STOP, GO]) else {
        return false;
    };
    let mut listed = state.instant_action_states.iter();
    !listed.any(|a| {
        a.action_status != ActionStatus::Failed
            && asked_as(&a.action_id, &[HOLD, STOP, GO])
                .is_some_and(|(r, n)| r == run && n > number)
    })
}

/// Whether the fleet asked for the action of this id as `why`.
fn is_for(action_id: &str, why: &str) -> bool {
    action_id.split('.').nth(1) == Some(why)
}

#[cfg(test)]
mod tests;
