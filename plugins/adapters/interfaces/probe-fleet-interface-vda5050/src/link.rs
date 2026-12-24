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

use std::collections::VecDeque;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use chrono::{DateTime, SecondsFormat};
use probe_fleet_interface::handover::{
    CANCELLED, INITIALIZING, LAYOUT_MISMATCH, NO_HANDOVER, PATH_DROPPED, PATH_REFUSED,
    REJOIN_MAX_OFF_AXIS_RAD, REJOIN_NEEDS_TURN, ROUTE_DIFFERS, ReclaimAction, SyncOrder,
};
use probe_fleet_interface::state::{AlarmGrade, AlarmRecovery, HeldRoute, HeldRouteReport};
use probe_fleet_interface::{
    AdapterAck, AdapterError, BUSY, BundleNotice, DispatchReceipt, EMERGENCY_STOP, InitRobot,
    Interrupt, LayoutRef, LayoutSlot, ReportedAlarm, RobotAnnounce, RobotStateUpdated,
    RobotTaskEvent, SyncRobot, SyncScope, TaskSpec, route_hash,
};
use uuid::Uuid;

use crate::facts::Facts;
use crate::layout::Layout;
use crate::messages::{
    Action, ActionStatus, ActiveEmergencyStop, Connection, ConnectionState, Factsheet, Header,
    InstantActions, State,
};
use crate::order::{OrderBook, Outcome, finished_in};
use crate::report::{Progress, has_map, robot_state};
use crate::work::{instant, task_actions};

/// How long a dispatch waits for the robot to say it holds the order.
pub const ANSWER_WITHIN: Duration = Duration::from_secs(10);
/// How long a message waits to be confirmed before it goes out again.
const AGAIN_AFTER: Duration = Duration::from_secs(2);
/// How old the last state may get before the robot is asked for one. The standard
/// lets a robot stay quiet for 30 s; the fleet takes one quiet for a few seconds for
/// lost.
const ASK_STATE_AFTER: Duration = Duration::from_secs(2);
/// How often a robot that sent no factsheet is asked for it.
const ASK_FACTS_AFTER: Duration = Duration::from_secs(5);
/// How long a cancel may go without the robot ending the order before an alarm says
/// so.
const CANCEL_WITHIN: Duration = Duration::from_secs(10);
/// How many ended instant actions a robot may list before it is told to clear them:
/// it keeps every one until then, and each request for a state adds one.
const CLEAR_AFTER: usize = 10;
/// Finished tasks the robot's reports go on naming.
const FINISHED_KEPT: usize = 8;

/// The robot takes no work: its factsheet, which says what it can do, has not come.
pub const NO_FACTSHEET: &str = "VDA5050_NO_FACTSHEET";
/// The robot calls itself by another serial number than the one it is entered under.
pub const SERIAL_MISMATCH: &str = "VDA5050_SERIAL_MISMATCH";
/// The robot does not have the fleet's current map switched on.
pub const MAP_NOT_ENABLED: &str = "VDA5050_MAP_NOT_ENABLED";
/// The robot was told to give its order up and has not.
pub const CANCEL_UNANSWERED: &str = "VDA5050_CANCEL_UNANSWERED";
/// The robot says an emergency stop stands on it.
pub const EMERGENCY_STOPPED: &str = "VDA5050_EMERGENCY_STOPPED";
/// The fleet stopped the robot by a pause, the nearest the standard has to an
/// emergency stop. A person lets it go on, at the robot.
pub const STOPPED_BY_PAUSE: &str = "VDA5050_STOPPED_BY_PAUSE";

/// Marks the id of a pause: for traffic, which the fleet itself ends.
const HOLD: &str = "hold";
/// Marks the id of a pause standing in for an emergency stop.
const STOP: &str = "stop";
/// Marks the id of the end of a pause.
const GO: &str = "go";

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
    /// Where the dispatch's answer goes, until it is given.
    answer: Option<mpsc::Sender<Answer>>,
    answer_by: Instant,
    /// Why the order is being given up, as the fleet hears it once it is.
    ending: Option<String>,
    ending_since: Option<Instant>,
}

/// A pause or its end, until the robot lists it.
struct Asked {
    action: Action,
    sent_at: Instant,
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
    /// Stands for the robot's boot, which the standard does not tell: one for the
    /// life of this channel. A robot that restarted shows it by the order it lost.
    boot_id: String,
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
    finished: VecDeque<Uuid>,
    pause: Option<Asked>,
    /// The fleet's emergency stop stands on the robot, from when it is asked for.
    /// Only a person at the robot ends it.
    stop: bool,
    /// The stops the robot still lists though they are over.
    stops_over: Vec<String>,
    /// The robot gave a state since it connected.
    said: bool,
    /// Traffic wants the robot to drive: a pause of traffic's it reports is ended,
    /// however late the pause got to it.
    let_go: bool,
    /// The robot stands in a pause the fleet did not ask for: a person set it, and
    /// only a person ends it.
    by_person: bool,
    /// Traffic wants the robot to stand once the pause it stands in is over, which is
    /// not traffic's.
    owes_hold: bool,
    /// The pauses of traffic's the robot lists that were over before.
    holds_over: Vec<String>,
    /// When a pause or its end was last asked for.
    asked_pause: Option<Instant>,
    /// The order that ended last other than well.
    given_up: Option<String>,

    orders_sent: u32,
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
            // In the order of the fleet's runs, which the robot's list does not tell.
            boot_id: Uuid::now_v7().to_string(),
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
            finished: VecDeque::new(),
            pause: None,
            stop: false,
            stops_over: Vec::new(),
            said: false,
            let_go: false,
            by_person: false,
            owes_hold: false,
            holds_over: Vec::new(),
            asked_pause: None,
            given_up: None,
            orders_sent: 0,
            instants_sent: 0,
            actions_made: 0,
        }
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
        if message.connection_state == ConnectionState::Online {
            // The link may have dropped and come back with the last will still on its
            // way, so every one of these is a robot that connected.
            self.online_since = Some(now.at);
            self.rejoined = true;
            self.said = false;
            self.asked_state = None;
            self.asked_facts = None;
            self.announce(now, out);
        } else {
            self.online_since = None;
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

    fn hear_state(&mut self, state: State, now: Now, out: &mut Vec<Out>) {
        self.name(&state.header);
        self.online_since.get_or_insert(now.at);
        self.heard = Some(now.at);
        self.asked_state = None;
        if self
            .pause
            .as_ref()
            .is_some_and(|p| lists(&state, &p.action.action_id))
        {
            self.pause = None;
        }
        self.note_stop(&state);
        self.said = true;
        self.note_pause(&state);
        self.settle_pause(&state, now, out);
        if self.job.is_none()
            && under_way(&state)
            && let Some(order) = OrderBook::resumed(&state)
            && let Some((task, attempt)) = crate::order::task_of(order.id())
        {
            tracing::info!(robot = %self.serial, %task, "an order taken up from the robot's report");
            self.job = Some(Job {
                task,
                attempt,
                order,
                held: None,
                releases: Vec::new(),
                sent_at: None,
                answer: None,
                answer_by: now.at,
                ending: None,
                ending_since: None,
            });
        }
        self.read_order(&state, now, out);
        // Heard of only after the stop, which ends every order.
        if self.stopped()
            && let Some(job) = &mut self.job
        {
            job.give_up(EMERGENCY_STOP, now);
        }
        // Carried out while no fleet ran, so no order here told of it.
        if self.job.is_none()
            && self.given_up.as_ref() != Some(&state.order_id)
            && let Some(task) = finished_in(&state)
        {
            self.note_finished(task);
        }
        self.state = Some(state);
        self.switch_layout();
        self.learn_way();
        self.go_on(now, out);
        self.report(now, out);
    }

    /// Follows the emergency stop on the robot. Until the robot lists the pause asked
    /// for, what it says is from before the stop. From then on the stop stands while
    /// the robot is paused or brakes for it, and is over once it is neither.
    ///
    /// So a fleet that just started learns of a stop of a run before. Once a stop is
    /// over its entry stays in the list, and a person or traffic may pause the robot
    /// next: that is no stop.
    fn note_stop(&mut self, state: &State) {
        let asked = self.pause.as_ref();
        if asked.is_some_and(|asked| is_for(&asked.action.action_id, STOP)) {
            return;
        }
        let stops: Vec<_> = state
            .instant_action_states
            .iter()
            .filter(|a| is_for(&a.action_id, STOP) && a.action_status != ActionStatus::Failed)
            // While a stop stands, its run asks for no pause of traffic's nor its end.
            .filter(|a| last_of_its_run(state, &a.action_id))
            .collect();
        if state.paused || stops.iter().any(|a| !ended(a.action_status)) {
            self.stop |= stops
                .iter()
                .any(|a| !self.stops_over.contains(&a.action_id));
        } else {
            self.stop = false;
            self.stops_over = stops.iter().map(|a| a.action_id.clone()).collect();
        }
    }

    /// Notes whose pause the robot stands in. The standard has one pause for all who
    /// ask, so one a person sets while traffic's stands cannot be told from it.
    fn note_pause(&mut self, state: &State) {
        if !state.paused {
            self.by_person = false;
            let mut over = state.instant_action_states.iter();
            self.holds_over = over
                .by_ref()
                .filter(|a| is_for(&a.action_id, HOLD) && ended(a.action_status))
                .map(|a| a.action_id.clone())
                .collect();
        } else if !self.stopped() && !self.held_by_traffic(state) {
            self.by_person = true;
        }
        if self.by_person {
            // What is not on the robot yet would be taken for the reason it stands, or
            // end the pause.
            let traffics = |p: &mut Asked| !is_for(&p.action.action_id, STOP);
            if let Some(asked) = self.pause.take_if(traffics) {
                self.owes_hold |= is_for(&asked.action.action_id, HOLD);
            }
        }
    }

    /// Asks for what traffic wants and the robot does not do yet.
    fn settle_pause(&mut self, state: &State, now: Now, out: &mut Vec<Out>) {
        if self.stopped() || self.pause.is_some() {
            return;
        }
        // Not at once again of a robot that just refused.
        let mut listed = state.instant_action_states.iter();
        let refused =
            listed.any(|a| is_for(&a.action_id, GO) && a.action_status == ActionStatus::Failed);
        let waits = refused
            && self
                .asked_pause
                .is_some_and(|at| now.at.saturating_duration_since(at) < AGAIN_AFTER);
        if self.let_go && !self.by_person && !waits && self.held_by_traffic(state) {
            self.ask_pause("stopPause", GO, now, out);
        } else if self.owes_hold && !state.paused {
            self.hold_for_traffic(now, out);
        }
    }

    /// Whether the pause the robot stands in, or still brakes for, is one of traffic's:
    /// the last pause, or end of one, that any fleet run asked for and the robot did not
    /// refuse. The standard promises no order of the list, so the ids tell which was
    /// last. A pause a person set at the robot is not listed.
    fn held_by_traffic(&self, state: &State) -> bool {
        let listed = state.instant_action_states.iter();
        let ours = listed
            .filter(|a| a.action_status != ActionStatus::Failed)
            .filter_map(|a| {
                let (run, number) = pause_asked(&a.action_id)?;
                // No run is later than this one, whatever the clock did.
                Some(((run == self.boot_id, run, number), a))
            });
        let last = ours.max_by(|(a, _), (b, _)| a.cmp(b));
        last.is_some_and(|(_, a)| {
            is_for(&a.action_id, HOLD)
                && (state.paused || !ended(a.action_status))
                && !self.holds_over.contains(&a.action_id)
        })
    }

    /// Has the robot stand for traffic, at once or once a pause that is not traffic's
    /// is over. A robot that has said nothing since it connected may stand in such a
    /// one.
    fn hold_for_traffic(&mut self, now: Now, out: &mut Vec<Out>) {
        self.let_go = false;
        self.owes_hold = self.by_person || self.stopped() || !self.said;
        if !self.owes_hold {
            self.ask_pause("startPause", HOLD, now, out);
        }
    }

    /// Lets the robot drive as far as traffic goes: a pause of traffic's is ended, one on
    /// its way to the robot included, and no other.
    fn let_traffic_go(&mut self, now: Now, out: &mut Vec<Out>) {
        self.let_go = true;
        self.owes_hold = false;
        let hold = |p: &mut Asked| is_for(&p.action.action_id, HOLD);
        let coming = self.pause.take_if(hold).is_some();
        let state = self.state.as_ref();
        let holds = coming || state.is_some_and(|state| self.held_by_traffic(state));
        // One not heard since it connected may stand in a pause of a person's, or in an
        // emergency stop of a fleet run before this.
        if holds && self.said && !self.by_person && !self.stopped() {
            self.ask_pause("stopPause", GO, now, out);
        }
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

    /// Reads what became of the order, and lets it go once it is over.
    fn read_order(&mut self, state: &State, now: Now, out: &mut Vec<Out>) {
        let Some(job) = self.job.as_mut() else {
            return;
        };
        let outcome = job.order.read(state);
        if job.order.taken()
            && let Some(answer) = job.answer.take()
        {
            let _ = answer.send(Ok(AdapterAck::Accepted));
        }
        let ended = match outcome {
            Outcome::Unheard | Outcome::UnderWay => return,
            Outcome::Done => None,
            Outcome::Refused(why) if !job.order.taken() => {
                if let Some(answer) = job.answer.take() {
                    let _ = answer.send(Ok(AdapterAck::Rejected { reason: why }));
                    self.job = None;
                    return;
                }
                Some(why)
            }
            // The robot drives on to the end of what it holds and takes no more: it
            // is called off, and the fleet hears of it once it stands.
            Outcome::Refused(why) => {
                tracing::warn!(robot = %self.serial, task = %job.task, %why, "the robot refused an update of its order");
                job.give_up(PATH_REFUSED, now);
                return;
            }
            Outcome::Failed(why) => {
                if under_way(state) {
                    job.give_up(&why, now);
                    return;
                }
                Some(why)
            }
            Outcome::Cancelled => Some(job.ending.take().unwrap_or_else(|| CANCELLED.to_owned())),
            Outcome::Dropped => Some(PATH_DROPPED.to_owned()),
        };
        let (robot_id, task_id, attempt) = (self.robot_id, job.task, job.attempt);
        self.given_up = ended.is_some().then(|| job.order.id().to_owned());
        self.job = None;
        match ended {
            None => self.note_finished(task_id),
            Some(error) => out.push(Out::Event(RobotTaskEvent::TaskFailed {
                robot_id,
                task_id,
                error,
                handshake: None,
                door: None,
                attempt,
            })),
        }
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

    /// Sends `task` as an order. The answer comes once the robot says it holds the
    /// order or refuses it.
    pub fn dispatch(&mut self, task: &TaskSpec, now: Now) -> (DispatchReceipt, Vec<Out>) {
        let mut out = Vec::new();
        let receipt = match self.take_task(task, now) {
            Ok(Some(answer)) => {
                self.send_order(now, &mut out);
                DispatchReceipt::due(answer, now.at + ANSWER_WITHIN)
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
        Ok((state, facts))
    }

    /// Takes `task` up as the order to send, and says where its answer will come;
    /// `None` when the robot has it already. `Err` holds the answer to give instead.
    fn take_task(
        &mut self,
        task: &TaskSpec,
        now: Now,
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
        if under_way(state) {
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
        let actions = task_actions(task).map_err(|e| refused(&e.to_string()))?;
        if let Some(action) = actions.iter().find(|a| !facts.does_on_node(&a.action_type)) {
            return Err(refused(&format!(
                "the robot's factsheet lists no action `{}` on a node",
                action.action_type
            )));
        }
        let ids = match (&task.route[..], &task.equipment, &task.target) {
            ([], Some(step), _) => vec![step.contact_node.clone()],
            ([], None, Some(target)) => vec![target.place().to_owned()],
            (route, ..) => route.to_vec(),
        };
        let Some(at) = state.mobile_robot_position.as_ref().filter(|p| p.localized) else {
            return Err(refused("the robot does not say where it is"));
        };
        let route = layout
            .route(&ids, Some((at.x, at.y)), facts)
            .map_err(|why| refused(&why))?;
        // Brought back onto the network, the robot must not turn on the spot where
        // it stands.
        if task.rejoin && route.lead_in {
            let way = (route.nodes[1].y - at.y).atan2(route.nodes[1].x - at.x);
            let off = way - at.theta;
            if off.sin().atan2(off.cos()).abs() > REJOIN_MAX_OFF_AXIS_RAD {
                return Err(refused(REJOIN_NEEDS_TURN));
            }
        }
        let released = task.released_until.unwrap_or(u32::MAX);
        let order = OrderBook::new(task.task_id, task.attempt, route, actions, released)
            .map_err(|e| refused(&e.to_string()))?;
        let (answer, answers) = mpsc::channel();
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
            answer: Some(answer),
            answer_by: now.at + ANSWER_WITHIN,
            ending: None,
            ending_since: None,
        });
        Ok(Some(answers))
    }

    /// Carries out `interrupt`. Accepted is on its way: the robot's reports say what
    /// came of it, and until they do it is sent again.
    pub fn interrupt(&mut self, interrupt: &Interrupt, now: Now) -> (AdapterAck, Vec<Out>) {
        let mut out = Vec::new();
        let accepted = match interrupt {
            Interrupt::CancelTask { task_id } => {
                let job = self.job.as_mut().filter(|job| job.task == *task_id);
                let held = job.is_some();
                if let Some(job) = job {
                    job.give_up(CANCELLED, now);
                    self.send_cancel(now, &mut out);
                }
                held.then_some(()).ok_or("the robot does not hold the task")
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
                if self.stopped() {
                    Err(
                        "stopped by the fleet's emergency stop: a person ends the pause at the robot",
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
                    job.releases.push((*revision, *released_until));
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

    /// The nearest the standard has to an emergency stop: the robot stops driving and
    /// gives its order up. Its own safety functions stay what they are.
    fn stop(&mut self, now: Now, out: &mut Vec<Out>) {
        // One it stands in already is not asked for again: a person would have to end
        // it twice.
        if !(self.stop && self.said && self.pause.is_none()) {
            self.stop = true;
            self.ask_pause("startPause", STOP, now, out);
        }
        if let Some(job) = self.job.as_mut() {
            job.give_up(EMERGENCY_STOP, now);
        }
        self.send_cancel(now, out);
    }

    /// Whether the fleet's emergency stop stands on the robot, from when it is asked
    /// for.
    const fn stopped(&self) -> bool {
        self.stop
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
        if init.emergency_stop {
            self.stop(now, &mut out);
        } else if verdict == Some(ReclaimAction::Cancel) {
            if let Some(job) = self.job.as_mut() {
                job.give_up(CANCELLED, now);
            }
            self.send_cancel(now, &mut out);
        }
        if !again && !init.emergency_stop && !self.stopped() {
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
        if self.facts.is_none() && due(self.asked_facts, ASK_FACTS_AFTER) {
            self.asked_facts = Some(now.at);
            self.ask("factsheetRequest", now, &mut out);
        }
        let pace = self.facts.as_ref().map_or(ASK_STATE_AFTER, |facts| {
            Duration::from_secs_f64(facts.min_state_interval.min(60.0)).max(ASK_STATE_AFTER)
        });
        if due(self.heard, pace) && due(self.asked_state, pace) {
            self.asked_state = Some(now.at);
            self.ask("stateRequest", now, &mut out);
        }
        // What traffic asked for before the robot connected waits for its first word: it
        // may stand in a pause of a person's by now. A stop does not wait.
        if let Some(asked) = &self.pause
            && (self.said || is_for(&asked.action.action_id, STOP))
            && due(Some(asked.sent_at), AGAIN_AFTER)
        {
            let action = asked.action.clone();
            self.pause = Some(Asked {
                action: action.clone(),
                sent_at: now.at,
            });
            self.send_instant(action, now, &mut out);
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
        if let Some(job) = &self.job
            && due(job.sent_at, self.order_pace())
        {
            if job.ending.is_some() {
                self.send_cancel(now, &mut out);
            } else if job.order.awaits_word() && (job.order.taken() || now.at < job.answer_by) {
                self.send_order(now, &mut out);
            }
        }
        self.clear_instants(now, &mut out);
        out
    }

    /// How long between two sends of an order: no less than the robot asks for.
    fn order_pace(&self) -> Duration {
        self.facts.as_ref().map_or(AGAIN_AFTER, |facts| {
            Duration::from_secs_f64(facts.min_order_interval.min(60.0)).max(AGAIN_AFTER)
        })
    }

    /// Tells the robot to clear its ended instant actions once they pile up. Not
    /// while one of them is still to be read for what became of it, nor by a report from
    /// before the robot connected: a pause may have got to it since.
    fn clear_instants(&mut self, now: Now, out: &mut Vec<Out>) {
        let waits = !self.said
            || self.pause.is_some()
            || self.stopped()
            || self.job.as_ref().is_some_and(|j| j.ending.is_some());
        let piled = self.state.as_ref().is_some_and(|state| {
            let count = state
                .instant_action_states
                .iter()
                .filter(|a| ended(a.action_status))
                .count();
            // A pause standing is told apart by its entry in the list, and one that is
            // over must not be read, by this fleet run or the next, as one that stands.
            let over = lists_for(state, STOP) || lists_for(state, HOLD);
            let mut listed = state.instant_action_states.iter();
            let brakes =
                listed.any(|a| pause_asked(&a.action_id).is_some() && !ended(a.action_status));
            (count >= CLEAR_AFTER || over) && !state.paused && !brakes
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
            job.order.learn(route);
        }
    }

    /// Sends the next update if the fleet released more, or gives the order up where
    /// it cannot be told more.
    fn go_on(&mut self, now: Now, out: &mut Vec<Out>) {
        let Some(job) = self.job.as_mut() else {
            return;
        };
        if job.ending.is_some() {
            if job.sent_at.is_none() {
                self.send_cancel(now, out);
            }
        } else if job.order.advance() {
            self.send_order(now, out);
        } else if job.order.cannot_grow() && self.active.is_some() && self.facts.is_some() {
            tracing::warn!(robot = %self.serial, task = %job.task, "the way of an order taken up from the robot is not known: it is called off, to go out again");
            job.give_up(PATH_DROPPED, now);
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
        if let Ok(payload) = serde_json::to_vec(&order) {
            self.orders_sent = self.orders_sent.wrapping_add(1);
            out.push(Out::Order(payload));
        }
    }

    fn send_cancel(&mut self, now: Now, out: &mut Vec<Out>) {
        if let Some(job) = self.job.as_mut().filter(|job| job.ending.is_some()) {
            job.sent_at = Some(now.at);
            let action = job.order.cancel();
            self.send_instant(action, now, out);
        }
    }

    fn ask(&mut self, action: &str, now: Now, out: &mut Vec<Out>) {
        let id = self.action_id("ask");
        self.send_instant(instant(action, id), now, out);
    }

    /// Asks for a pause or its end, in place of one the robot has not listed yet.
    fn ask_pause(&mut self, action: &str, why: &str, now: Now, out: &mut Vec<Out>) {
        let action = instant(action, self.action_id(why));
        self.asked_pause = Some(now.at);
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
        robot.completed_tasks = self.finished.iter().copied().collect();
        robot.held_route = job
            .and_then(|job| job.held.as_ref())
            .map(|(held, _)| HeldRouteReport {
                route: Some(held.clone()),
            });
        robot.handover.boot_id = Some(self.boot_id.clone());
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
            let stops = code == EMERGENCY_STOPPED;
            alarms.push(ReportedAlarm {
                code: code.to_owned(),
                grade: if stops {
                    AlarmGrade::Emergency
                } else {
                    AlarmGrade::Warning
                },
                message: message.to_owned(),
                recovery: AlarmRecovery::Auto,
                blocks_work: Some(blocks),
                category: None,
                params: params
                    .iter()
                    .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                    .collect(),
            });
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
        if let Some(layout) = &self.active
            && has_map(state, &layout.reference().map) != Some(true)
        {
            raise(
                MAP_NOT_ENABLED,
                false,
                "the robot does not have the fleet's current map switched on, so it is given no work - load the map on the robot or switch it on",
                &[("map", &layout.reference().map)],
            );
        }
        let late = |since: Instant| now.at.saturating_duration_since(since) >= CANCEL_WITHIN;
        if let Some(job) = &self.job
            && job.ending_since.is_some_and(late)
        {
            raise(
                CANCEL_UNANSWERED,
                true,
                "the robot was told to give up its order and has not said it did - it is told again; check the robot",
                &[("task", &job.task.to_string())],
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
        if self.stopped() {
            raise(
                STOPPED_BY_PAUSE,
                true,
                "the fleet's emergency stop paused this robot: a VDA 5050 robot cannot be put into an emergency stop from here - once it is safe, end the pause at the robot",
                &[],
            );
        }
        alarms
    }
}

impl Job {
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

const fn ended(status: ActionStatus) -> bool {
    matches!(status, ActionStatus::Finished | ActionStatus::Failed)
}

/// Whether the robot still carries out the order it names.
fn under_way(state: &State) -> bool {
    let over = state.node_states.is_empty()
        && state.edge_states.is_empty()
        && state.action_states.iter().all(|a| ended(a.action_status));
    !state.order_id.is_empty() && !over
}

fn lists(state: &State, action_id: &str) -> bool {
    state
        .instant_action_states
        .iter()
        .any(|a| a.action_id == action_id)
}

/// Whether the robot lists an action the fleet asked for as `why`.
fn lists_for(state: &State, why: &str) -> bool {
    let mut listed = state.instant_action_states.iter();
    listed.any(|a| is_for(&a.action_id, why))
}

/// The fleet run that asked for the pause, or the end of one, of this id, and its number
/// among the actions of that run.
fn pause_asked(action_id: &str) -> Option<(&str, u64)> {
    let mut parts = action_id.split('.');
    let (run, why, number) = (parts.next()?, parts.next()?, parts.next()?);
    let number = number.parse().ok()?;
    [HOLD, STOP, GO].contains(&why).then_some((run, number))
}

/// Whether the robot lists no later pause, or end of one, that the same fleet run asked
/// for than `action_id` and the robot did not refuse.
fn last_of_its_run(state: &State, action_id: &str) -> bool {
    let Some((run, number)) = pause_asked(action_id) else {
        return false;
    };
    let mut listed = state.instant_action_states.iter();
    !listed.any(|a| {
        a.action_status != ActionStatus::Failed
            && pause_asked(&a.action_id).is_some_and(|(r, n)| r == run && n > number)
    })
}

/// Whether the fleet asked for the action of this id as `why`.
fn is_for(action_id: &str, why: &str) -> bool {
    action_id.split('.').nth(1) == Some(why)
}

#[cfg(test)]
mod tests;
