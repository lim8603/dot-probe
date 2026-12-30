//! Fleet Runtime (asynchronous) — the Robot Session Actor model over tokio
//! (ADR-015 §2–§5).
//!
//! [`FleetRuntime`] drives the shared [`FleetCore`]. It gives every robot its own
//! tokio task — a *Robot Session Actor* (Digital Twin, ADR-015 §2) — and lets
//! the 5 Hz tick read from and write to those Actors over channels:
//!
//! ```text
//! Actor → Tick   watch<RobotReport>   "latest only"   (snapshot + breaker count)
//! Tick  → Actor  mpsc<Command>        "no loss"        (dispatch / interrupt)
//! Actor → Safety mpsc<SafetyEvent>    "no loss"        (Fast Path, immediate)
//! ```
//!
//! # `std::mpsc` → async bridge
//!
//! [`FleetInterfacePort`](probe_fleet_interface::FleetInterfacePort) is
//! synchronous (`std::sync::mpsc`). Each Actor **polls** its port on a sub-tick
//! interval ([`DEFAULT_POLL_DT_MS`]) via the synchronous
//! [`RobotSession::reconcile`], then republishes onto the async channels. This
//! keeps the decision core unchanged and spawns **zero** blocking threads
//! (ADR-015 §5). A dispatch is sent without waiting for the robot's answer,
//! which the Actor collects as it comes, so an emergency stop never queues
//! behind it (ADR-015 §11). An interrupt, which waits on the robot's
//! adapter, first hands the worker's other tasks to another thread
//! (`off_worker`): an adapter stuck in that call would otherwise hold the
//! worker and the timers the tick runs on, and one robot's fault must stay its
//! own (ADR-015 §11). The alternatives trade differently: a per-robot
//! `spawn_blocking` `recv()` cuts latency but brings back a blocking thread per
//! robot, and an async-native push port removes the bridge entirely but changes
//! the port contract (ADR-001/006).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, mpsc, oneshot, watch};
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;
use uuid::Uuid;

use probe_event::EventLog;
use probe_fleet_interface::ScanSource;
use probe_fleet_interface::capability::{self, Channel};
use probe_fleet_interface::{
    AdapterAck, Capabilities, InitRobot, Interrupt, LinkMedium, RobotFaultState, RobotModeState,
    RobotTaskEvent, TaskSpec,
};
use probe_orchestration::{PlannerPort, SchedulerPort, TrafficPort};

use crate::bundle_shelf::BundleShelf;
use crate::clock;
use crate::comms_config::CommsConfig;
use crate::estop_latch::{EstopLatch, LatchCause, Person, Stage, StopScope, StoppedBy};
use crate::fleet_core::pose_requests::POSE_ANSWER_WITHIN;
use crate::fleet_core::{FleetCore, ProcessOutcome, RobotInput, TickReport, UpdateReadySignal};
use crate::intake_config::IntakeConfig;
use crate::layout_rollout::{LayoutRollout, RobotLayouts, RolloutPlan};
use crate::layout_rollout_config::LayoutRolloutConfig;
use crate::mission::Mission;
use crate::network_config::NetworkConfig;
use crate::order_retention_config::OrderRetentionConfig;
use crate::place_check::{Known, Placing, Stretch};
use crate::robot_handover::{InitIntent, SettingsNotice, SettingsTracker};
use crate::session::RobotSession;
use crate::signal_map::SignalNote;
use crate::site_policy::{LadenCancel, OnMismatch};
use crate::snapshot::RobotSnapshot;
use crate::tick_times::{Lap, Phase, TickTimes};

mod estop;

/// Default number of consecutive task failures at which a robot trips the circuit breaker.
pub const DEFAULT_CIRCUIT_BREAKER_THRESHOLD: u32 = 3;

/// Default Actor poll period — how often each Actor drains its port's sync
/// channels and republishes (sub-tick: 5 polls per 200 ms tick).
pub const DEFAULT_POLL_DT_MS: u64 = 40;

/// Default bound on how long a tick waits for its dispatches' answers, all of
/// them together; one not come by then is awaited across ticks.
pub const DEFAULT_ACK_TIMEOUT_MS: u64 = 50;

/// How long the stored emergency stop latch may stay unread before it stands
/// as an alarm. A boot that reaches its database reads it within a second;
/// this leaves room for the database to come up with the fleet.
pub const LATCH_UNREAD_GRACE: Duration = Duration::from_secs(30);

/// How long a dispatch's answer is awaited before the fleet says it is still
/// waiting. Longer than any adapter waits on its robot (conduit MQTT: 10 s), so
/// only an Actor stuck in its port gets here. Its work is not offered again:
/// the robot may have taken it, and another robot would then run it too. The
/// stuck Actor stops reporting, so its robot reads as silent and the comms
/// alarm stands meanwhile.
const ANSWER_WAIT_LIMIT: Duration = Duration::from_secs(15);

/// How long a tick waits for the ledger to hold what its robot commands carry
/// out. A ledger that commits in time costs a few ms; one that does not holds
/// the commands back to a later tick instead of stalling the loop, and is not
/// waited on again until it has caught up.
pub const DISPATCH_COMMIT_WAIT: Duration = Duration::from_millis(250);

/// How long robot commands may stay held back for the ledger before the hold
/// stands as the stalled alarm. One slow commit holds them a tick or two and
/// they go out once it lands, which needs no one; a ledger that keeps falling
/// behind does. Well inside the drive stall limit, so a robot left without its
/// command is never left standing without an alarm.
pub const DISPATCH_HOLD_GRACE: Duration = Duration::from_secs(5);

/// Whether a tick may wait on the ledger before it sends robot commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CommitWait {
    /// It may wait up to [`DISPATCH_COMMIT_WAIT`].
    Open,
    /// A wait already ended with the ledger behind, and it has not caught up.
    Spent,
}

/// What the ledger does not hold of all it was handed: not written in time, or refused.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Unwritten {
    /// The orders whose latest row it lacks.
    pub orders: HashSet<Uuid>,
    /// The robots it lacks the latest record of the work they may have for, or of the way
    /// they may be driving.
    pub robots: HashSet<Uuid>,
}

/// What a tick waits on before it sends robot commands and update-ready
/// signals: the ledger holding the tick's decision. See ADR-077.
pub trait DispatchGate: Send {
    /// Whether the ledger holds everything handed over before now.
    fn keeps_up(&self) -> bool;

    /// Whether the ledger is not taking writes at all.
    fn ledger_down(&self) -> bool {
        false
    }

    /// Whether the ledger holds `order` as it was last handed over.
    fn holds(&self, _order: Uuid) -> bool {
        self.keeps_up()
    }

    /// The orders among `stamps` whose rows [`settle`](Self::settle) is to be
    /// handed: every one, unless the gate remembers the stamp each order was
    /// last handed over under and asks only for those that moved.
    fn wants(&self, stamps: &[(Uuid, crate::fleet_core::LedgerStamp)]) -> HashSet<Uuid> {
        stamps.iter().map(|(order, _)| *order).collect()
    }

    /// Hand over `offer` and wait up to `within` for it to be durable.
    /// Returns what the ledger does not hold then. A row that stands as it was
    /// written before is held, however far behind the ledger is with the rest.
    fn settle(
        &mut self,
        offer: crate::fleet_core::LedgerOffer,
        within: Duration,
    ) -> impl std::future::Future<Output = Unwritten> + Send;
}

/// The gate of a fleet without a ledger: there is none to wait on.
enum NoGate {}

impl DispatchGate for NoGate {
    fn keeps_up(&self) -> bool {
        match *self {}
    }

    async fn settle(&mut self, _: crate::fleet_core::LedgerOffer, _: Duration) -> Unwritten {
        match *self {}
    }
}

const COMMAND_BUFFER: usize = 32;
const EVENTS_BUFFER: usize = 1024;
/// Counter rows on their way to the ledger. A robot reports one every few
/// minutes and again on connecting, so this holds every robot reconnecting at
/// once with room to spare.
const COUNTERS_BUFFER: usize = 4096;
/// Link drops on their way to the ledger. Each ends a gap of seconds, so even
/// every robot dropping at once fits with room to spare.
const LINK_DROPS_BUFFER: usize = 4096;
/// Reports on their way to the signal map. Its keeper only adds them up, so a
/// few seconds of a large fleet's reports are more than it ever leaves waiting.
const SIGNAL_BUFFER: usize = 8192;
const SAFETY_BUFFER: usize = 256;

/// Bound on how long an interrupt send may wait on a saturated Actor command
/// channel. An Actor drains its channel every poll (≤ [`DEFAULT_POLL_DT_MS`]),
/// so a buffer that stays full this long means the Actor is wedged — and an
/// unbounded `send().await` there would wedge the caller's loop with it.
const INTERRUPT_SEND_TIMEOUT: Duration = Duration::from_secs(1);

/// How often a robot that reports no emergency stop while the fleet's latch
/// stands is sent one again: soon enough to stop a robot that came back, sparse
/// enough that one refusing it does not flood the log.
const LATCH_RESEND_EVERY: Duration = Duration::from_secs(1);

/// What kind of safety-critical condition the Fast Path observed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SafetyKind {
    /// The robot entered an emergency stop.
    EmergencyStop,
    /// The robot's session lost contact (channel closed). Nothing raises this kind yet.
    ConnectionLost,
}

/// A safety-critical event routed on the immediate Fast Path (ADR-015 §1),
/// independent of the 5 Hz tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SafetyEvent {
    /// The robot that raised the event.
    pub robot_id: Uuid,
    /// The kind of safety condition.
    pub kind: SafetyKind,
}

/// The value an Actor publishes over its `watch` channel: the latest snapshot
/// plus its circuit-breaker count (so the tick can compute `tripped`).
#[derive(Debug, Clone)]
pub struct RobotReport {
    /// Latest digital-twin snapshot.
    pub snapshot: RobotSnapshot,
    /// Consecutive task failures since the last success.
    pub consecutive_failures: u32,
    /// When the robot was last heard, so a reader can judge its silence even
    /// when the Actor stopped publishing.
    pub heard_at: Option<Instant>,
    /// Doubts on the robot's link and how far it was heard steadily since.
    pub link: crate::session::LinkMarks,
    /// What the robot last said it makes of the settings it was handed.
    pub settings: Option<Arc<probe_fleet_interface::RobotSettingsReport>>,
    /// How far the robot is with letting go of the fleet's last stop of it.
    pub(crate) release: estop::Released,
}

/// The answer of a Robot Session Actor to work it did not send its robot, which the fleet
/// stopped since: no word of the robot's.
const NOT_SENT_UNDER_STOP: &str = "not sent: the fleet stopped the robot";

/// A command the tick sends to a Robot Session Actor.
enum Command {
    /// Dispatch a task; the Actor replies with the adapter's answer, or `None`
    /// when the adapter could not be asked.
    ///
    /// Boxed: [`TaskSpec`] carries the full mission fidelity a conduit dispatch
    /// needs (ADR-052 §4), which would otherwise dwarf the other variants.
    Dispatch {
        spec: Box<TaskSpec>,
        ack: oneshot::Sender<Option<AdapterAck>>,
    },
    /// Intervene mid-task (cancel, pause, emergency stop, …).
    Interrupt(Interrupt),
    /// A traffic hold (pause or resume) the core decided, sent like
    /// [`Command::Interrupt`]. Kept apart so a hold the core decides tick after
    /// tick is queued once while the robot does not answer: see
    /// [`TrafficQueue`]. Carries the number the queue gave it.
    Traffic(u64, Interrupt),
    /// Clear the circuit breaker: a person resumed or settled the work held on this robot.
    ResetBreaker,
    /// Take a failure off the circuit breaker's count: that work is laid to its place.
    ForgiveFailure(Uuid),
    /// A person has seen to where the robot says it is: its place is taken again.
    TrustPlace,
    /// Where the fleet knows the robot to have been, more being known now than as it was
    /// registered, and how long it is heard before it is believed elsewhere.
    WasOn(Known, Duration),
    /// Forget a task the fleet ended for a robot that no longer holds it.
    ForgetTask(Uuid),
    /// Hand the robot the fleet's handover for one boot. See ADR-088.
    Init(Box<InitRobot>),
    /// Send the robot one scope of what changes while it runs. See ADR-088.
    Sync(Box<probe_fleet_interface::SyncRobot>),
    /// Ask the robot a command on its lifetime counters; its answer, or none by
    /// the adapter's deadline, goes to `reply`. See ADR-091.
    Counters {
        command: probe_fleet_interface::CountersCommand,
        reply: oneshot::Sender<CountersReply>,
    },
    /// Stop the Actor task.
    Shutdown,
}

/// A place for a robot's Actor to send it.
#[derive(Debug, Clone)]
struct PoseOrder {
    request: Uuid,
    given: probe_fleet_interface::PoseGiven,
    /// Not sent from then on: the fleet waits for no answer by then, and the place says
    /// where the robot stood, not where it stands.
    until: Instant,
}

/// The traffic holds queued to one robot's Actor, shared by the tick that
/// queues them and the Actor that takes them.
///
/// The core decides a pause again on every tick a robot it holds is not seen
/// holding still, and a robot that does not answer is not seen at all. Its
/// Actor takes one interrupt per answer deadline, so without this its queue
/// filled within seconds, the tick then waited on the full queue, and the robot
/// was sent the whole backlog at once when it answered again. A hold equal to
/// the last one queued and not yet taken is not queued again; the queue keeps
/// its order, so a pause is still not overtaken by a later resume or dispatch.
///
/// Holds are numbered so that only what the queue really holds counts as
/// waiting: a hold is marked waiting once it is in the queue and only if the
/// Actor has not already taken it, and taking one clears every hold queued
/// before it, equal or not.
#[derive(Debug, Default)]
struct TrafficQueue {
    /// The number of the last hold queued, from 1.
    queued: u64,
    /// The number of the last hold the Actor took.
    taken: u64,
    /// The last hold queued and not yet taken, with its number.
    waiting: Option<(u64, Interrupt)>,
}

/// Shared between a robot's handle and its Actor.
type TrafficQueued = Arc<Mutex<TrafficQueue>>;

impl TrafficQueue {
    /// The number for `hold`, or `None` when the same hold is already waiting.
    fn number(&mut self, hold: &Interrupt) -> Option<u64> {
        if self.waiting.as_ref().is_some_and(|(_, w)| w == hold) {
            return None;
        }
        self.queued += 1;
        Some(self.queued)
    }

    /// Marks hold `number` waiting once it is in the queue, unless the Actor
    /// already took it.
    fn queued(&mut self, number: u64, hold: Interrupt) {
        if number > self.taken {
            self.waiting = Some((number, hold));
        }
    }

    /// The Actor took hold `number`, and so every hold queued before it.
    fn took(&mut self, number: u64) {
        self.taken = self.taken.max(number);
        if self.waiting.as_ref().is_some_and(|(n, _)| *n <= number) {
            self.waiting = None;
        }
    }
}

/// Locks a robot's traffic queue; a panic elsewhere leaves its numbers usable.
fn traffic_queue(queue: &Mutex<TrafficQueue>) -> std::sync::MutexGuard<'_, TrafficQueue> {
    queue
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A dispatch an Actor took whose answer has not come back yet.
struct AwaitedAnswer {
    robot_id: Uuid,
    sent_at: Instant,
    answer: oneshot::Receiver<Option<AdapterAck>>,
    /// The robot's reports on the task that came before its answer. The core
    /// holds the task as not yet taken until then and would drop them, an
    /// ending among them for good; they are handed over once the answer is in.
    reports: Vec<(Uuid, RobotTaskEvent)>,
    /// Whether the wait past [`ANSWER_WAIT_LIMIT`] was logged.
    overdue: bool,
}

/// The tick-side handle to one Robot Session Actor.
pub struct RobotActorHandle {
    robot_id: Uuid,
    serial_number: Option<String>,
    capabilities: Capabilities,
    /// What the adapter reported at registration, kept so a withdrawn
    /// declaration has something to fall back to. See ADR-039.
    reported_capabilities: Capabilities,
    report_rx: watch::Receiver<RobotReport>,
    command_tx: mpsc::Sender<Command>,
    /// The way the robot is let drive, for its Actor to check its places against. Not a
    /// command: those wait behind the answer to a dispatch, and the robot's reports do not.
    way_tx: watch::Sender<Vec<Stretch>>,
    /// The place to send the robot. Not a command either: one takes the place of the one
    /// before, which may not have been sent yet.
    pose_tx: watch::Sender<Option<PoseOrder>>,
    /// The nodes of the way last put there.
    way_told: Vec<String>,
    /// Shared with the Actor. See [`TrafficQueued`].
    traffic_queued: TrafficQueued,
    join: JoinHandle<()>,
    comms: Arc<CommsConfig>,
}

impl RobotActorHandle {
    /// The robot this Actor manages.
    #[must_use]
    pub fn robot_id(&self) -> Uuid {
        self.robot_id
    }

    /// The master-data serial this robot is called by: the one the latest
    /// roster naming it gave, else the one it registered with. `None` once a
    /// roster gives that name to another robot.
    #[must_use]
    pub fn serial_number(&self) -> Option<&str> {
        self.serial_number.as_deref()
    }

    /// The robot's declared capabilities.
    #[must_use]
    pub fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    /// The latest report this Actor published.
    ///
    /// A robot whose Actor has ended reads as silent: the report holds only the
    /// last thing it said, and nothing will update it again. So does one not
    /// heard for the offline threshold, judged here because an Actor stuck in a
    /// port call never judges again.
    #[must_use]
    pub fn latest_report(&self) -> RobotReport {
        let mut report = self.report_rx.borrow().clone();
        let after = self.comms.offline_after();
        let after = after.max(report.snapshot.reports_within);
        let quiet = report
            .heard_at
            .is_some_and(|heard| clock::since(heard) >= after);
        if report.snapshot.reported && (self.join.is_finished() || quiet) {
            report.snapshot.silent = true;
            report.snapshot.settling = false;
        }
        report
    }
}

impl std::fmt::Debug for RobotActorHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RobotActorHandle")
            .field("robot_id", &self.robot_id)
            .finish_non_exhaustive()
    }
}

/// A robot's answer to a counters command, or why none came.
pub type CountersReply =
    Result<probe_fleet_interface::CountersAnswer, probe_fleet_interface::AdapterError>;

/// The answer a counters command for `feature` gets at once, from what the
/// fleet last heard of the robot, without the robot being asked; `None` when
/// it may be sent.
///
/// A robot not heard is not connected. What the robot carries is known only
/// from the announcement of the boot it is on: before that, or with an earlier
/// boot's announcement still held, it is asked again later rather than called
/// unsupported. Judged when the command is taken and again when the Actor
/// sends it, since the robot may boot again while the command waits behind a
/// dispatch.
fn counters_refusal(snapshot: &RobotSnapshot, feature: &str) -> Option<CountersReply> {
    use probe_fleet_interface::{AdapterError, CountersAnswer};
    if snapshot.silent || !snapshot.reported {
        return Some(Err(AdapterError::NotConnected(
            "the fleet does not hear the robot".to_owned(),
        )));
    }
    let Some(announce) = current_announce(snapshot) else {
        return Some(Err(AdapterError::NotConnected(
            "the robot has not announced the boot it is on yet".to_owned(),
        )));
    };
    (!announce.carries(feature)).then(|| {
        Ok(CountersAnswer::Unsupported(
            "the robot's software does not carry this command".to_owned(),
        ))
    })
}

/// The robot's announcement of the boot it is on: an earlier boot's, still
/// held while the new one has not announced yet, names nothing of now.
fn current_announce(snapshot: &RobotSnapshot) -> Option<&probe_fleet_interface::RobotAnnounce> {
    let handover = &snapshot.handover;
    handover.announce.as_ref().filter(|announce| {
        handover
            .report
            .boot_id
            .as_deref()
            .is_none_or(|boot| boot == announce.boot_id)
    })
}

/// The settings the fleet hands `robot`, whose latest snapshot is `snapshot`: those
/// `declared` for it, cut to what the boot it announced takes.
///
/// That boot, though a frame may still name the one before: it is the boot a
/// handover goes to. Cut for the older one, the robot would hold too little under a
/// generation no update of the same settings is above.
fn handed_settings(
    declared: &HashMap<Uuid, probe_fleet_interface::RobotSettings>,
    robot: Uuid,
    snapshot: &RobotSnapshot,
) -> probe_fleet_interface::RobotSettings {
    crate::robot_settings::handed_to(declared.get(&robot), snapshot.handover.announce.as_ref())
}

/// The controller a robot is connected with now, as the announcement of the
/// boot it is on names it: what a counters restore is aimed at. See ADR-091.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CountersLink {
    pub robot: Uuid,
    /// The identity of the chain its store keeps; empty from a robot that
    /// does not know identities.
    pub chain_id: String,
    /// Its PC's hardware value; empty when it could not read one.
    pub host_id: String,
    /// It carries restores aimed at a controller.
    pub restore_target: bool,
}

/// Sends a cancel to a robot's Actor, saying so when it did not get there. A
/// robot left on the task keeps reporting it, and the core asks it to stop
/// again from that report.
async fn send_cancel(robot: Uuid, command_tx: &mpsc::Sender<Command>, task: Uuid) {
    if command_tx
        .send_timeout(
            Command::Interrupt(Interrupt::CancelTask { task_id: task }),
            INTERRUPT_SEND_TIMEOUT,
        )
        .await
        .is_err()
    {
        tracing::warn!(%robot, %task, "cancel not delivered: the robot's actor did not take it");
    }
}

/// Runs a port call that may block, handing this worker's other tasks to
/// another thread first on a multi-thread runtime. A port that blocks in place
/// would otherwise hold the worker, and with it the timers and I/O the rest of
/// the fleet waits on; a current-thread runtime cannot hand off, so the call
/// runs as is there.
fn off_worker<R>(call: impl FnOnce() -> R) -> R {
    let multi_thread = tokio::runtime::Handle::try_current()
        .is_ok_and(|h| h.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread);
    if multi_thread {
        tokio::task::block_in_place(call)
    } else {
        call()
    }
}

/// Panicking steps in a row after which an Actor stops. Its robot then reads as
/// silent, so the fleet takes it offline and raises the comms alarm instead of
/// reading a frozen report as the robot's present.
const ACTOR_PANIC_LIMIT: u32 = 3;

/// A dispatch an Actor sent whose answer is still to come, and where the tick
/// waits for it.
struct SentDispatch {
    spec: Box<TaskSpec>,
    receipt: probe_fleet_interface::DispatchReceipt,
    ack: oneshot::Sender<Option<AdapterAck>>,
}

/// How often an Actor looks for the answers to the dispatches it sent, while
/// any is still to come: well inside the tick's wait for them.
const ANSWER_CHECK_EVERY: Duration = Duration::from_millis(5);

/// One robot's Actor: owns the [`RobotSession`] and bridges its synchronous
/// port to the async tick over channels.
struct RobotActor {
    session: RobotSession,
    /// Dispatches sent whose answer is still to come. The Actor goes on polling
    /// and takes a fleet emergency stop while they are on their way
    /// (ADR-015 §11); its other commands wait for the answer.
    sent: Vec<SentDispatch>,
    report_tx: watch::Sender<RobotReport>,
    events_tx: mpsc::Sender<(Uuid, RobotTaskEvent)>,
    /// Interrupts the robot did not take, handed back to the tick.
    undelivered_tx: mpsc::UnboundedSender<(Uuid, Interrupt)>,
    safety_tx: mpsc::Sender<SafetyEvent>,
    counters_tx: mpsc::Sender<probe_fleet_interface::RobotCounters>,
    link_drops_tx: mpsc::Sender<crate::link_drops::LinkDrop>,
    signal_notes_tx: mpsc::Sender<SignalNote>,
    /// Notes for the signal map that found no room, for its keeper to log.
    signal_lost: Arc<AtomicU64>,
    command_rx: mpsc::Receiver<Command>,
    /// The way the robot is let drive.
    way_rx: watch::Receiver<Vec<Stretch>>,
    /// The map the fleet runs on.
    map_rx: watch::Receiver<Option<String>>,
    /// The place to send the robot.
    pose_rx: watch::Receiver<Option<PoseOrder>>,
    /// The request the robot was sent last and what it says to it.
    pose: Option<(Uuid, probe_fleet_interface::PoseReceipt)>,
    /// What robots say to the places sent them, handed to the tick.
    pose_answers_tx: mpsc::UnboundedSender<(Uuid, Uuid, probe_fleet_interface::PoseAnswer)>,
    /// Shared with the handle. See [`TrafficQueued`].
    traffic_queued: TrafficQueued,
    /// A counters command sent to the robot is still waiting for its answer.
    /// The robot is asked one at a time, so the threads waiting on answers
    /// stay at most one per robot however often a command is asked.
    counters_waiting: Arc<std::sync::atomic::AtomicBool>,
    /// Fleet-wide Fast Path interrupts (e.g. emergency stop) — bypasses the tick.
    estop_rx: broadcast::Receiver<Interrupt>,
    poll_dt_ms: u64,
    comms: Arc<CommsConfig>,
    /// Steps that panicked since the last poll that did not.
    panics: u32,
    /// Last observed fault, for rising-edge detection.
    ///
    /// Watches the fault axis, not the mode: an emergency stop is an abnormality
    /// the robot reports as a fault, not an operating mode.
    last_fault: RobotFaultState,
    /// The fleet's emergency stop latch: while it stands, a robot reporting no
    /// emergency stop is sent one again.
    latch: Arc<EstopLatch>,
    /// When the latch last sent this robot a stop.
    latch_sent: Option<Instant>,
    /// The stop it was sent then, by its number.
    latch_stop: u64,
    /// The latch has just sent this robot a stop, so its coming into emergency
    /// stop is the fleet's own stop and not a new one to broadcast.
    latch_stopping: bool,
    /// Ticks once per change of the latch, so a stop does not wait for the poll.
    latch_changed: watch::Receiver<u64>,
    release: estop::Release,
}

impl RobotActor {
    async fn run(mut self) {
        let mut poll = tokio::time::interval(Duration::from_millis(self.poll_dt_ms));
        poll.set_missed_tick_behavior(MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                _ = poll.tick() => {
                    if self.guarded("poll", Self::poll_once).is_some() {
                        self.panics = 0;
                    }
                }
                () = tokio::time::sleep(ANSWER_CHECK_EVERY), if !self.sent.is_empty() => {
                    self.take_answers();
                }
                // Commands keep their order behind a dispatch still to be answered: a
                // pause must not overtake the work it pauses. Only the Fast Path below
                // and the poll go on meanwhile.
                cmd = self.command_rx.recv(), if self.sent.is_empty() => match cmd {
                    // The latch came after the work was queued.
                    Some(Command::Dispatch { ack, .. }) if self.latch.holds_robot(self.session.robot_id()) => {
                        let reason = NOT_SENT_UNDER_STOP.to_owned();
                        let _ = ack.send(Some(AdapterAck::Rejected { reason }));
                    }
                    Some(Command::Dispatch { spec, ack }) => {
                        if let Some(receipt) = self.guarded("dispatch", |actor| off_worker(|| actor.session.send_dispatch(&spec))) {
                            self.sent.push(SentDispatch { spec, receipt, ack });
                        } else {
                            self.doubt_link();
                            let _ = ack.send(None);
                        }
                        self.take_answers();
                    }
                    Some(Command::Interrupt(interrupt)) => self.send_interrupt(interrupt),
                    Some(Command::Counters { command, reply }) => {
                        use std::sync::atomic::Ordering;
                        if let Some(refusal) = counters_refusal(self.session.snapshot(), command.feature()) {
                            let _ = reply.send(refusal);
                        } else if self.counters_waiting.swap(true, Ordering::AcqRel) {
                            let _ = reply.send(Ok(probe_fleet_interface::CountersAnswer::Failed(
                                "the robot is still answering an earlier counters command".to_owned(),
                            )));
                        } else {
                            let receipt = self.session.send_counters(&command);
                            let waiting = Arc::clone(&self.counters_waiting);
                            // Waited for off the actor, which goes on with the
                            // robot's reports and work while the robot answers.
                            tokio::task::spawn_blocking(move || {
                                let answer = receipt.wait();
                                waiting.store(false, Ordering::Release);
                                let _ = reply.send(answer);
                            });
                        }
                    }
                    Some(Command::Traffic(number, interrupt)) => self.send_traffic(number, interrupt),
                    Some(Command::ResetBreaker) => self.session.reset_failures(),
                    Some(Command::ForgiveFailure(task)) => self.session.forgive_failure(task),
                    Some(Command::TrustPlace) => {
                        self.session.trust_place();
                        self.publish_report();
                    }
                    Some(Command::WasOn(known, after)) => self.session.was_on(known, after),
                    Some(Command::ForgetTask(task)) => self.session.forget_task(task),
                    Some(Command::Init(mut init)) => {
                        let robot = self.session.robot_id();
                        self.name_stops_in(&mut init);
                        match self.guarded("init", |actor| off_worker(|| actor.session.init(&init))) {
                            Some(Ok(true)) | None => {}
                            Some(Ok(false)) => tracing::warn!(%robot, "the adapter refused the handover; sent again later"),
                            Some(Err(e)) => tracing::warn!(%robot, error = %e, "handover not delivered; sent again later"),
                        }
                    }
                    Some(Command::Sync(sync)) => {
                        let robot = self.session.robot_id();
                        match self.guarded("sync", |actor| off_worker(|| actor.session.sync(&sync))) {
                            Some(Ok(true)) | None => {}
                            Some(Ok(false)) => tracing::warn!(%robot, "the adapter refused the update; sent again later"),
                            Some(Err(e)) => tracing::warn!(%robot, error = %e, "update not delivered; sent again later"),
                        }
                    }
                    Some(Command::Shutdown) | None => break,
                },
                // Fast Path: a fleet-wide safety interrupt is applied immediately,
                // not waiting for this Actor's poll or the 5 Hz tick.
                estop = self.estop_rx.recv() => match estop {
                    Ok(interrupt) => self.take_broadcast(&interrupt),
                    // Fail-safe: if we lagged past the safety bus, assume the worst and hand
                    // this robot's adapter an emergency stop rather than fail open.
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        self.take_broadcast(&Interrupt::EmergencyStop);
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                },
                Ok(()) = self.latch_changed.changed() => {
                    self.guarded("emergency stop", Self::tend_stop);
                }
            }
            if self.panics >= ACTOR_PANIC_LIMIT {
                tracing::error!(
                    robot = %self.session.robot_id(),
                    "robot actor stopped after {ACTOR_PANIC_LIMIT} panics in a row; the robot reads as offline",
                );
                break;
            }
        }
    }

    /// Hands the tick the answers come in for the dispatches this Actor sent.
    /// A dispatch that went unanswered puts the link in doubt before the tick
    /// hears of it, so the core holds the work until the robot is heard steadily
    /// (see [`RobotSession::doubt_link`]). An acceptance is published before the tick hears
    /// of it too: a tick after that would else read an older report as made since.
    fn take_answers(&mut self) {
        let mut waiting = Vec::new();
        for mut dispatch in std::mem::take(&mut self.sent) {
            let Some(answer) = dispatch.receipt.try_take_at(clock::now()) else {
                waiting.push(dispatch);
                continue;
            };
            let answer = match self.session.take_dispatch_answer(&dispatch.spec, answer) {
                Ok(ack) => {
                    self.publish_report();
                    Some(ack)
                }
                Err(e) => {
                    tracing::warn!(
                        robot = %self.session.robot_id(), task = %dispatch.spec.task_id, error = %e,
                        "dispatch not answered",
                    );
                    self.doubt_link();
                    None
                }
            };
            let _ = dispatch.ack.send(answer);
        }
        self.sent = waiting;
    }

    /// Hands the robot what the core's traffic decided, unless the fleet stopped it after
    /// that was queued, while this Actor waited on an answer. A resume goes back like one the
    /// tick held under the latch. So does a release, which the core sends again once the
    /// stop is over and the robot says it holds less.
    fn send_traffic(&mut self, number: u64, interrupt: Interrupt) {
        traffic_queue(&self.traffic_queued).took(number);
        let robot_id = self.session.robot_id();
        let held = match interrupt {
            Interrupt::Resume => self.latch.holds_robot(robot_id),
            // The stored stops not being read yet keeps nobody from driving on.
            Interrupt::Release { .. } => self.latch.stage_of(robot_id).holds(),
            _ => false,
        };
        if held {
            let _ = self.undelivered_tx.send((robot_id, interrupt));
        } else {
            self.send_interrupt(interrupt);
        }
    }

    /// Hands `interrupt` to the robot; one it did not take goes back to the
    /// tick to be decided again.
    fn send_interrupt(&mut self, interrupt: Interrupt) {
        let taken = self
            .guarded("interrupt", |actor| {
                off_worker(|| actor.interrupt(&interrupt))
            })
            .unwrap_or(false);
        if !taken {
            let robot_id = self.session.robot_id();
            let _ = self.undelivered_tx.send((robot_id, interrupt));
        }
    }

    /// Runs one synchronous step, catching a panic so one fault in a robot's
    /// adapter does not take its Actor down. Returns `None` when it panicked.
    fn guarded<R>(&mut self, step: &str, f: impl FnOnce(&mut Self) -> R) -> Option<R> {
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(self)));
        if outcome.is_err() {
            self.panics += 1;
            tracing::error!(
                robot = %self.session.robot_id(), step, panics = self.panics,
                "robot actor step panicked",
            );
        }
        outcome.ok()
    }

    /// Sends `interrupt` and returns whether the robot took it, logging when it
    /// did not: a refusal or a robot that did not answer means it was not carried
    /// out.
    fn interrupt(&mut self, interrupt: &Interrupt) -> bool {
        let robot = self.session.robot_id();
        match self.session.interrupt(interrupt) {
            Ok(true) => true,
            Ok(false) => {
                tracing::warn!(%robot, ?interrupt, "the robot refused the interrupt");
                false
            }
            Err(e) => {
                tracing::warn!(%robot, ?interrupt, error = %e, "interrupt not delivered");
                false
            }
        }
    }

    /// Sends the robot the place a person gave last, once, and hands on what it says to it.
    fn tend_pose(&mut self) {
        let robot = self.session.robot_id();
        if self.pose_rx.has_changed().unwrap_or(false) {
            let order = self.pose_rx.borrow_and_update().clone();
            self.pose = None;
            if let Some(order) = order.filter(|order| clock::now() < order.until) {
                match off_worker(|| self.session.send_pose(&order.given)) {
                    Ok(receipt) => self.pose = Some((order.request, receipt)),
                    Err(e) => tracing::warn!(%robot, error = %e, "the place was not sent"),
                }
            }
        }
        if let Some((request, receipt)) = &self.pose {
            while let Some(answer) = receipt.try_next() {
                let _ = self.pose_answers_tx.send((robot, *request, answer));
            }
        }
    }

    /// One sub-tick poll: step any in-process sim, drain the sync port channels,
    /// emit safety events on the Fast Path, forward task events, publish report.
    fn poll_once(&mut self) {
        self.session.advance(self.poll_dt_ms);
        if self.way_rx.has_changed().unwrap_or(false) {
            let way = self.way_rx.borrow_and_update().clone();
            self.session.is_let_drive(way);
        }
        if self.map_rx.has_changed().unwrap_or(false) {
            let map = self.map_rx.borrow_and_update().clone();
            self.session.set_map(map);
        }
        self.tend_pose();
        self.session
            .set_new_place_after(self.comms.new_place_wait());
        self.session.set_link_drop_gap(Duration::from_secs(
            self.comms.link_notes().link_drop_gap_secs,
        ));
        let events = self.session.reconcile();
        self.session
            .judge_silence(clock::now(), self.comms.offline_after());
        let robot_id = self.session.robot_id();

        // Fast Path: emit on the rising edge into emergency stop so we don't
        // re-fire every poll while latched.
        let fault = self.session.snapshot().fault;
        if !matches!(self.latch.stage_of(robot_id), Stage::Stopped(_)) {
            self.latch_stopping = false;
        }
        let stopped = matches!(fault, RobotFaultState::EmergencyStop);
        if stopped && !matches!(self.last_fault, RobotFaultState::EmergencyStop) {
            if self.latch_stopping {
                self.latch_stopping = false;
            } else {
                let _ = self.safety_tx.try_send(SafetyEvent {
                    robot_id,
                    kind: SafetyKind::EmergencyStop,
                });
            }
        }
        self.last_fault = fault;

        self.tend_stop();

        for note in self.session.take_signal_notes() {
            self.note_signal(note);
        }

        for drop in self.session.take_link_drops() {
            if let Some(note) = SignalNote::of_drop(&drop) {
                self.note_signal(note);
            }
            // A drop lost here is a gap missing from the dead-spot map, a
            // statistic; a closed channel is a fleet that keeps none.
            if let Err(mpsc::error::TrySendError::Full(drop)) = self.link_drops_tx.try_send(drop) {
                tracing::warn!(
                    robot = %drop.robot_id,
                    "link drop dropped: the ledger's link-drop channel is full",
                );
            }
        }

        for row in self.session.take_counters() {
            // A row dropped here is not lost: the robot keeps its whole chain
            // and the Solution reads what the fleet missed from it (ADR-091).
            // A closed channel is a fleet that keeps no copy.
            if let Err(mpsc::error::TrySendError::Full(row)) = self.counters_tx.try_send(row) {
                tracing::warn!(
                    robot = %robot_id, seq = row.seq,
                    "counter row dropped: the ledger's counter channel is full",
                );
            }
        }

        for event in events {
            // try_send: events are bounded; on overflow the tick is far behind and
            // this event is dropped (the queued older ones are kept).
            if let Err(mpsc::error::TrySendError::Full((_, event))) =
                self.events_tx.try_send((robot_id, event))
            {
                tracing::warn!(
                    robot = %robot_id, ?event,
                    "task event dropped: the tick's event channel is full",
                );
            }
        }

        self.publish_report();
    }

    /// Hands `note` to the keeper of the signal map. One that finds no room is
    /// counted: the map is a statistic, and the robot does not wait for it.
    fn note_signal(&self, note: SignalNote) {
        // A closed channel is a fleet that keeps no map.
        if let Err(mpsc::error::TrySendError::Full(_)) = self.signal_notes_tx.try_send(note) {
            self.signal_lost.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn publish_report(&self) {
        let report = RobotReport {
            snapshot: self.session.snapshot().clone(),
            consecutive_failures: self.session.consecutive_failures(),
            heard_at: self.session.last_heard(),
            link: self.session.link_marks(),
            settings: self.session.settings_report(),
            release: self.release.so_far(),
        };
        let _ = self.report_tx.send(report);
    }

    /// Puts the link in doubt and publishes it before the dispatch's missing
    /// answer goes out: the tick that hears of the missing answer then reads
    /// a doubt at least as late as this one.
    fn doubt_link(&mut self) {
        self.session.doubt_link();
        self.publish_report();
    }
}

/// Why a person's payload settlement on a robot was not carried out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SettlePayloadError {
    /// This fleet holds no robot with that id.
    #[error("no such robot")]
    UnknownRobot,
    /// The robot has work under way or held, whose own evidence says where its
    /// payload is.
    #[error("{0}")]
    Busy(crate::fleet_core::PayloadBusy),
    /// The robot has no such slot, or works by none.
    #[error("the robot has no such payload slot")]
    UnknownSlot,
}

/// A person's payload settlement on a robot as it was carried out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayloadSettled {
    /// Whether the fleet remembers a payload aboard the robot now, in whichever slot.
    pub aboard: bool,
    /// What each slot it was said of holds; none for a robot of one slot.
    pub slots: Vec<crate::fleet_core::SlotMark>,
}

/// Why a person's release of a robot's circuit breaker was not carried out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ReleaseBreakerError {
    /// This fleet holds no robot with that id.
    #[error("no such robot")]
    UnknownRobot,
    /// Nothing a person releases holds the robot: its breaker has not tripped, its place
    /// is not in doubt until a person has seen to it, and it was not stopped for moving
    /// with no order.
    #[error("nothing holds the robot that a person releases")]
    NotTripped,
    /// The robot's session did not take the release: nothing changed.
    #[error("the robot's session did not take the release; nothing changed")]
    NotTaken,
}

/// What a person let go of a robot from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Released {
    /// The failures in a row it had.
    pub failures: u32,
    /// What held it: `breaker`, `place_doubted` and `uncommanded`, one at least.
    pub held_for: Vec<&'static str>,
}

/// Why the place a person gives is not taken up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SendPoseError {
    /// This fleet holds no robot with that id.
    #[error("no such robot")]
    UnknownRobot,
    /// There is no map for the place to be in.
    #[error("the fleet has no layout yet, so there is no map the place would be in")]
    NoLayout,
}

/// A person's act on a held mission, as the runtime carried it out: what it
/// returned, the mission's order and what had held it, which the ledger
/// records beside who acted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldAct<T> {
    /// The act's own answer: the robot carrying on, or where the payload is.
    pub result: T,
    /// The mission's order.
    pub order: Uuid,
    /// What held it.
    pub cause: crate::payload_hold::EndReason,
}

/// What a robot tells of the limits it drives by: what it drives by now, and
/// the ceiling its hardware announced (shown, never limited by; ADR-099).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DriveLimitsRead {
    /// `None` from a robot that does not report them.
    pub reported: Option<probe_fleet_interface::DriveLimitsReport>,
    /// `None` from a robot that did not announce one.
    pub hardware: Option<probe_fleet_interface::AnnouncedLimits>,
}

/// The asynchronous Fleet runtime: a shared [`FleetCore`] plus one
/// `RobotActor` per robot, driven by a 5 Hz tick (ADR-015 §1–§5).
#[allow(
    clippy::struct_excessive_bools,
    reason = "dispatch_held, latch_held, ledger_stalled and closing are independent     facts with different sources (the ledger gate, the emergency stop latch, the     ledger alarm, the shutdown sequence); an enum over them would enumerate their     product"
)]
pub struct FleetRuntime {
    /// On the heap: the runtime is moved into the futures that run and shut it
    /// down, which stay small however much the core holds.
    core: Box<FleetCore>,
    handles: Vec<RobotActorHandle>,
    /// The robots whose actors did not take yet where the fleet knew them to have been.
    known_untold: HashSet<Uuid>,
    /// How many live orders are held before new ones are refused, which the REST
    /// surface writes and every tick applies.
    intake_config: Arc<IntakeConfig>,
    /// How far robots may stand from the route network, which the REST surface
    /// writes and every tick applies.
    network_config: Arc<NetworkConfig>,
    /// How long the order ledger keeps a finished order, which the REST surface
    /// writes and the ledger reads.
    order_retention: Arc<OrderRetentionConfig>,
    events_tx: mpsc::Sender<(Uuid, RobotTaskEvent)>,
    events_rx: mpsc::Receiver<(Uuid, RobotTaskEvent)>,
    undelivered_tx: mpsc::UnboundedSender<(Uuid, Interrupt)>,
    undelivered_rx: mpsc::UnboundedReceiver<(Uuid, Interrupt)>,
    pose_answers_tx: mpsc::UnboundedSender<(Uuid, Uuid, probe_fleet_interface::PoseAnswer)>,
    pose_answers_rx: mpsc::UnboundedReceiver<(Uuid, Uuid, probe_fleet_interface::PoseAnswer)>,
    safety_tx: mpsc::Sender<SafetyEvent>,
    safety_log: Arc<Mutex<Vec<SafetyEvent>>>,
    counters_tx: mpsc::Sender<probe_fleet_interface::RobotCounters>,
    /// Taken once by whoever keeps the fleet's copy of the counters.
    counters_rx: Option<mpsc::Receiver<probe_fleet_interface::RobotCounters>>,
    /// Written by whoever keeps the counters, read by the tick for the alarm.
    counters_backlog_tx: Option<watch::Sender<crate::fleet_core::CountersBacklog>>,
    counters_backlog_rx: watch::Receiver<crate::fleet_core::CountersBacklog>,
    /// The map the fleet runs on, for the robots' Actors and the signal map.
    map_tx: watch::Sender<Option<String>>,
    link_drops_tx: mpsc::Sender<crate::link_drops::LinkDrop>,
    /// Taken once by whoever keeps the link drops for the dead-spot map.
    link_drops_rx: Option<mpsc::Receiver<crate::link_drops::LinkDrop>>,
    signal_notes_tx: mpsc::Sender<SignalNote>,
    /// Taken once by whoever keeps the signal map.
    signal_notes_rx: Option<mpsc::Receiver<SignalNote>>,
    signal_lost: Arc<AtomicU64>,
    /// Fleet-wide Fast Path interrupt bus — Actors subscribe, the Fast Path
    /// broadcasts an emergency stop on it.
    estop_tx: broadcast::Sender<Interrupt>,
    /// Holds the fleet's emergency stop until a person releases it.
    estop_latch: Arc<EstopLatch>,
    /// Who still stands of the stops.
    standing: Box<estop::Standing>,
    /// This fleet run: new on every start, so a robot handed over again after a
    /// restart or a takeover knows it. See ADR-088.
    fleet_epoch: String,
    /// Whether the last tick held its dispatches back for the latch, so the
    /// change is logged once rather than every tick.
    latch_held: bool,
    /// How long the stored latch may stay unread before its alarm stands.
    latch_unread_grace: Duration,
    /// Session cleanups (robot, task) a robot's actor did not take: sent again
    /// each tick until it does, since the core hands each out once and a lost
    /// one would leave the session holding a task the fleet ended.
    unforgotten: Vec<(Uuid, Uuid)>,
    /// Dispatches sent whose answer is still to come, by task. None of them is
    /// sent again while awaited, to its robot or another: an acceptance that
    /// comes late would otherwise leave two robots on one task.
    awaited: HashMap<Uuid, AwaitedAnswer>,
    /// Reports held for an awaited answer, handed to the core on the tick after
    /// it came, ahead of that tick's own.
    answered_reports: Vec<(Uuid, RobotTaskEvent)>,
    threshold: u32,
    poll_dt_ms: u64,
    ack_timeout_ms: u64,
    /// How long a robot may stay silent before it reads as offline, shared with
    /// every Actor so a change applies on their next poll.
    comms: Arc<CommsConfig>,
    /// How long a held software update may wait for an outcome, which the REST
    /// surface writes and every tick applies.
    sw_update: Arc<crate::sw_update_config::SwUpdateConfig>,
    /// How long a robot holding a move may make no progress, which the REST
    /// surface writes and every tick applies.
    drive_stall: Arc<crate::drive_stall_config::DriveStallConfig>,
    /// How many robots fetch a reserved layout at once and how long the swap
    /// waits for them, which the REST surface writes and every tick applies.
    layout_rollout_config: Arc<LayoutRolloutConfig>,
    /// How far a robot's clock may stand from the fleet's, which the REST
    /// surface writes and every tick applies.
    clock_tolerance: Arc<crate::clock_tolerance_config::ClockToleranceConfig>,
    /// The bundles robots fetch, which every tick keeps and the bundle listener
    /// serves.
    bundles: Arc<BundleShelf>,
    /// Whether the last gated tick held its robot commands back, so the change
    /// is logged once rather than every tick.
    dispatch_held: bool,
    /// Since when robot commands have been held back for the ledger without a
    /// break, or `None` while they flow.
    dispatch_held_since: Option<Instant>,
    /// How long they may stay held before the stalled alarm stands, and one move of the
    /// fleet's own before it goes out all the same.
    dispatch_hold_grace: Duration,
    /// The robots whose move of the fleet's own the last gated tick held back for the
    /// ledger, each with since when it is held without a break.
    own_moves_held: HashMap<Uuid, Instant>,
    /// Whether a tick may still wait on the ledger. Spent once a wait ended with
    /// rows unwritten; open again only once the ledger has caught up, not by a tick
    /// with nothing to send.
    commit_wait: CommitWait,
    /// The ledger is not taking writes, or robot commands have waited on it
    /// past [`DISPATCH_HOLD_GRACE`]: the `fleet_ledger_stalled` alarm and
    /// `/status` read this.
    ledger_stalled: bool,
    /// Capabilities master data declared, by robot id (ADR-038).
    ///
    /// Overrides what the adapter reports: the operator's declaration is the
    /// commissioned truth, and a vehicle that under-reports its factsheet must
    /// not silently narrow what the fleet will give it. Empty until `InitFleet`
    /// delivers one, so a runner without Solution keeps its own registration.
    ///
    /// Derived — the union of [`rosters`](Self::rosters), rebuilt on every
    /// apply. Kept flat because registration looks a robot up by id and does
    /// not care who declared it.
    declared_capabilities: HashMap<Uuid, Capabilities>,
    /// Robot id → the serial the latest roster to name it gave. Not rebuilt
    /// from [`rosters`](Self::rosters): a robot that leaves every roster keeps
    /// its last name until a roster gives it to another, and of two owners
    /// naming one robot the later word is the current one.
    declared_names: HashMap<Uuid, String>,
    /// Robot id → the model's longer footprint side (m), for the robots whose
    /// model has a size. Derived from [`rosters`](Self::rosters) like the
    /// capabilities.
    declared_sizes: HashMap<Uuid, f64>,
    /// Robot id → the robot's model id, which says where it may wait. Derived
    /// from [`rosters`](Self::rosters) like the capabilities.
    declared_models: HashMap<Uuid, String>,
    /// Robot id → the model's body and field margin, for the robots whose model
    /// has both sides. Derived from [`rosters`](Self::rosters) like the
    /// capabilities.
    declared_footprints: HashMap<Uuid, crate::node_pairs::Footprint>,
    /// Robot id → the settings the fleet sets on the robot from its model, for
    /// every robot a roster declares. Derived from [`rosters`](Self::rosters)
    /// like the capabilities. A robot no roster declares is handed no settings.
    declared_settings: HashMap<Uuid, probe_fleet_interface::RobotSettings>,
    /// How long a block stays a warning, as [`Self::declared_settings`] has it, ms;
    /// `None` where the robots go by their own.
    declared_blocked_danger_ms: Option<u32>,
    /// The generation of the robot settings scope: raised whenever a roster
    /// changes any robot's settings, so a robot takes an update above the
    /// handover it holds and leaves a late one. See ADR-088.
    settings_generation: u64,
    /// Whether any solution's roster has come in since this fleet booted. Until
    /// one has, the fleet knows nothing of what a robot is declared.
    roster_heard: bool,
    /// Which robots were sent settings they have not reported back yet.
    settings_syncs: SettingsTracker,
    /// Which robots fetch the reserved layout, and whether the swap waits on
    /// them. See ADR-087 D4.
    layout_rollout: LayoutRollout,
    /// The rollout's decision this tick.
    layout_plan: RolloutPlan,
    /// Which robots were told layouts they do not report holding yet.
    layout_syncs: SettingsTracker,
    /// One roster per owner. A site is divided among solutions (ADR-039), so
    /// a fleet can hold several, and a whole-snapshot replacement must replace
    /// **its own** — otherwise one solution's empty roster recalls another's
    /// robots, which is precisely what the recall must not do.
    rosters: BTreeMap<String, OwnedRoster>,
    /// The payload types each owner declares, beside its roster. An owner whose
    /// Solution sends none has no entry, and its robots are handed no payloads.
    catalogs: BTreeMap<String, crate::drive_settings::Catalog>,
    /// Where update-ready signals go on their way to Solution.
    /// Fire-and-forget and optional: a fleet with no Solution wired simply drops
    /// them, and a send never blocks the tick (the direction is a report, not a
    /// gate). The concrete gRPC sender lives in `serve`; the runtime only knows
    /// this channel, so the core and runtime stay free of tonic.
    signal_tx: Option<mpsc::UnboundedSender<FleetSignal>>,
    /// Where the fleet stands with the solution it serves.
    stop: Option<ServiceStop>,
    /// The solution whose `InitFleet` the fleet serves: the last one to start,
    /// since the world and job templates are one per fleet. `None` until a
    /// solution starts after boot.
    serving: Option<String>,
    /// The policy the last hand-over brought, every key filled in. `None`
    /// until a solution starts after boot.
    applied_policy: Option<crate::site_policy::AppliedPolicy>,
    /// When [`applied_policy`](Self::applied_policy) was applied, Unix ms (UTC).
    policy_applied_at_ms: Option<u64>,
    /// This boot's crash-loop quarantine decision; `None` until a ledger
    /// answered.
    boot_quarantine: Option<crate::wire::BootQuarantineBody>,
    /// Set while the boot waits for its solution's handover.
    handover: Option<HandoverWait>,
    /// The service session Solution works in (ADR-084). In memory only: a
    /// restart ends it.
    sessions: crate::service_session::Sessions,
    /// A failover to raise once the robots' reclaim is over.
    #[cfg(feature = "serve")]
    failover: Option<crate::ledger::Failover>,
    /// The beat the fleet loop keeps for the lease holder, in a redundant pair.
    #[cfg(feature = "serve")]
    loop_beat: Option<crate::lease::LoopBeat>,
    /// Set once the shutdown sequence has begun.
    closing: bool,
    /// Content hash of the world this fleet runs on (ADR-039 Amendment 4). `None`
    /// for no world, or a boot world read from a file that carries no hash.
    world_hash: Option<String>,
    /// Content hash of the world reserved to replace it, while one is.
    reserved_hash: Option<String>,
    /// Where the tick's phases are timed, when someone measures the fleet.
    tick_times: Option<Arc<TickTimes>>,
    _fast_path: JoinHandle<()>,
}

/// A world on its way in, built before it reaches the tick.
pub struct WorldInstall {
    /// The world pack's content hash; `None` for a boot world read from a file.
    pub hash: Option<String>,
    /// What the world brings.
    pub parts: crate::fleet_core::WorldParts,
}

/// What [`FleetRuntime::install_world`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldOutcome {
    /// The fleet already runs on this world (any reservation is withdrawn: the
    /// latest word wins).
    Unchanged,
    /// The world is in place.
    Installed,
    /// Work runs on the current world, so the swap is reserved until it ends
    /// (ADR-039 Amendment 4).
    Reserved {
        /// Missions under way.
        missions: usize,
        /// Robots in a fleet-managed charge cycle.
        charging: usize,
    },
}

/// The world the fleet runs on and the one reserved to replace it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorldStatus {
    /// Hash of the current world, when it came with one.
    pub current: Option<String>,
    /// Whether a swap is reserved.
    pub reserved: bool,
    /// Hash of the reserved world, when it came with one.
    pub reserved_hash: Option<String>,
    /// The layout bundle robots must have switched on for the current world.
    pub layout: Option<probe_world::BundleRef>,
    /// The layout bundle of the reserved world.
    pub reserved_layout: Option<probe_world::BundleRef>,
    /// What holds the swap back.
    pub blockers: crate::fleet_core::SwapBlockers,
}

/// A report the fleet hands to Solution. Fire-and-forget: the direction is a
/// report, not a gate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FleetSignal {
    /// A robot is parked and held for a software update.
    UpdateReady(UpdateReadySignal),
    /// The fleet has let a stopping solution go.
    Released {
        /// The solution that stopped.
        solution_id: String,
    },
}

impl FleetSignal {
    /// The signals waiting to be sent, with each hold (and each stopped
    /// solution) said once: a repeat says nothing the one it repeats did not,
    /// so only the last of them is kept, where it stood.
    #[must_use]
    pub fn coalesce(waiting: Vec<Self>) -> Vec<Self> {
        let mut said = HashSet::new();
        let mut kept: Vec<Self> = waiting
            .into_iter()
            .rev()
            .filter(|signal| said.insert(signal.subject()))
            .collect();
        kept.reverse();
        kept
    }

    /// What the signal is about: the hold, or the solution.
    fn subject(&self) -> (bool, String) {
        match self {
            Self::UpdateReady(signal) => (true, signal.hold_ticket.to_string()),
            Self::Released { solution_id } => (false, solution_id.clone()),
        }
    }
}

/// Where a fleet run stands, as `GET /status`, the order intake and the run
/// record read it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each flag is a condition of its own that can stand with any other: \
              a late handover, a stalled ledger, an engaged latch and an unread one \
              are not states of one machine"
)]
pub struct RunState {
    /// Boot phase.
    pub phase: crate::wire::BootPhase,
    /// The solution served, once one has handed over.
    pub serving_solution: Option<String>,
    /// The handover is past its deadline and still awaited.
    pub handover_overdue: bool,
    /// `draining` or `released` while a stop stands.
    pub stop_state: Option<&'static str>,
    /// The world pack it runs on, when it came with a hash.
    pub world_hash: Option<String>,
    /// Missions under way and robots being moved onto a new route network.
    pub under_way: usize,
    /// Robots in a fleet-managed charge cycle.
    pub charging: usize,
    /// Standing alarms active now — the set the console's bell counts.
    pub active_alarms: usize,
    /// The same alarms counted by grade (see [`crate::wire::alarms_by_grade`]).
    pub active_alarms_by_grade: std::collections::BTreeMap<String, usize>,
    /// The order ledger is not taking writes, or robot commands wait on it.
    pub ledger_stalled: bool,
    /// A stop of the whole fleet is in force until a person releases it.
    pub estop_latched: bool,
    /// The stored latch is not read yet, so dispatch and resume wait as if a
    /// stop stood.
    pub estop_latch_unread: bool,
    /// The policy text the last hand-over brought, as it came: the run record
    /// keeps it for the next boot, which decides before any hand-over whether
    /// to quarantine.
    pub applied_policy: Option<String>,
}

/// Alarm code of a fleet still waiting for its handover past the deadline, for
/// no reason Solution gave.
pub const HANDOVER_OVERDUE_CODE: &str = "fleet_handover_overdue";

/// Alarm code of a fleet past its handover deadline whose install id Solution
/// does not have.
pub const HANDOVER_UNKNOWN_INSTALL_CODE: &str = "fleet_handover_unknown_install";

/// Alarm code of a fleet past its handover deadline that gave no install id, on
/// a host where several fleet installs are in use.
pub const HANDOVER_AMBIGUOUS_CODE: &str = "fleet_handover_ambiguous";

/// Alarm code of a fleet past its handover deadline that Solution has not
/// answered.
pub const HANDOVER_UNREACHABLE_CODE: &str = "fleet_handover_unreachable";

/// Alarm code of a fleet past its handover deadline whose Solution answered
/// and chose its solution, but failed to hand it over: the way from Solution
/// to the fleet is what to check, not the fleet's way to Solution.
pub const HANDOVER_FAILED_CODE: &str = "fleet_handover_failed";

/// Why a fleet still waits for its handover, as Solution's last answer to its
/// request tells. Past the deadline the alarm names it in place of
/// [`HANDOVER_OVERDUE_CODE`]: each asks a person for a different fix, and none
/// clears by itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HandoverWaitReason {
    /// Solution has no install with the id the fleet gave.
    UnknownInstall(Uuid),
    /// The fleet gave no install id, and several fleet installs are in use on
    /// its host.
    Ambiguous {
        /// The fleet's host.
        host: String,
    },
    /// Solution did not answer.
    Unreachable,
    /// Solution answered and chose the solution, and its handover to this
    /// fleet failed.
    HandoverFailed {
        /// What Solution said of the failure.
        detail: String,
    },
}

/// The code of the alarm a fleet past its handover deadline stands for `reason`.
fn waiting_alarm_code(reason: Option<&HandoverWaitReason>) -> &'static str {
    match reason {
        Some(HandoverWaitReason::UnknownInstall(_)) => HANDOVER_UNKNOWN_INSTALL_CODE,
        Some(HandoverWaitReason::Ambiguous { .. }) => HANDOVER_AMBIGUOUS_CODE,
        Some(HandoverWaitReason::Unreachable) => HANDOVER_UNREACHABLE_CODE,
        Some(HandoverWaitReason::HandoverFailed { .. }) => HANDOVER_FAILED_CODE,
        None => HANDOVER_OVERDUE_CODE,
    }
}

/// The alarm a fleet that has waited past its `secs` deadline stands for
/// `reason`: its code, message and parameters.
fn waiting_alarm(
    reason: Option<&HandoverWaitReason>,
    secs: u64,
) -> (
    &'static str,
    String,
    std::collections::BTreeMap<String, String>,
) {
    const HELD: &str = "no orders are taken and no work is assigned until then";
    let (message, params) = match reason {
        Some(HandoverWaitReason::UnknownInstall(install)) => (
            format!(
                "The install id {install} the fleet gave is not on the Solution server: no solution handed over within {secs} s — {HELD}"
            ),
            crate::fleet_core::alarm_params([("install", install.to_string())]),
        ),
        Some(HandoverWaitReason::Ambiguous { host }) => (
            format!(
                "Host {host} has several fleet installs in use and the Solution server cannot tell which one this is: no solution handed over within {secs} s — {HELD}"
            ),
            crate::fleet_core::alarm_params([("host", host.clone())]),
        ),
        Some(HandoverWaitReason::Unreachable) => (
            format!(
                "The Solution server has not answered for over {secs} s and the fleet keeps asking — {HELD}"
            ),
            crate::fleet_core::alarm_params([("after_s", secs.to_string())]),
        ),
        Some(HandoverWaitReason::HandoverFailed { detail }) => (
            format!(
                "The Solution server chose this fleet's solution but could not hand it over ({detail}) — check that the Solution server reaches this fleet; {HELD}"
            ),
            crate::fleet_core::alarm_params([("detail", detail.clone())]),
        ),
        None => (
            format!("The fleet has waited over {secs} s for the solution handover — {HELD}"),
            crate::fleet_core::alarm_params([("secs", secs.to_string())]),
        ),
    };
    (waiting_alarm_code(reason), message, params)
}

/// Alarm code of a hand-over whose policy holds keys the fleet does not know, or
/// a payload type whose `on_cancel` or `on_mismatch` is a word it does not. A `Warning` that
/// stands until neither is there: the site may believe it set an option the
/// fleet is not acting on, as a mistyped or retired key leaves the option at its
/// default, and such a word the payload type to the policy.
pub const POLICY_KEYS_IGNORED_CODE: &str = "fleet_policy_keys_ignored";

/// The options of a payload type that say a word the fleet does not know, each with that word.
fn unknown_words(
    payload: &crate::drive_settings::CatalogPayload,
) -> impl Iterator<Item = (&'static str, &str)> {
    let on_cancel = payload.on_cancel.as_deref();
    let on_cancel = on_cancel.filter(|word| LadenCancel::from_word(word).is_none());
    let on_mismatch = payload.on_mismatch.as_deref();
    let on_mismatch = on_mismatch.filter(|word| OnMismatch::from_word(word).is_none());
    let options = [("on_cancel", on_cancel), ("on_mismatch", on_mismatch)];
    options
        .into_iter()
        .filter_map(|(option, word)| Some((option, word?)))
}

/// Alarm code of a robot that has gone on reporting other settings than the
/// fleet's past [`SETTINGS_UNDELIVERED_AFTER`](crate::robot_handover::SETTINGS_UNDELIVERED_AFTER).
/// A `Caution`: the robot keeps its work and runs on the values it holds.
pub const SETTINGS_UNDELIVERED_CODE: &str = "robot_settings_undelivered";

/// Alarm code of a robot that does not run by some of the settings its model sets:
/// it refused them, or the fleet left them out of what it hands over. A `Caution`:
/// the robot keeps its work and runs by its own file's values for them.
pub const SETTINGS_REFUSED_CODE: &str = "robot_settings_refused";

/// Alarm code of a robot whose software takes none of the settings its model sets
/// beside the deviation limits and the drive, so they are not sent to it. A
/// `Caution`, for the same reason.
pub const SETTINGS_UNSUPPORTED_CODE: &str = "robot_settings_unsupported";

/// Alarm code of a robot that has not held the layout the fleet tells it for
/// the rollout's wait ([`LayoutRolloutConfig::take_limit`]): the reserved one
/// it was told to fetch, or the current
/// one switched on. A `Warning`: until it matches, it gets no new work.
pub const LAYOUT_NOT_TAKEN_CODE: &str = "robot_layout_not_taken";

/// Alarm code of a robot whose forward fields, as it reports their reach while
/// it slows to stand, reach past the front margin the fleet's interference
/// table reads it by: a robot let stand next to it may be inside them. A
/// `Caution`: the robot keeps its work. See ADR-105.
pub const FIELD_REACH_BEYOND_MARGIN_CODE: &str = "robot_field_reach_beyond_margin";

/// Alarm code of a robot that is heard and does not say that it stopped for the fleet's
/// emergency stop: it may be driving. A `Danger`, and it stands until the robot says it
/// stopped or the stop is released, also while the robot is not heard.
pub const ESTOP_NOT_TAKEN_CODE: &str = "robot_estop_not_taken";

/// A boot waiting for its solution's handover, timed on the monotonic clock.
struct HandoverWait {
    since: std::time::Instant,
    deadline: Duration,
    /// The boot world to go on with once the deadline passes. It stays out of
    /// the fleet until then: work restored from the last run was routed on the
    /// world the handover brings, and robots would be handed this one's layout.
    boot_world: Option<WorldInstall>,
    overdue: bool,
    /// Why Solution's last answer left the fleet waiting, if it said.
    reason: Option<HandoverWaitReason>,
}

/// Where the fleet stands with the solution it serves after `ShutdownFleet`.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ServiceStop {
    /// Taking nothing new; the work it started is ending.
    Draining { owner: String },
    /// Let go; waiting for the next solution's `InitFleet`.
    Released,
}

impl ServiceStop {
    fn name(&self) -> &'static str {
        match self {
            Self::Draining { .. } => "draining",
            Self::Released => "released",
        }
    }
}

/// Where a stop stands, as `ShutdownFleet` answers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StopOutcome {
    /// Whether the fleet has let the solution go.
    pub released: bool,
    /// Missions under way that the stop waits for.
    pub blocking_missions: Vec<Uuid>,
}

/// One owner's declared roster and the hash it arrived under.
#[derive(Debug, Default)]
struct OwnedRoster {
    /// Content hash of `declarations`, so re-sending an unchanged roster costs
    /// nothing (ADR-039). Forgotten on restart, which is exactly right — the
    /// next sync then carries everything.
    hash: Option<String>,
    /// Robot id → what the operator declared it can do.
    declarations: HashMap<Uuid, Capabilities>,
    /// Robot id → the serial the roster calls it by.
    names: HashMap<Uuid, String>,
    /// Robot id → longer footprint side (m), for the robots whose model has a
    /// size.
    sizes: HashMap<Uuid, f64>,
    /// Robot id → the model's path deviation limits, for the robots whose model
    /// has them.
    deviations: HashMap<Uuid, probe_fleet_interface::DeviationLimits>,
    /// Robot id → the model's drive facts, for every robot declared.
    drives: HashMap<Uuid, crate::drive_settings::ModelDrive>,
    /// Robot id → the rest of what the model sets, for every robot declared.
    settings: HashMap<Uuid, crate::robot_settings::DeclaredSettings>,
    /// Robot id → the slots of the model's payload deck, for the robots whose model has any.
    slots: HashMap<Uuid, Vec<crate::deck::DeclaredSlot>>,
    /// Robot id → the robot's model id, for the robots the roster names one for.
    models: HashMap<Uuid, String>,
    /// Robot id → the model's body and field margin, for the robots whose model
    /// has both sides entered.
    footprints: HashMap<Uuid, crate::node_pairs::Footprint>,
}

/// One robot's commissioned identity, as `InitFleet` delivers it (ADR-038).
#[derive(Debug, Clone)]
pub struct RobotDeclaration {
    /// Master-data serial: what people and upstream orders call the robot.
    pub serial_number: String,
    /// Master-data id of the robot instance: every declared fact is kept under
    /// it, and a channel the fleet connects addresses the robot by it (the
    /// conduit topic key).
    pub robot_id: Uuid,
    /// What the operator declared this robot can do.
    pub capabilities: Capabilities,
    /// The model's longer footprint side (m); `None` when not entered.
    pub longer_side_m: Option<f64>,
    /// The model's path deviation limits, handed to the robot as its settings;
    /// `None` when not entered.
    pub deviation: Option<probe_fleet_interface::DeviationLimits>,
    /// The model's drive facts. Joined with the payloads the owner declares,
    /// they are the robot's drive settings. See ADR-099.
    pub drive: crate::drive_settings::ModelDrive,
    /// The rest of what the model sets, handed to the robot in its settings.
    pub settings: crate::robot_settings::DeclaredSettings,
    /// The slots of the model's payload deck; none for a model that names no slots.
    pub slots: Vec<crate::deck::DeclaredSlot>,
    /// The robot's model (Solution `robot_models.id`), which says where it may
    /// wait. `None` from a Solution that does not send it. See ADR-104.
    pub model_id: Option<String>,
    /// The model's body and field margin, which say which nodes traffic holds
    /// together; `None` when a side is not entered. See ADR-105.
    pub footprint: Option<crate::node_pairs::Footprint>,
}

/// A declared channel with no registered robot behind it yet. The
/// serve layer connects it and registers the session; the runtime never blocks
/// on a connect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelRequest {
    /// The serial the session registers under.
    pub serial_number: String,
    /// The robot's master-data id.
    pub robot_id: Uuid,
    /// The richest channel the robot declares.
    pub channel: Channel,
}

/// What a roster snapshot did to the fleet's commissioned truth (ADR-039).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RosterOutcome {
    /// `false` = the hash matched and nothing was touched.
    pub applied: bool,
    /// Robots the owner's roster did not name before.
    pub added: usize,
    /// Robots whose declared capabilities or serial changed.
    pub updated: usize,
    /// Robots that left the roster — their declaration was withdrawn.
    pub removed: usize,
    /// Registered robots the roster reached (the rest are declared but not
    /// yet connected).
    pub reached: usize,
    /// Missions still running under the roster this one replaced.
    pub deferred: usize,
}

impl std::fmt::Debug for FleetRuntime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FleetRuntime")
            .field("robots", &self.handles.len())
            .field("missions", &self.core.missions().len())
            .finish_non_exhaustive()
    }
}

impl FleetRuntime {
    /// Build a runtime from its three orchestration plugins.
    ///
    /// Spawns the Fast Path task, so this must be called from within a tokio
    /// runtime (e.g. under `#[tokio::main]` / `#[tokio::test]`).
    #[must_use]
    pub fn new(
        scheduler: Box<dyn SchedulerPort>,
        planner: Box<dyn PlannerPort>,
        traffic: Box<dyn TrafficPort>,
    ) -> Self {
        let (events_tx, events_rx) = mpsc::channel(EVENTS_BUFFER);
        // Unbounded: a failure dropped here would be lost for good, since the core has
        // already moved the robot's traffic edge. It holds no more than the interrupts
        // that failed since the tick last drained it.
        let (undelivered_tx, undelivered_rx) = mpsc::unbounded_channel();
        // Unbounded as well: a robot says two things at most to a place sent it.
        let (pose_answers_tx, pose_answers_rx) = mpsc::unbounded_channel();
        let (safety_tx, safety_rx) = mpsc::channel(SAFETY_BUFFER);
        let safety_log = Arc::new(Mutex::new(Vec::new()));
        let (estop_tx, _) = broadcast::channel(SAFETY_BUFFER);
        let (counters_tx, counters_rx) = mpsc::channel(COUNTERS_BUFFER);
        let (counters_backlog_tx, counters_backlog_rx) =
            watch::channel(crate::fleet_core::CountersBacklog::default());
        let (link_drops_tx, link_drops_rx) = mpsc::channel(LINK_DROPS_BUFFER);
        let (signal_notes_tx, signal_notes_rx) = mpsc::channel(SIGNAL_BUFFER);
        let estop_latch = Arc::new(EstopLatch::default());
        let fast_path = tokio::spawn(fast_path_loop(safety_rx, Arc::clone(&safety_log)));

        Self {
            core: Box::new(FleetCore::new(scheduler, planner, traffic)),
            handles: Vec::new(),
            intake_config: Arc::default(),
            network_config: Arc::default(),
            order_retention: Arc::default(),
            events_tx,
            events_rx,
            undelivered_tx,
            undelivered_rx,
            pose_answers_tx,
            pose_answers_rx,
            safety_tx,
            safety_log,
            counters_tx,
            counters_rx: Some(counters_rx),
            counters_backlog_tx: Some(counters_backlog_tx),
            counters_backlog_rx,
            map_tx: watch::channel(None).0,
            link_drops_tx,
            link_drops_rx: Some(link_drops_rx),
            signal_notes_tx,
            signal_notes_rx: Some(signal_notes_rx),
            signal_lost: Arc::default(),
            estop_tx,
            estop_latch,
            standing: Box::default(),
            fleet_epoch: Uuid::new_v4().to_string(),
            latch_held: false,
            latch_unread_grace: LATCH_UNREAD_GRACE,
            unforgotten: Vec::new(),
            awaited: HashMap::new(),
            answered_reports: Vec::new(),
            threshold: DEFAULT_CIRCUIT_BREAKER_THRESHOLD,
            poll_dt_ms: DEFAULT_POLL_DT_MS,
            ack_timeout_ms: DEFAULT_ACK_TIMEOUT_MS,
            comms: Arc::new(CommsConfig::default()),
            sw_update: Arc::default(),
            drive_stall: Arc::default(),
            layout_rollout_config: Arc::default(),
            clock_tolerance: Arc::default(),
            bundles: Arc::default(),
            dispatch_held: false,
            dispatch_held_since: None,
            dispatch_hold_grace: DISPATCH_HOLD_GRACE,
            own_moves_held: HashMap::new(),
            commit_wait: CommitWait::Open,
            ledger_stalled: false,
            declared_capabilities: HashMap::new(),
            declared_names: HashMap::new(),
            declared_sizes: HashMap::new(),
            declared_models: HashMap::new(),
            declared_footprints: HashMap::new(),
            declared_settings: HashMap::new(),
            declared_blocked_danger_ms: None,
            settings_generation: 1,
            roster_heard: false,
            settings_syncs: SettingsTracker::default(),
            layout_rollout: LayoutRollout::default(),
            layout_plan: RolloutPlan::default(),
            layout_syncs: SettingsTracker::shown_after(LayoutRolloutConfig::default().take_limit()),
            rosters: BTreeMap::new(),
            catalogs: BTreeMap::new(),
            signal_tx: None,
            stop: None,
            serving: None,
            applied_policy: None,
            policy_applied_at_ms: None,
            boot_quarantine: None,
            handover: None,
            sessions: crate::service_session::Sessions::default(),
            #[cfg(feature = "serve")]
            failover: None,
            #[cfg(feature = "serve")]
            loop_beat: None,
            closing: false,
            world_hash: None,
            reserved_hash: None,
            known_untold: HashSet::new(),
            tick_times: None,
            _fast_path: fast_path,
        }
    }

    /// Content hash of the world this fleet runs on, when it came with one.
    #[must_use]
    pub fn world_hash(&self) -> Option<&str> {
        self.world_hash.as_deref()
    }

    /// The layout bundle robots must have switched on to drive the current
    /// world. See ADR-087.
    #[must_use]
    pub fn layout(&self) -> Option<&probe_world::BundleRef> {
        self.core.layout()
    }

    /// The layout bundle of the world reserved to replace the current one.
    #[must_use]
    pub fn reserved_layout(&self) -> Option<&probe_world::BundleRef> {
        self.core.reserved_layout()
    }

    /// The layout bundle with this hash, current or reserved, made again from
    /// its world.
    #[must_use]
    pub fn layout_bundle(&self, hash: &str) -> Option<probe_world::LayoutBundle> {
        self.core.layout_bundle(hash)
    }

    /// Put `world` in place of the current one (ADR-039 Amendment 4): at once
    /// when nothing runs, otherwise reserved until the work under way ends. A
    /// mission routed on the old graph, or a robot docked at an old charger,
    /// would be left pointing at places the new world may not have.
    pub fn install_world(&mut self, world: WorldInstall) -> WorldOutcome {
        if world.hash.is_some() && world.hash == self.world_hash {
            if self.core.withdraw_world() {
                self.reserved_hash = None;
            }
            return WorldOutcome::Unchanged;
        }
        if !(world.hash.is_some() && world.hash == self.reserved_hash && self.core.world_reserved())
        {
            self.core.reserve_world(world.parts);
            self.reserved_hash = world.hash;
        }
        self.hold_swap_for_layouts();
        let inputs = self.robot_states();
        if self.core.try_swap_world(&inputs) {
            self.world_hash = self.reserved_hash.take();
            self.tell_where_known();
            return WorldOutcome::Installed;
        }
        let blockers = self.core.swap_blockers();
        WorldOutcome::Reserved {
            missions: blockers.missions.len(),
            charging: blockers.charging.len(),
        }
    }

    /// Tells each robot's Actor and the signal map the map the fleet runs on,
    /// where that changed.
    fn tell_map(&self) {
        let map = self.core.layout().map(|layout| layout.map.clone());
        self.map_tx.send_if_modified(|told| {
            let changed = *told != map;
            *told = map;
            changed
        });
    }

    /// The map the fleet runs on, now and as it changes.
    #[must_use]
    pub fn map_told(&self) -> watch::Receiver<Option<String>> {
        self.map_tx.subscribe()
    }

    /// Drop a reserved swap and keep the current world. Returns the hash that was
    /// reserved, when there was a reservation.
    pub fn withdraw_world(&mut self) -> Option<Option<String>> {
        self.core
            .withdraw_world()
            .then(|| self.reserved_hash.take())
    }

    /// The world the fleet runs on and the one reserved to replace it.
    #[must_use]
    pub fn world_status(&self) -> WorldStatus {
        WorldStatus {
            current: self.world_hash.clone(),
            reserved: self.core.world_reserved(),
            reserved_hash: self.reserved_hash.clone(),
            layout: self.core.layout().cloned(),
            reserved_layout: self.core.reserved_layout().cloned(),
            blockers: self.core.swap_blockers(),
        }
    }

    /// The tick swaps a reserved world in once nothing runs; carry its hash over, and tell the
    /// robots' actors of it as with one that goes in at once.
    fn settle_world_swap(&mut self) {
        if self.reserved_hash.is_some() && !self.core.world_reserved() {
            self.world_hash = self.reserved_hash.take();
            tracing::info!(world = ?self.world_hash, "reserved world swapped in");
            self.tell_where_known();
        }
    }

    /// Route update-ready signals to `tx`. The serve layer owns the other end: a
    /// task that drains it and calls Solution's `FleetSignalService`. Without this,
    /// signals are dropped — a runner with no Solution neither knows nor needs the
    /// address.
    #[must_use]
    pub fn with_signal_sink(mut self, tx: mpsc::UnboundedSender<FleetSignal>) -> Self {
        self.signal_tx = Some(tx);
        self
    }

    /// Take one owner's robot roster — the whole set that solution owns, not a
    /// delta (ADR-038 for what a declaration means, ADR-039 for when it
    /// arrives).
    ///
    /// Applies to robots already registered and is remembered for those
    /// registered later — commissioning and connection have no fixed order.
    ///
    /// `owner` is the solution the roster belongs to. The snapshot replaces
    /// that owner's roster and nothing else: one fleet can serve several
    /// solutions, and a site is divided among them, so "this list is now
    /// empty" from one must not recall another's robots.
    ///
    /// `hash` is the caller's content hash of this roster. Passing the same one
    /// twice is a no-op, which is what makes re-syncing cheap enough to trigger
    /// broadly; `None` (what `InitFleet` sends) always applies.
    ///
    /// A robot that leaves the roster of the solution in service was taken off by people:
    /// what is held for it while it is not heard is let go. A roster withdrawn as its
    /// solution stops says nothing of where the robots are.
    pub fn apply_robot_roster(
        &mut self,
        owner: &str,
        roster: Vec<RobotDeclaration>,
        hash: Option<&str>,
    ) -> RosterOutcome {
        let in_service = self.stop.is_none() && self.serving.as_deref() == Some(owner);
        let previous = self.rosters.entry(owner.to_owned()).or_default();
        if let Some(hash) = hash
            && previous.hash.as_deref() == Some(hash)
        {
            return RosterOutcome {
                applied: false,
                deferred: self.active_mission_count(),
                ..RosterOutcome::default()
            };
        }

        let mut next: HashMap<Uuid, Capabilities> = HashMap::with_capacity(roster.len());
        let mut next_names: HashMap<Uuid, String> = HashMap::with_capacity(roster.len());
        let mut next_sizes: HashMap<Uuid, f64> = HashMap::new();
        let mut next_deviations: HashMap<Uuid, probe_fleet_interface::DeviationLimits> =
            HashMap::new();
        let mut next_drives: HashMap<Uuid, crate::drive_settings::ModelDrive> =
            HashMap::with_capacity(roster.len());
        let mut next_settings: HashMap<Uuid, crate::robot_settings::DeclaredSettings> =
            HashMap::new();
        let mut next_slots: HashMap<Uuid, Vec<crate::deck::DeclaredSlot>> = HashMap::new();
        let mut next_models: HashMap<Uuid, String> = HashMap::with_capacity(roster.len());
        let mut next_footprints: HashMap<Uuid, crate::node_pairs::Footprint> = HashMap::new();
        let mut unsized_serials: Vec<String> = Vec::new();
        let mut outcome = RosterOutcome {
            applied: true,
            ..RosterOutcome::default()
        };
        for declaration in roster {
            let id = declaration.robot_id;
            // The channel caps what the declaration can grant.
            let capabilities = capability::within_channel(declaration.capabilities);
            match previous.declarations.get(&id) {
                Some(before)
                    if *before == capabilities
                        && previous.names.get(&id) == Some(&declaration.serial_number) => {}
                Some(_) => outcome.updated += 1,
                None => outcome.added += 1,
            }
            match declaration.longer_side_m {
                Some(side) => {
                    next_sizes.insert(id, side);
                }
                None => unsized_serials.push(declaration.serial_number.clone()),
            }
            if let Some(limits) = declaration.deviation {
                next_deviations.insert(id, limits);
            }
            next_drives.insert(id, declaration.drive);
            next_settings.insert(id, declaration.settings);
            if !declaration.slots.is_empty() {
                next_slots.insert(id, declaration.slots);
            }
            if let Some(footprint) = declaration.footprint {
                next_footprints.insert(id, footprint);
            }
            if let Some(model) = declaration.model_id {
                next_models.insert(id, model);
            }
            next_names.insert(id, declaration.serial_number);
            next.insert(id, capabilities);
        }
        let left: Vec<Uuid> = previous
            .declarations
            .keys()
            .filter(|id| !next.contains_key(*id))
            .copied()
            .collect();
        outcome.removed = left.len();
        Self::take_names(&mut self.declared_names, &mut self.handles, &next_names);
        previous.declarations = next;
        previous.names = next_names;
        previous.sizes = next_sizes;
        previous.deviations = next_deviations;
        previous.drives = next_drives;
        previous.settings = next_settings;
        previous.slots = next_slots;
        previous.models = next_models;
        previous.footprints = next_footprints;
        previous.hash = hash.map(str::to_owned);
        Self::log_unsized(unsized_serials);

        self.roster_heard = true;
        self.rebuild_declared();
        self.tell_taken_off(if in_service { left } else { Vec::new() });
        self.rebuild_settings();
        for handle in &mut self.handles {
            if let Some(name) = self.declared_names.get(&handle.robot_id) {
                handle.serial_number = Some(name.clone());
            }
            match self.declared_capabilities.get(&handle.robot_id) {
                Some(declared) => {
                    handle.capabilities =
                        Self::declared_on_channel(declared, &handle.reported_capabilities);
                    outcome.reached += 1;
                }
                None => handle.capabilities = handle.reported_capabilities.clone(),
            }
        }

        outcome.deferred = self.active_mission_count();
        outcome
    }

    /// Logs the `serials` of a roster's robots whose model has no size.
    fn log_unsized(mut serials: Vec<String>) {
        if !serials.is_empty() {
            serials.sort_unstable();
            tracing::info!(
                robots = ?serials,
                "robot model has no size: the default off-graph tolerance applies"
            );
        }
    }

    /// Tells the core which robots the rosters name now, and of those of `robots` none
    /// names that people took them off.
    fn tell_taken_off(&mut self, robots: Vec<Uuid>) {
        for robot in self.declared_capabilities.keys() {
            self.core.robot_on_roster(*robot);
        }
        for robot in robots {
            if self.declared_capabilities.contains_key(&robot) {
                continue;
            }
            let handle = self.handles.iter().find(|h| h.robot_id == robot);
            let reports = handle.map_or(0, |h| h.latest_report().snapshot.handover.heard_count);
            self.core.robot_taken_off(robot, reports);
        }
    }

    /// Records the names a roster gives, by robot id. A name is one robot's: a
    /// robot outside this roster loses the name the roster gives to another, or
    /// an order naming it could go to either.
    fn take_names(
        declared_names: &mut HashMap<Uuid, String>,
        handles: &mut [RobotActorHandle],
        names: &HashMap<Uuid, String>,
    ) {
        let given: HashSet<&str> = names.values().map(String::as_str).collect();
        declared_names.retain(|id, name| names.contains_key(id) || !given.contains(name.as_str()));
        for handle in handles {
            if !names.contains_key(&handle.robot_id)
                && handle
                    .serial_number
                    .as_deref()
                    .is_some_and(|name| given.contains(name))
            {
                tracing::warn!(
                    robot = %handle.robot_id,
                    name = handle.serial_number.as_deref().unwrap_or_default(),
                    "a roster gives this connected robot's name to another robot: it goes by no name now"
                );
                handle.serial_number = None;
            }
        }
        declared_names.extend(names.iter().map(|(id, name)| (*id, name.clone())));
    }

    /// Rebuilds the capabilities, sizes and models declared by robot id from
    /// every owner's roster.
    ///
    /// A robot that left one roster is no longer that solution's to declare,
    /// so its commissioned truth goes with it, unless another owner still
    /// declares it. It is *not* deregistered: a robot can be absent from every
    /// roster and still work here (a unit lent from another floor), so absence
    /// cannot mean "stop commanding" (ADR-039).
    fn rebuild_declared(&mut self) {
        self.declared_capabilities = self
            .rosters
            .values()
            .flat_map(|r| r.declarations.iter())
            .map(|(id, caps)| (*id, caps.clone()))
            .collect();
        self.declared_sizes = self
            .rosters
            .values()
            .flat_map(|r| r.sizes.iter())
            .map(|(id, side)| (*id, *side))
            .collect();
        self.declared_models = self
            .rosters
            .values()
            .flat_map(|r| r.models.iter())
            .map(|(id, model)| (*id, model.clone()))
            .collect();
        self.declared_footprints = self
            .rosters
            .values()
            .flat_map(|r| r.footprints.iter())
            .map(|(id, footprint)| (*id, *footprint))
            .collect();
    }

    /// Hands the robots the time after which a blocked one is in danger, once it is
    /// changed: a robot grades its own alarm by the time the fleet grades the stall by.
    /// See ADR-079.
    fn keep_blocked_danger(&mut self) {
        if self.drive_stall.blocked_danger_ms_for_robots() != self.declared_blocked_danger_ms {
            self.rebuild_settings();
        }
    }

    /// Rebuilds the settings each declared robot is handed from the rosters,
    /// the payloads their owners declare and the site's time for a blocked robot,
    /// and raises the scope's generation when any robot's settings changed.
    fn rebuild_settings(&mut self) {
        let blocked_danger_ms = self.drive_stall.blocked_danger_ms_for_robots();
        self.declared_blocked_danger_ms = blocked_danger_ms;
        let settings: HashMap<Uuid, probe_fleet_interface::RobotSettings> = self
            .rosters
            .iter()
            .flat_map(|(owner, r)| {
                let catalog = self.catalogs.get(owner);
                r.declarations.keys().map(move |id| {
                    let deviation = r.deviations.get(id).copied();
                    let drive = r
                        .drives
                        .get(id)
                        .and_then(|model| crate::drive_settings::settings_for(model, catalog))
                        .map(Box::new);
                    let mut model = r
                        .settings
                        .get(id)
                        .map(|declared| Box::new(declared.settings.clone()))
                        .unwrap_or_default();
                    if blocked_danger_ms.is_some() {
                        model.alarms.get_or_insert_default().blocked_danger_ms = blocked_danger_ms;
                    }
                    (
                        *id,
                        probe_fleet_interface::RobotSettings {
                            deviation,
                            drive,
                            model,
                            deck: r
                                .slots
                                .get(id)
                                .map(|slots| crate::deck::handed(slots))
                                .unwrap_or_default(),
                        },
                    )
                })
            })
            .collect();
        if settings != self.declared_settings {
            self.declared_settings = settings;
            self.settings_generation += 1;
        }
        self.judge_by_declared_payloads();
    }

    /// Has the core judge by the payload types declared now, and the alarm of
    /// what the fleet does not know of them say so.
    fn judge_by_declared_payloads(&mut self) {
        self.core.set_payload_facts(self.payload_facts());
        self.stand_ignored_options();
    }

    /// The payload types every owner declares, by name. Where owners declare one
    /// name, the served solution's stands.
    fn declared_payloads(&self) -> BTreeMap<&str, &crate::drive_settings::CatalogPayload> {
        let served = self.serving.as_deref();
        // The later one overrides: the served solution goes last.
        self.catalogs
            .iter()
            .filter(|(owner, _)| Some(owner.as_str()) != served)
            .chain(
                self.catalogs
                    .iter()
                    .filter(|(owner, _)| Some(owner.as_str()) == served),
            )
            .flat_map(|(_, catalog)| catalog.iter().map(|(name, p)| (name.as_str(), p)))
            .collect()
    }

    /// Raises [`POLICY_KEYS_IGNORED_CODE`] with each option the serving solution
    /// sent that the fleet does not know, or clears it when there is none.
    fn stand_ignored_options(&mut self) {
        let policy = self.applied_policy.iter().flat_map(|p| p.ignored.clone());
        let payloads = self.declared_payloads();
        let words = payloads.iter().flat_map(|(name, p)| {
            unknown_words(p).map(move |(option, word)| format!("{name}.{option}={word}"))
        });
        let ignored: Vec<String> = policy.chain(words).collect();
        let text = (!ignored.is_empty()).then(|| {
            let keys = ignored.join(", ");
            (
                format!(
                    "The solution's policy or payload types hold options this fleet does not know, left at their defaults: {keys}"
                ),
                crate::fleet_core::alarm_params([("keys", keys)]),
            )
        });
        self.core.stand_fleet_alarm(POLICY_KEYS_IGNORED_CODE, text);
    }

    /// What the core judges a transport's robots by: the payload types every
    /// owner declares, by name, and each rostered robot's carrier facts.
    fn payload_facts(&self) -> crate::payload_fit::PayloadFacts {
        let declared = (!self.catalogs.is_empty()).then(|| {
            let payloads = self.declared_payloads().into_iter();
            payloads
                .map(|(name, p)| {
                    (
                        name.to_owned(),
                        crate::payload_fit::DeclaredPayload {
                            weight_kg: p.weight_kg,
                            max_exposure_secs: p.max_exposure_secs,
                            on_cancel: p.on_cancel.as_deref().and_then(LadenCancel::from_word),
                            on_mismatch: p.on_mismatch.as_deref().and_then(OnMismatch::from_word),
                            carry_unread: p.carry_unread,
                            scan_by: p
                                .label_rule
                                .as_deref()
                                .filter(|_| p.instance_tracking)
                                .and_then(ScanSource::from_word),
                        },
                    )
                })
                .collect()
        });
        let carriers = self
            .rosters
            .values()
            .flat_map(|r| r.drives.iter().map(move |(id, model)| (r, id, model)))
            .map(|(roster, id, model)| {
                (
                    *id,
                    crate::payload_fit::Carrier {
                        accepts: model.accepts.clone(),
                        max_payload_kg: model.max_payload_kg,
                        slots: roster.slots.get(id).cloned().unwrap_or_default(),
                    },
                )
            })
            .collect();
        crate::payload_fit::PayloadFacts { declared, carriers }
    }

    /// Declared channels no registered robot answers for yet — what the serve
    /// layer should connect.
    #[must_use]
    pub fn unconnected_channels(&self) -> Vec<ChannelRequest> {
        let mut out: Vec<ChannelRequest> = Vec::new();
        for roster in self.rosters.values() {
            for (&robot_id, caps) in &roster.declarations {
                let (Some(channel), Some(serial)) = (
                    capability::declared_channel(caps),
                    roster.names.get(&robot_id),
                ) else {
                    continue;
                };
                // A robot already registered, under whatever serial, is on its
                // channel: a second one would take over its broker session.
                let registered = self.handles.iter().any(|h| h.robot_id == robot_id);
                if registered || out.iter().any(|r| r.robot_id == robot_id) {
                    continue;
                }
                out.push(ChannelRequest {
                    serial_number: serial.clone(),
                    robot_id,
                    channel,
                });
            }
        }
        out
    }

    /// Missions still running — under `DRAIN` these finish on the roster the
    /// snapshot just replaced.
    fn active_mission_count(&self) -> usize {
        self.core
            .missions()
            .iter()
            .filter(|m| !m.state().is_terminal())
            .count()
    }

    /// Configure the topology (route graph + zones) that enables in-tick
    /// planner routing and per-hop traffic gating ([`FleetCore::with_world`]).
    #[must_use]
    pub fn with_world(
        mut self,
        graph: probe_world::RouteGraph,
        zones: Vec<probe_world::Zone>,
    ) -> Self {
        self.core.set_world(graph, zones);
        self
    }

    /// Install the live `enabled` layer in place (ADR-068) — the tick task's
    /// override handler calls this, and the derived world is rebuilt from it.
    /// Returns what the snapshot changed, which is what `SyncFleet` reports.
    pub fn set_overrides(
        &mut self,
        overrides: crate::overrides::Overrides,
    ) -> crate::overrides::OverrideDiff {
        self.core.set_overrides(overrides)
    }

    /// [`set_overrides`](Self::set_overrides) in send order: see
    /// [`FleetCore::set_overrides_in_order`](crate::fleet_core::FleetCore::set_overrides_in_order).
    pub fn set_overrides_in_order(
        &mut self,
        overrides: crate::overrides::Overrides,
        generation: u64,
        handover: bool,
    ) -> Option<crate::overrides::OverrideDiff> {
        self.core
            .set_overrides_in_order(overrides, generation, handover)
    }

    /// The live layer as it stands (ADR-068).
    #[must_use]
    pub fn overrides(&self) -> &crate::overrides::Overrides {
        self.core.overrides()
    }

    /// Configure the job templates a `JobTemplate` order expands into.
    /// Builder form for wiring; the in-place [`set_templates`] is what `InitFleet`
    /// reaches through the tick task.
    ///
    /// [`set_templates`]: Self::set_templates
    #[must_use]
    pub fn with_templates(mut self, templates: crate::template::TemplateRegistry) -> Self {
        self.core.set_templates(templates);
        self
    }

    /// Install the job template snapshot in place — the tick task's
    /// `SetTemplates` handler calls this. Returns whether the set changed.
    pub fn set_templates(&mut self, templates: crate::template::TemplateRegistry) -> bool {
        self.core.set_templates(templates)
    }

    /// Install the payload types `owner` declares — the tick task's
    /// `SetPayloadCatalog` handler calls this. Returns whether they changed.
    /// Every robot of that owner's roster is handed them in its settings.
    pub fn set_payload_catalog(
        &mut self,
        owner: &str,
        catalog: crate::drive_settings::Catalog,
    ) -> bool {
        if self.catalogs.get(owner) == Some(&catalog) {
            return false;
        }
        for (payload, declared) in &catalog {
            for (option, word) in unknown_words(declared) {
                tracing::warn!(%payload, %option, %word, "an option of the payload type is no word this fleet knows: the site's policy says instead");
            }
        }
        self.catalogs.insert(owner.to_owned(), catalog);
        self.rebuild_settings();
        true
    }

    /// Release the hold on a robot whose software update Solution installed —
    /// the tick task's `SoftwareUpdateInstalled` handler calls this. `Ok(false)`
    /// when nothing was held for that ticket.
    ///
    /// # Errors
    /// The core's message if the matched hold task could not be released.
    pub fn complete_software_update(
        &mut self,
        robot_id: Uuid,
        release_id: &str,
        ticket: Uuid,
    ) -> Result<bool, String> {
        self.core
            .complete_software_update(robot_id, release_id, ticket)
    }

    /// Take in how a held software update ended short of an install — the tick
    /// task's `SoftwareUpdateSettled` handler calls this. `false` when nothing is
    /// held for that ticket.
    pub fn settle_software_update(
        &mut self,
        robot_id: Uuid,
        release_id: &str,
        ticket: Uuid,
        outcome: crate::fleet_core::UpdateOutcome,
    ) -> bool {
        self.core
            .settle_software_update(robot_id, release_id, ticket, outcome)
    }

    /// Register a charge station the energy policy can reserve.
    #[must_use]
    pub fn with_charger(mut self, charger: Box<dyn probe_charger::ChargerPort>) -> Self {
        self.core.register_charger(charger);
        self
    }

    /// Register a charge station in place.
    pub fn register_charger(&mut self, charger: Box<dyn probe_charger::ChargerPort>) {
        self.core.register_charger(charger);
    }

    /// Wire the upstream system this fleet takes orders from (ADR-006 §1.7).
    #[must_use]
    pub fn with_host(mut self, host: Box<dyn probe_host_interface::HostInterfacePort>) -> Self {
        self.core.set_host(host);
        self
    }

    /// Wire (or replace) the upstream system in place.
    pub fn set_host(&mut self, host: Box<dyn probe_host_interface::HostInterfacePort>) {
        self.core.set_host(host);
    }

    /// See [`FleetCore::note_fleet_event`](crate::fleet_core::FleetCore::note_fleet_event).
    pub fn note_fleet_event(&mut self, (code, message, params): crate::fleet_core::FleetAlarmText) {
        self.core.note_fleet_event(code, message, params);
    }

    /// See [`FleetCore::stand_fleet_alarm`](crate::fleet_core::FleetCore::stand_fleet_alarm).
    pub fn stand_fleet_alarm(
        &mut self,
        code: &str,
        text: Option<(String, std::collections::BTreeMap<String, String>)>,
    ) {
        self.core.stand_fleet_alarm(code, text);
    }

    /// Raises a standing fleet alarm of grade `Danger`, or clears it with `None`.
    pub fn stand_fleet_danger(
        &mut self,
        code: &str,
        text: Option<(String, std::collections::BTreeMap<String, String>)>,
    ) {
        self.core
            .stand_fleet_alarm_at(probe_alarm::AlarmGrade::Danger, code, text);
    }

    /// See [`FleetCore::note_unreadable_orders`](crate::fleet_core::FleetCore::note_unreadable_orders).
    pub fn note_unreadable_orders(&mut self, orders: Vec<uuid::Uuid>) {
        self.core.note_unreadable_orders(orders);
    }

    /// Bring back the work in progress a restart read from the order ledger
    /// (ADR-051, ADR-077 ⑧). See
    /// [`FleetCore::restore`](crate::fleet_core::FleetCore::restore).
    ///
    /// A ledger reached once the solution is in service brings back work and ways of robots
    /// its roster may not name: they are let go as [`Self::begin_service`] lets them go.
    pub fn restore(&mut self, snapshot: crate::persist::FleetPersistSnapshot) {
        let settings = snapshot.settings;
        self.comms
            .apply_saved_restart_claim(settings.restart_claim_secs);
        self.comms
            .apply_saved_new_place_wait(settings.new_place_wait_secs);
        self.intake_config.apply_saved(settings.intake);
        self.network_config.apply_saved(settings.network);
        self.apply_live_limits();
        self.core.restore(snapshot);
        self.tell_where_known();
        if self.stop.is_none() && self.serving.is_some() {
            self.let_go_unlisted();
        }
    }

    /// Tells the core that people took off each robot it holds something for that no roster
    /// names, where a roster has come at all.
    fn let_go_unlisted(&mut self) {
        if self.roster_heard {
            let held_for = self.core.robots_held_for().collect();
            self.tell_taken_off(held_for);
        }
    }

    /// Tells the core that people took off each robot it has come to hold something for since
    /// that no roster names and no channel serves: that they left the floor before the
    /// solution came into service was told only of those held for by then.
    fn let_go_unserved(&mut self) {
        if !self.roster_heard || self.stop.is_some() || self.serving.is_none() {
            return;
        }
        let served = |robot: &Uuid| self.handles.iter().any(|h| h.robot_id == *robot);
        let held_for = self.core.robots_held_for();
        let unserved = held_for
            .filter(|robot| !self.declared_capabilities.contains_key(robot) && !served(robot));
        let unserved: Vec<Uuid> = unserved.collect();
        if !unserved.is_empty() {
            self.tell_taken_off(unserved);
        }
    }

    /// Tells the actor of each robot whose place is not believed yet where the fleet knows
    /// the robot to have been. A robot may be on the broker before the ledger is read back,
    /// and before the world its way lies on is in. Each hears of the map of that world first,
    /// which a place has to be on.
    fn tell_where_known(&mut self) {
        self.tell_map();
        self.known_untold = self.handles.iter().map(|handle| handle.robot_id).collect();
        self.tell_where_untold();
    }

    /// Tells it to the actors that have not taken it yet. One that did not would believe the
    /// robot at its word, with no person seeing to a doubt the fleet had of it.
    fn tell_where_untold(&mut self) {
        let after = self.core.new_place_after();
        let untold = std::mem::take(&mut self.known_untold);
        for handle in self.handles.iter().filter(|h| untold.contains(&h.robot_id)) {
            let robot = handle.robot_id;
            let known = Command::WasOn(self.core.known_of(robot), after);
            if handle.command_tx.try_send(known).is_err() {
                self.known_untold.insert(robot);
                tracing::warn!(%robot, "the robot's actor did not take where the fleet knew it: it is told again");
            }
        }
    }

    /// Tells each robot's actor the way the robot is let drive, where that changed. Before
    /// the tick's dispatches go out: a robot may be heard on its way soon after.
    fn tell_ways(&mut self) {
        for handle in &mut self.handles {
            let way = self.core.way_let(handle.robot_id);
            if way.clone().eq(handle.way_told.iter().map(String::as_str)) {
                continue;
            }
            let way: Vec<String> = way.map(str::to_owned).collect();
            let floor = self.core.stretches_of(&way);
            // With no world in yet the way lies nowhere: told once one is.
            if way.is_empty() || !floor.is_empty() {
                handle.way_told = way;
                handle.way_tx.send_replace(floor);
            }
        }
    }

    /// The new-place wait this run starts with (see
    /// [`FleetCore::set_new_place_after`]). One saved from the console replaces it.
    pub fn set_new_place_after(&mut self, after: Duration) {
        self.comms.set_new_place_wait(after);
        self.core.set_new_place_after(after);
    }

    /// Hands the core the settings that may have changed since the last tick.
    fn apply_live_limits(&mut self) {
        self.core.set_new_place_after(self.comms.new_place_wait());
        self.intake_config.note_robots(self.handles.len());
        self.core.set_max_live_orders(self.intake_config.limit());
        let network = self.network_config.limits();
        self.core
            .set_off_graph_tolerance(network.off_graph_tolerance_m, network.off_graph_size_factor);
        self.core.set_park_limit_m(network.world_swap_park_limit_m);
    }

    /// Settle by hand an order the ledger kept but this fleet could not read.
    /// See [`FleetCore::settle_unreadable`](crate::fleet_core::FleetCore::settle_unreadable).
    ///
    /// # Errors
    /// See [`FleetCore::settle_unreadable`](crate::fleet_core::FleetCore::settle_unreadable).
    pub fn settle_unreadable(
        &mut self,
        order_id: Uuid,
        external_id: &str,
        settlement: &crate::payload_hold::Settlement,
    ) -> Result<crate::payload_hold::PayloadPlace, crate::payload_hold::HoldError> {
        self.core
            .settle_unreadable(order_id, external_id, settlement)
    }

    /// See [`FleetCore::awaits_robot`].
    #[must_use]
    pub fn awaits_robot(&self, mission: &Mission) -> bool {
        self.core.awaits_robot(mission)
    }

    /// See [`FleetCore::can_hold`].
    #[must_use]
    pub fn can_hold(&self, mission: crate::ids::MissionId) -> bool {
        self.core.can_hold(mission)
    }

    /// Hold a mission for a person who asks for it, and have a robot that may still have
    /// some of it stop once it is heard. Returns the robot. See
    /// [`FleetCore::hold_by_person`].
    ///
    /// # Errors
    /// See [`FleetCore::hold_by_person`].
    pub async fn hold_by_person(
        &mut self,
        mission: Uuid,
    ) -> Result<HeldAct<Uuid>, crate::payload_hold::HoldRefusal> {
        use crate::payload_hold::HoldRefusal;
        self.tell_awaited_answers();
        let inputs = self.robot_states();
        let (robot, stops) = self.core.hold_by_person(mission, &inputs)?;
        self.deliver_cancels(stops).await;
        let held = self.held_order(mission);
        let (order, cause) = held.map_err(|_| HoldRefusal::Unknown)?;
        Ok(HeldAct {
            result: robot,
            order,
            cause,
        })
    }

    /// Resume a held mission on the same robot and clear that robot's circuit
    /// breaker, from where the person `found` the payload if they say. See
    /// [`FleetCore::resume_from`].
    ///
    /// # Errors
    /// See [`FleetCore::resume_from`].
    pub async fn resume_held(
        &mut self,
        mission: Uuid,
        found: Option<crate::payload_hold::PayloadFound>,
    ) -> Result<HeldAct<Uuid>, crate::payload_hold::HoldError> {
        let (order, cause) = self.held_order(mission)?;
        let inputs = self.robot_states();
        let robot = self.core.resume_from(mission, found, &inputs)?;
        self.reset_breaker(robot).await;
        Ok(HeldAct {
            result: robot,
            order,
            cause,
        })
    }

    /// Take a person's word of which payload the robot of a held mission has, and
    /// clear that robot's circuit breaker where the work goes on by it. See
    /// [`FleetCore::confirm_payload_id`].
    ///
    /// # Errors
    /// See [`FleetCore::confirm_payload_id`].
    pub async fn confirm_payload_id(
        &mut self,
        mission: Uuid,
        payload_id: &str,
        by: Option<&str>,
    ) -> Result<HeldAct<crate::fleet_core::IdEntered>, crate::payload_hold::HoldError> {
        // Entered again, the mission may be held no longer.
        let held = self.held_order(mission);
        let entered = self.core.confirm_payload_id(mission, payload_id, by)?;
        if entered.went_on {
            self.reset_breaker(entered.robot).await;
        }
        let (order, cause) = match held {
            Ok(held) => held,
            Err(e) => (
                self.core.order_of_mission(mission).ok_or(e)?,
                crate::payload_hold::EndReason::PayloadUnread,
            ),
        };
        Ok(HeldAct {
            result: entered,
            order,
            cause,
        })
    }

    /// The order of held `mission` and what held it.
    fn held_order(
        &self,
        mission: Uuid,
    ) -> Result<(Uuid, crate::payload_hold::EndReason), crate::payload_hold::HoldError> {
        let hold = self
            .core
            .held()
            .get(&crate::ids::MissionId::from_uuid(mission))
            .ok_or(crate::payload_hold::HoldError::NotHeld)?;
        let order = self
            .core
            .order_of_mission(mission)
            .ok_or(crate::payload_hold::HoldError::NotHeld)?;
        Ok((order, hold.cause))
    }

    /// Change how urgent a waiting order is. See
    /// [`FleetCore::change_priority`].
    ///
    /// # Errors
    /// See [`crate::fleet_core::PriorityRefusal`].
    pub fn change_priority(
        &mut self,
        order: &crate::fleet_core::OrderKey,
        to: crate::order::OrderPriority,
        by: crate::order::PrioritySetBy,
        request: Option<&str>,
    ) -> Result<crate::fleet_core::PriorityChange, crate::fleet_core::PriorityRefusal> {
        self.tell_awaited_answers();
        self.core.change_priority(order, to, by, request)
    }

    /// Change where an order takes its payload. A robot on its way with it turns off once the
    /// ledger holds the change, and a circuit breaker that tripped stands: the upstream is
    /// not the person who has seen to the robot. See [`FleetCore::change_destination`].
    ///
    /// # Errors
    /// See [`crate::fleet_core::DestinationRefusal`].
    pub fn change_destination(
        &mut self,
        order: &crate::fleet_core::OrderKey,
        to: &str,
        request: Option<&str>,
    ) -> Result<crate::fleet_core::DestinationChange, crate::fleet_core::DestinationRefusal> {
        self.tell_awaited_answers();
        let inputs = self.robot_states();
        let change = self.core.change_destination(order, to, request, &inputs)?;
        self.core.turn_once_written(change.order);
        Ok(change)
    }

    /// Tell the core which dispatches robots have yet to answer.
    fn tell_awaited_answers(&mut self) {
        let sent = self.awaited.iter().map(|(task, w)| (*task, w.robot_id));
        self.core.set_awaited_answers(sent.collect());
    }

    /// The orders waiting raised since the last call. See
    /// [`FleetCore::take_priority_raises`].
    pub fn take_priority_raises(&mut self) -> Vec<crate::fleet_core::PriorityChange> {
        self.core.take_priority_raises()
    }

    /// The payloads set off to the site's put-away port since the last call. See
    /// [`FleetCore::take_put_aways`].
    pub fn take_put_aways(&mut self) -> Vec<crate::fleet_core::SentToPutAway> {
        self.core.take_put_aways()
    }

    /// The changes ending orders made to the robots' payload memory since the
    /// last call. See [`FleetCore::take_payload_marks`].
    pub fn take_payload_marks(&mut self) -> Vec<crate::fleet_core::PayloadMark> {
        self.core.take_payload_marks()
    }

    /// What the slots of each robot that works by slots hold. See
    /// [`FleetCore::decks_shown`].
    #[must_use]
    pub fn decks_shown(
        &self,
    ) -> std::collections::HashMap<Uuid, Vec<crate::fleet_core::SlotAboard>> {
        self.core.decks_shown()
    }

    /// A person says whether `robot` carries a payload, and what each of its slots holds by
    /// it is returned. See [`FleetCore::settle_payload`].
    ///
    /// # Errors
    /// [`SettlePayloadError::UnknownRobot`] for a robot this fleet does not
    /// hold, [`SettlePayloadError::UnknownSlot`] for a `slot` it has not, and
    /// [`SettlePayloadError::Busy`] as [`FleetCore::settle_payload`] and
    /// [`FleetCore::settle_slot`] refuse.
    pub fn settle_payload(
        &mut self,
        robot: Uuid,
        slot: Option<&str>,
        aboard: bool,
    ) -> Result<PayloadSettled, SettlePayloadError> {
        if !self.handles.iter().any(|h| h.robot_id == robot) {
            return Err(SettlePayloadError::UnknownRobot);
        }
        let done = match slot {
            Some(slot) if !self.core.has_slot(robot, slot) => {
                return Err(SettlePayloadError::UnknownSlot);
            }
            Some(slot) => self.core.settle_slot(robot, slot, aboard),
            None => self.core.settle_payload(robot, aboard),
        };
        let slots = done.map_err(SettlePayloadError::Busy)?;
        let aboard = self.core.remembers_payload(robot);
        Ok(PayloadSettled { aboard, slots })
    }

    /// The slot the payload of `mission` is in. See [`FleetCore::slot_of_mission`].
    #[must_use]
    pub fn slot_of_mission(&self, mission: Uuid) -> Option<String> {
        self.core.slot_of_mission(mission)
    }

    /// A person saw `door` closed on site. See [`FleetCore::confirm_door_closed`].
    ///
    /// # Errors
    /// [`crate::fleet_core::DoorNotLeftOpen`] when nothing stands against it.
    pub fn confirm_door_closed(
        &mut self,
        door: &str,
    ) -> Result<(), crate::fleet_core::DoorNotLeftOpen> {
        self.core.confirm_door_closed(door)
    }

    /// Settle a held mission the way a person found it and clear the robot's
    /// circuit breaker, as resuming does: the person has seen to what held it,
    /// and a breaker left tripped would keep the robot from work with nothing
    /// standing to say so. Returns where the payload is and the mission's order.
    /// See [`FleetCore::settle_held`].
    ///
    /// # Errors
    /// See [`FleetCore::settle_held`].
    pub fn settle_held(
        &mut self,
        mission: Uuid,
        settlement: &crate::payload_hold::Settlement,
    ) -> Result<HeldAct<crate::payload_hold::PayloadPlace>, crate::payload_hold::HoldError> {
        let (order, cause) = self.held_order(mission)?;
        let robot = self
            .core
            .held()
            .get(&crate::ids::MissionId::from_uuid(mission))
            .map(|hold| hold.robot);
        let result = self.core.settle_held(mission, settlement)?;
        if let Some(robot) = robot {
            self.clear_breaker_now(robot);
        }
        Ok(HeldAct {
            result,
            order,
            cause,
        })
    }

    /// Send a held mission on to `place` with the same robot and clear that
    /// robot's circuit breaker. Returns the robot and the mission's order. See
    /// [`FleetCore::redirect_held`].
    ///
    /// # Errors
    /// See [`FleetCore::redirect_held`].
    pub async fn redirect_held(
        &mut self,
        mission: Uuid,
        place: &str,
        by: Option<&str>,
    ) -> Result<HeldAct<Uuid>, crate::payload_hold::HoldError> {
        let (order, cause) = self.held_order(mission)?;
        self.tell_awaited_answers();
        let inputs = self.robot_states();
        let robot = self.core.redirect_held(mission, place, by, &inputs)?;
        self.reset_breaker(robot).await;
        Ok(HeldAct {
            result: robot,
            order,
            cause,
        })
    }

    /// Where `robot` is taking a held payload it was sent on with, and who sent
    /// it. See [`FleetCore::redirect_of`].
    #[must_use]
    pub fn redirect_of(&self, robot: Uuid) -> Option<&crate::payload_hold::Redirect> {
        self.core.redirect_of(robot)
    }

    /// Apply the site's payload-hold options (`InitFleet.policy_json`).
    pub fn set_site_policy(&mut self, policy: crate::site_policy::SitePolicy) {
        self.core.set_site_policy(policy);
    }

    /// Apply the policy a hand-over brought: the options the core acts on, the
    /// charge thresholds, and what a graceful stop does with unstarted work.
    /// Keys the fleet does not know raise [`POLICY_KEYS_IGNORED_CODE`]; a
    /// policy without any takes them out of it.
    pub fn apply_policy(&mut self, applied: crate::site_policy::AppliedPolicy) {
        self.core.set_site_policy(applied.site.clone());
        self.core.set_charge_policy(&applied.document.charge);
        self.core
            .set_unstarted_on_stop(applied.document.stop.unstarted);
        if !applied.ignored.is_empty() {
            let keys = applied.ignored.join(", ");
            tracing::warn!(%keys, "the solution's policy holds keys this fleet does not know: ignored");
        }
        self.applied_policy = Some(applied);
        self.stand_ignored_options();
        self.policy_applied_at_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .and_then(|d| u64::try_from(d.as_millis()).ok());
    }

    /// The site's policy as the fleet acts on it now, where it came from, and
    /// the deployment's route-cost values beside it (`GET /policy/applied`).
    #[must_use]
    pub fn policy_applied(&self) -> crate::wire::AppliedPolicyBody {
        use crate::wire::{BusyWeightsBody, DriveTimesBody, RouteCostBody};
        let drive = |t: probe_orchestration::DriveTimes| DriveTimesBody {
            cruise_mm_s: t.cruise_mm_s,
            turn_ms_per_rad: t.turn_ms_per_rad,
            stop_ms: t.stop_ms,
        };
        let times = self.core.drive_times();
        let busy = self.core.busy_weights();
        crate::wire::AppliedPolicyBody {
            policy: self
                .applied_policy
                .as_ref()
                .map(|applied| applied.document.clone())
                .unwrap_or_default(),
            solution: self.applied_policy.as_ref().and(self.serving.clone()),
            applied_at_ms: self.policy_applied_at_ms,
            ignored: self
                .applied_policy
                .as_ref()
                .map(|applied| applied.ignored.clone())
                .unwrap_or_default(),
            stop_unstarted: self.core.unstarted_on_stop(),
            route_cost: RouteCostBody {
                by_time: times.by_time,
                pivots: drive(times.pivots),
                steers: drive(times.steers),
                busy: BusyWeightsBody {
                    every_ms: busy.every_ms,
                    standing_ms: busy.standing_ms,
                    following_ms: busy.following_ms,
                    opposing_ms: busy.opposing_ms,
                    bound_ms: busy.bound_ms,
                    zone_turn_ms: busy.zone_turn_ms,
                    cap_ms: busy.cap_ms,
                },
            },
            boot_quarantine: self.boot_quarantine,
        }
    }

    /// Note this boot's crash-loop quarantine decision, made on the ledger
    /// before any hand-over, for [`Self::policy_applied`] to say.
    pub fn note_boot_quarantine(&mut self, decision: crate::wire::BootQuarantineBody) {
        self.boot_quarantine = Some(decision);
    }

    /// The policy the last hand-over brought, if one came since boot.
    #[must_use]
    pub fn applied_policy(&self) -> Option<&crate::site_policy::AppliedPolicy> {
        self.applied_policy.as_ref()
    }

    /// The held missions as the console lists them.
    #[must_use]
    pub fn held_missions(&self) -> Vec<crate::wire::HeldMission> {
        self.core.held_missions()
    }

    /// The missions held because their robot may carry the payload.
    #[must_use]
    pub fn held(
        &self,
    ) -> &std::collections::BTreeMap<crate::ids::MissionId, crate::payload_hold::Hold> {
        self.core.held()
    }

    async fn forget_task(&mut self, robot: Uuid, task: Uuid) {
        let Some(command_tx) = self
            .handles
            .iter()
            .find(|h| h.robot_id == robot)
            .map(|h| h.command_tx.clone())
        else {
            return;
        };
        if command_tx
            .send_timeout(Command::ForgetTask(task), INTERRUPT_SEND_TIMEOUT)
            .await
            .is_err()
        {
            tracing::warn!(%robot, %task, "ended task not forgotten yet: the robot's actor did not take the command; sent again next tick");
            self.unforgotten.push((robot, task));
        }
    }

    /// Sends the session cleanups an actor did not take again, without waiting
    /// on a queue still full. One whose task went out again under the same id
    /// since is dropped: it would end the new run.
    fn forget_again(&mut self) {
        for (robot, task) in std::mem::take(&mut self.unforgotten) {
            if self.core.robot_of_task(task).is_some() {
                continue;
            }
            let Some(handle) = self.handles.iter().find(|h| h.robot_id == robot) else {
                continue;
            };
            match handle.command_tx.try_send(Command::ForgetTask(task)) {
                Ok(()) | Err(mpsc::error::TrySendError::Closed(_)) => {}
                Err(mpsc::error::TrySendError::Full(_)) => self.unforgotten.push((robot, task)),
            }
        }
    }

    /// Keeps the bundles of the current and the reserved layout on the shelf.
    fn keep_bundles(&self) {
        self.bundles
            .refresh(self.core.layout(), self.core.reserved_layout(), |hash| {
                self.core.layout_bundle(hash).map(|b| b.to_bytes())
            });
    }

    /// Completes each handover the core decided into an `InitRobot` and hands
    /// it to the robot's actor. Not waited on: a handover that does not get
    /// through is not reported taken, and the core sends it again. See ADR-088.
    ///
    /// Keeps the shelf first, every tick, so the bundle listener holds a
    /// reserved layout before any handover names it.
    fn send_inits(&self, inits: &[InitIntent]) {
        self.keep_bundles();
        if inits.is_empty() {
            return;
        }
        let clock = i64::try_from(self.core.wall_ms()).unwrap_or(i64::MAX);
        let layout = self.bundles.notices();
        for intent in inits {
            let Some(handle) = self.handles.iter().find(|h| h.robot_id == intent.robot_id) else {
                continue;
            };
            let settings = self.settings_notice(handle);
            let init = intent
                .clone()
                .into_init(&self.fleet_epoch, clock, layout.clone(), settings);
            if let Err(e) = handle.command_tx.try_send(Command::Init(Box::new(init))) {
                tracing::warn!(robot = %intent.robot_id, error = %e, "handover not handed to the robot's actor; sent again later");
            }
        }
    }

    /// Whether the fleet knows what each robot is declared: a roster has come in,
    /// and the boot's wait for a handover is over, which ends once the payloads
    /// the settings are worked out from are in too. A handover that comes after
    /// that wait was given up brings the payloads a moment after the roster, and
    /// the settings go out again with them.
    fn settings_known(&self) -> bool {
        self.roster_heard && !self.core.awaiting_handover()
    }

    /// The settings scope of the handover of `handle`'s robot. Before those are
    /// known ([`Self::settings_known`]) it leaves the settings open and the robot
    /// keeps those it holds, under a generation below any the fleet sends after.
    /// From then on it says them, set to nothing for a robot no roster declares.
    fn settings_notice(&self, handle: &RobotActorHandle) -> SettingsNotice {
        if !self.settings_known() {
            return SettingsNotice {
                settings: None,
                generation: 0,
            };
        }
        SettingsNotice {
            settings: Some(handed_settings(
                &self.declared_settings,
                handle.robot_id,
                &handle.latest_report().snapshot,
            )),
            generation: self.settings_generation,
        }
    }

    /// Sends each robot that took its handover the settings it does not report
    /// holding, again at the resend pace until it does, and stands
    /// [`SETTINGS_UNDELIVERED_CODE`] on one that goes too long without them. A
    /// robot not heard, or one still before its handover, is left as it stands:
    /// the handover it is sent carries the settings. Not waited on, like the
    /// handovers. See ADR-088.
    ///
    /// A robot no roster declares is set nothing, and one still holding the
    /// settings of a roster that dropped it is sent that: it runs on its own
    /// values like a robot never declared. Before the settings are known
    /// ([`Self::settings_known`]), as on a fleet that went on with its boot
    /// world, nothing is sent and a robot keeps the settings it holds.
    ///
    /// Returns the hash of the fleet's settings for each robot it looked at.
    fn send_settings(&mut self) -> HashMap<Uuid, String> {
        let mut wanted = HashMap::new();
        if !self.settings_known() {
            return wanted;
        }
        let robots: HashSet<Uuid> = self.handles.iter().map(|h| h.robot_id).collect();
        let mut verdicts: Vec<(Uuid, bool)> = self
            .settings_syncs
            .retain(&robots)
            .into_iter()
            .map(|robot| (robot, false))
            .collect();
        let now = clock::now();
        let syncs = &mut self.settings_syncs;
        for handle in &self.handles {
            let report = handle.latest_report();
            let handover = &report.snapshot.handover;
            if report.snapshot.silent || !handover.handed_over() {
                continue;
            }
            let settings =
                handed_settings(&self.declared_settings, handle.robot_id, &report.snapshot);
            let want = settings.hash();
            let due = syncs.due(
                handle.robot_id,
                handover.report.robot_settings_hash.as_deref(),
                &want,
                now,
            );
            verdicts.push((handle.robot_id, due.undelivered));
            wanted.insert(handle.robot_id, want.clone());
            if !due.send {
                continue;
            }
            let sync = probe_fleet_interface::SyncRobot {
                robot_id: handle.robot_id,
                hash: want,
                scope: probe_fleet_interface::SyncScope::RobotSettings {
                    settings: settings.clone(),
                },
                fleet_epoch: self.fleet_epoch.clone(),
                generation: self.settings_generation,
            };
            if let Err(e) = handle.command_tx.try_send(Command::Sync(Box::new(sync))) {
                tracing::warn!(robot = %handle.robot_id, error = %e, "settings not handed to the robot's actor; sent again later");
            }
        }
        for (robot, undelivered) in verdicts {
            let text = undelivered.then(|| {
                (
                    "the robot has not taken the settings the fleet sends it — it keeps its \
                     work and runs on the values it holds; check its connection and software \
                     version"
                        .to_owned(),
                    std::collections::BTreeMap::new(),
                )
            });
            self.core.stand_robot_alarm(
                SETTINGS_UNDELIVERED_CODE,
                robot,
                probe_alarm::AlarmGrade::Caution,
                text,
            );
        }
        wanted
    }

    /// Stands [`SETTINGS_REFUSED_CODE`] on each robot that does not run by some of the
    /// settings its model sets, those it refused with those the fleet left out of its
    /// roster, and [`SETTINGS_UNSUPPORTED_CODE`] on one whose software takes none of
    /// them; each falls once that is over. See ADR-088.
    ///
    /// `wanted` is the hash of the fleet's settings by robot, for those heard and past
    /// their handover; the others are left as they stand. So is one whose report answers
    /// other settings than the fleet's: it has yet to say what it makes of these. What an
    /// earlier boot said raises nothing, and what stands of it falls once this boot says
    /// otherwise. A robot behind a channel that carries no
    /// settings, which reports no hash of any, takes none by its nature and stands
    /// nothing.
    fn judge_settings(&mut self, wanted: &HashMap<Uuid, String>) {
        let mut verdicts = Vec::new();
        for handle in &self.handles {
            let robot = handle.robot_id;
            let report = handle.latest_report();
            let snapshot = &report.snapshot;
            let (Some(want), Some(announce)) = (wanted.get(&robot), &snapshot.handover.announce)
            else {
                continue;
            };
            let untaken = self
                .declared_settings
                .get(&robot)
                .filter(|_| {
                    snapshot.handover.report.robot_settings_hash.is_some()
                        && !crate::robot_settings::takes_model(Some(announce))
                })
                .map(|declared| declared.model.groups())
                .unwrap_or_default();
            verdicts.push((
                SETTINGS_UNSUPPORTED_CODE,
                robot,
                crate::robot_settings::unsupported_text(&untaken),
            ));

            let said = report
                .settings
                .as_ref()
                .filter(|said| said.boot_id == announce.boot_id);
            if said.is_some_and(|said| said.hash != *want) {
                continue;
            }
            if said.is_none() && crate::robot_settings::takes_model(Some(announce)) {
                let source = robot.to_string();
                let mut standing = self.core.active_alarms();
                if standing.any(|a| a.code.as_str() == SETTINGS_REFUSED_CODE && a.source == source)
                {
                    continue;
                }
            }
            // Of two rosters declaring the robot its settings are the later one's.
            let mut refused = self
                .rosters
                .values()
                .rev()
                .find(|roster| roster.declarations.contains_key(&robot))
                .and_then(|roster| roster.settings.get(&robot))
                .map(|declared| declared.refused.clone())
                .unwrap_or_default();
            refused.extend(said.into_iter().flat_map(|said| said.refused.clone()));
            verdicts.push((
                SETTINGS_REFUSED_CODE,
                robot,
                crate::robot_settings::refused_text(&refused),
            ));
        }
        for (code, robot, text) in verdicts {
            self.core
                .stand_robot_alarm(code, robot, probe_alarm::AlarmGrade::Caution, text);
        }
    }

    /// The robots heard and past their handover that report their layouts. One
    /// that reports no layout slot drives without the check (ADR-087 D7) and is
    /// left out of the rollout.
    fn robot_layouts(&self) -> Vec<RobotLayouts> {
        self.handles
            .iter()
            .filter_map(|handle| {
                let report = handle.latest_report();
                let snapshot = &report.snapshot;
                let handover = &snapshot.handover;
                let slots = &handover.report;
                if snapshot.silent
                    || !handover.handed_over()
                    || (slots.layout_active.is_none() && slots.layout_ready.is_none())
                {
                    return None;
                }
                Some(RobotLayouts {
                    robot: handle.robot_id,
                    idle: snapshot.current_task.is_none() && snapshot.reported_executing.is_none(),
                    active: slots.layout_active.as_ref().and_then(|s| s.layout.clone()),
                    ready: slots.layout_ready.as_ref().and_then(|s| s.layout.clone()),
                })
            })
            .collect()
    }

    /// Decides which robots fetch the reserved layout and tells the core
    /// whether the swap may come as far as their layouts go. Runs before the
    /// core's tick, and before an install tries the swap, so a world reserved
    /// while robots are connected never goes in ahead of their layouts. See
    /// ADR-087 D4.
    fn hold_swap_for_layouts(&mut self) {
        let robots = self.robot_layouts();
        let take_limit = self.layout_rollout_config.take_limit();
        let at_once =
            usize::try_from(self.layout_rollout_config.fetches_at_once()).unwrap_or(usize::MAX);
        self.layout_syncs.set_undelivered_after(take_limit);
        self.layout_plan = self.layout_rollout.plan(
            self.core.layout(),
            self.core.reserved_layout(),
            &robots,
            at_once,
            take_limit,
            clock::now(),
        );
        self.core.set_layouts_ready(self.layout_plan.swap_ready);
    }

    /// Tells each robot in the rollout the current layout and, while it is one
    /// of those fetching, the reserved one; again at the resend pace until it
    /// holds them, and stands [`LAYOUT_NOT_TAKEN_CODE`] on one that goes the
    /// rollout's wait without. The current layout counts once switched
    /// on, the reserved one once ready. Not waited on, like the handovers.
    /// See ADR-087 D4.
    ///
    /// Decides the rollout again first: a swap this tick came after the first
    /// decision, and the robots must be told the new layout under a later
    /// generation than the one that told them to fetch it, or they leave it.
    fn send_layouts(&mut self) {
        self.hold_swap_for_layouts();
        let registered: HashSet<Uuid> = self.handles.iter().map(|h| h.robot_id).collect();
        let mut verdicts: Vec<(Uuid, bool)> = self
            .layout_syncs
            .retain(&registered)
            .into_iter()
            .map(|robot| (robot, false))
            .collect();
        if let Some(current) = self.core.layout().cloned() {
            let reserved = self.core.reserved_layout().cloned();
            let notices = self.bundles.notices();
            let now = clock::now();
            for robot in self.robot_layouts() {
                let next = reserved
                    .as_ref()
                    .filter(|_| self.layout_plan.fetching.contains(&robot.robot));
                let want = format!("{}|{}", current.hash, next.map_or("", |n| n.hash.as_str()));
                let on = robot
                    .active
                    .as_ref()
                    .is_some_and(|a| a.map == current.map && a.hash == current.hash);
                let held = if on && next.is_none_or(|n| robot.holds(n)) {
                    want.clone()
                } else {
                    String::new()
                };
                let due = self.layout_syncs.due(robot.robot, Some(&held), &want, now);
                verdicts.push((robot.robot, due.undelivered));
                if !due.send {
                    continue;
                }
                let Some(handle) = self.handles.iter().find(|h| h.robot_id == robot.robot) else {
                    continue;
                };
                let sync = probe_fleet_interface::SyncRobot {
                    robot_id: robot.robot,
                    hash: want,
                    scope: probe_fleet_interface::SyncScope::Layout {
                        current: notices.current.clone(),
                        next: next.and(notices.next.clone()),
                    },
                    fleet_epoch: self.fleet_epoch.clone(),
                    generation: self.layout_plan.generation,
                };
                if let Err(e) = handle.command_tx.try_send(Command::Sync(Box::new(sync))) {
                    tracing::warn!(robot = %robot.robot, error = %e, "layout not handed to the robot's actor; sent again later");
                }
            }
        }
        for (robot, undelivered) in verdicts {
            let text = undelivered.then(|| {
                (
                    "the robot has not taken the layout the fleet tells it — it gets no new \
                     work until it holds it; check its connection and the fleet's bundle listener"
                        .to_owned(),
                    std::collections::BTreeMap::new(),
                )
            });
            self.core.stand_robot_alarm(
                LAYOUT_NOT_TAKEN_CODE,
                robot,
                probe_alarm::AlarmGrade::Warning,
                text,
            );
        }
    }

    /// Stands [`FIELD_REACH_BEYOND_MARGIN_CODE`] on each robot that reports its
    /// forward fields reaching past the front margin its footprint gives the
    /// interference table, and lets it down where they do not. A robot that
    /// does not report the reach, or that no roster gives a footprint, stands
    /// nothing: the table reads it by nothing the robot can contradict.
    ///
    /// Judged only once the robot has taken its handover and reports holding
    /// the settings the fleet sends it: the reach follows the deceleration the
    /// site tuned, and until then the robot works it out by its hardware's,
    /// which would stand the alarm for a moment on every start.
    ///
    /// Both sides are whole millimetres, the robot's rounded up, so a reach
    /// equal to the margin stands nothing.
    fn judge_field_reach(&mut self) {
        let verdicts: Vec<(Uuid, Option<(f64, f64)>)> = self
            .handles
            .iter()
            .map(|handle| {
                let report = handle.latest_report();
                let handover = &report.snapshot.handover;
                let want =
                    handed_settings(&self.declared_settings, handle.robot_id, &report.snapshot)
                        .hash();
                let settled = handover.handed_over()
                    && handover.report.robot_settings_hash.as_deref() == Some(want.as_str());
                let reach = report.snapshot.field_stand_reach_m.filter(|_| settled);
                let margin = self
                    .declared_footprints
                    .get(&handle.robot_id)
                    .map(|footprint| footprint.field_front_margin_m);
                let beyond = reach
                    .zip(margin)
                    .filter(|(reach, margin)| *reach > margin + 1e-6);
                (handle.robot_id, beyond)
            })
            .collect();
        for (robot, beyond) in verdicts {
            let text = beyond.map(|(reach, margin)| {
                let mm = |m: f64| format!("{:.0}", m * 1000.0);
                (
                    format!(
                        "the robot's forward fields reach {} mm past where it comes to rest, \
                         beyond the {} mm front margin the fleet reads it by — a robot let \
                         stand next to it may be inside them; it keeps its work. Raise the \
                         model's front margin or lower its stopping deceleration",
                        mm(reach),
                        mm(margin)
                    ),
                    std::collections::BTreeMap::from([
                        ("reach_mm".to_owned(), mm(reach)),
                        ("margin_mm".to_owned(), mm(margin)),
                    ]),
                )
            });
            self.core.stand_robot_alarm(
                FIELD_REACH_BEYOND_MARGIN_CODE,
                robot,
                probe_alarm::AlarmGrade::Caution,
                text,
            );
        }
    }

    async fn reset_breaker(&mut self, robot: Uuid) {
        self.tell_actor(robot, [Command::ResetBreaker]).await;
    }

    /// Gives `robot`'s actor all of `commands`, or none where it does not take them in time.
    /// Returns whether it took them.
    async fn tell_actor<const N: usize>(&mut self, robot: Uuid, commands: [Command; N]) -> bool {
        let mut handles = self.handles.iter();
        let Some(handle) = handles.find(|h| h.robot_id == robot) else {
            return false;
        };
        let places = handle.command_tx.reserve_many(N);
        let Ok(Ok(places)) = tokio::time::timeout(INTERRUPT_SEND_TIMEOUT, places).await else {
            tracing::warn!(%robot, "the robot is not released: its actor did not take the command");
            return false;
        };
        for (place, command) in places.zip(commands) {
            place.send(command);
        }
        true
    }

    /// A person releases `robot`'s tripped circuit breaker, having seen to why
    /// its work kept failing: it is offered work again from the next tick, and
    /// its breaker alarm comes down. Returns what held it.
    ///
    /// The same word lets go of what else the fleet holds the robot back for until a person
    /// has seen to it: that its place is not believed (see
    /// [`crate::fleet_core::POSITION_IMPLAUSIBLE_CODE`]), and that it moved with no order (see
    /// [`FleetCore::let_stray_go`]).
    ///
    /// # Errors
    /// [`ReleaseBreakerError::UnknownRobot`] for a robot this fleet does not
    /// hold, [`ReleaseBreakerError::NotTripped`] for one that none of
    /// these holds back, and [`ReleaseBreakerError::NotTaken`] where its actor does not
    /// take the release: it is held as before then, and so is the core.
    pub async fn release_breaker(&mut self, robot: Uuid) -> Result<Released, ReleaseBreakerError> {
        let mut handles = self.handles.iter();
        let handle = handles.find(|h| h.robot_id == robot);
        let report = handle
            .ok_or(ReleaseBreakerError::UnknownRobot)?
            .latest_report();
        let failures = report.consecutive_failures;
        let doubt = report.snapshot.placing.doubt.as_ref();
        let distrusted = self.core.is_doubted(robot) || doubt.is_some_and(|doubt| doubt.lasting);
        let held_for: Vec<&'static str> = [
            (failures >= self.threshold, "breaker"),
            (distrusted, "place_doubted"),
            (self.core.is_stray(robot), "uncommanded"),
        ]
        .into_iter()
        .filter_map(|(holds, why)| holds.then_some(why))
        .collect();
        if held_for.is_empty() {
            return Err(ReleaseBreakerError::NotTripped);
        }
        let took = if distrusted {
            let both = [Command::TrustPlace, Command::ResetBreaker];
            self.tell_actor(robot, both).await
        } else {
            self.tell_actor(robot, [Command::ResetBreaker]).await
        };
        if !took {
            return Err(ReleaseBreakerError::NotTaken);
        }
        self.core.released_by_person(robot);
        Ok(Released { failures, held_for })
    }

    /// Sends `robot` the place `(x, y, theta)` a person says it stands at, on the map of the
    /// layout in force, and returns the request's id. It takes the place of the one before.
    /// [`Self::pose_request_of`] says what becomes of it, at once where the robot
    /// [cannot be sent one](RobotSnapshot::pose_blocked).
    ///
    /// # Errors
    /// [`SendPoseError`]; nothing is sent or noted then.
    pub fn send_pose(
        &mut self,
        robot: Uuid,
        place: (f64, f64, f64),
        by: crate::fleet_core::PoseSender,
    ) -> Result<Uuid, SendPoseError> {
        let mut handles = self.handles.iter();
        let handle = handles.find(|h| h.robot_id == robot);
        let handle = handle.ok_or(SendPoseError::UnknownRobot)?;
        let layout = self.core.layout().ok_or(SendPoseError::NoLayout)?;
        let (x, y, theta) = place;
        let map = layout.map.clone();
        let blocked = handle.latest_report().snapshot.pose_blocked();
        let request = self.core.note_pose_sent(robot, place, by, blocked);
        let order = blocked.is_none().then(|| PoseOrder {
            request,
            given: probe_fleet_interface::PoseGiven { x, y, theta, map },
            until: clock::now() + POSE_ANSWER_WITHIN,
        });
        handle.pose_tx.send_replace(order);
        Ok(request)
    }

    /// See [`FleetCore::pose_request_of`].
    #[must_use]
    pub fn pose_request_of(&self, robot: Uuid) -> Option<&crate::fleet_core::PoseRequest> {
        self.core.pose_request_of(robot)
    }

    /// [`Self::reset_breaker`] for a caller that cannot wait: a full command
    /// queue leaves the breaker as it is and says so.
    fn clear_breaker_now(&self, robot: Uuid) {
        self.tell_breaker(robot, Command::ResetBreaker);
    }

    /// Gives `robot`'s actor `command` for its breaker, unless its queue is full.
    fn tell_breaker(&self, robot: Uuid, command: Command) {
        let Some(handle) = self.handles.iter().find(|h| h.robot_id == robot) else {
            return;
        };
        if handle.command_tx.try_send(command).is_err() {
            tracing::warn!(%robot, "circuit breaker not cleared: the robot's actor did not take the command");
        }
    }

    /// Stop for solution `owner`: take nothing new, end or hold
    /// what has not started, let what runs finish — or, `immediate`, cancel
    /// everything and stop every robot at once. Asking again reports where the
    /// stop stands; an immediate request escalates a graceful one.
    ///
    /// Only the solution the fleet serves stops the fleet. Any other — one a
    /// later start superseded, or a stale ask for one already let go — has
    /// its roster withdrawn and is let go at once.
    ///
    /// `by` is the person who asked, where the solution says who.
    pub async fn stop_for_solution(
        &mut self,
        owner: &str,
        immediate: bool,
        by: Option<Person>,
    ) -> StopOutcome {
        self.sessions.stop(owner);
        if !self.serves(owner) {
            return self.let_go(owner);
        }
        let fresh = self.stop.is_none();
        if fresh || immediate {
            let pairs = self.core.begin_stop(immediate);
            self.deliver_cancels(pairs).await;
            if immediate {
                // The fastest safe state: the same broadcast as a fleet E-stop,
                // and held the same way.
                let cause = LatchCause::ImmediateStop {
                    solution: owner.to_owned(),
                };
                let by = by.map_or_else(StoppedBy::unknown, Into::into);
                self.estop_latch.stop(StopScope::Fleet, cause, by);
                let _ = self.estop_tx.send(Interrupt::EmergencyStop);
            }
        }
        if fresh {
            self.stop = Some(ServiceStop::Draining {
                owner: owner.to_owned(),
            });
        }
        self.settle_stop();
        self.stop_outcome()
    }

    /// Whether a new solution may start: not while the previous one is still
    /// stopping.
    ///
    /// # Errors
    /// While a stop is draining.
    pub fn ready_for_service(&self) -> Result<(), String> {
        if let Some(ServiceStop::Draining { owner }) = &self.stop {
            return Err(format!("solution {owner} is still stopping"));
        }
        Ok(())
    }

    /// Open a service session for `owner` (ADR-084), closing the one before.
    /// Taken on the same terms as a start.
    ///
    /// # Errors
    /// While a stop is draining.
    pub fn open_session(&mut self, owner: &str) -> Result<Uuid, String> {
        self.ready_for_service()?;
        Ok(self.sessions.open(owner))
    }

    /// Whether a request of `owner` in session `id` may act under `gate`.
    ///
    /// # Errors
    /// The refusal, led by its token (`stale_session`, `session_not_ready`).
    pub fn admit_session(
        &self,
        id: Uuid,
        owner: &str,
        gate: crate::service_session::Gate,
    ) -> Result<(), String> {
        self.sessions.admit(id, owner, gate)
    }

    /// The solution the current service session serves.
    #[must_use]
    pub fn session_owner(&self) -> Option<&str> {
        self.sessions.owner()
    }

    /// Let go `owner`, a solution the current session does not serve, whose
    /// late stop names an earlier session: its roster is withdrawn and the
    /// current service is left alone.
    pub fn let_go_previous(&mut self, owner: &str) -> StopOutcome {
        self.let_go(owner)
    }

    /// Session `id`'s `InitFleet` has finished: its syncs are taken from here.
    pub fn mark_session_ready(&mut self, id: Uuid) {
        self.sessions.mark_ready(id);
    }

    /// Whether this is session `id`'s first live layer; see
    /// [`Sessions::claim_first_layer`](crate::service_session::Sessions::claim_first_layer).
    pub fn claim_first_layer(&mut self, id: Uuid) -> bool {
        self.sessions.claim_first_layer(id)
    }

    /// Serve `owner`: the starting solution's world and master data are in
    /// place, so orders are taken and held work runs. A robot its roster does not name, as
    /// one taken off while the fleet was down, is not waited for if it is not heard.
    ///
    /// # Errors
    /// While a stop is draining.
    pub fn begin_service(&mut self, owner: &str) -> Result<(), String> {
        self.ready_for_service()?;
        self.stop = None;
        self.serving = Some(owner.to_owned());
        self.core.note_served(owner);
        self.judge_by_declared_payloads();
        self.let_go_unlisted();
        self.core.resume_service();
        self.end_handover();
        Ok(())
    }

    /// Wait for the solution's handover before taking orders or assigning work.
    /// A `boot_world` is held, not installed: past `deadline` the fleet installs
    /// it and goes on with it, and a handover in time drops it. One without
    /// raises an alarm for why it still waits (see [`HandoverWaitReason`]) and
    /// keeps waiting — it has nothing to
    /// serve with. So does one that restored unfinished orders: they belong to
    /// the solution that has not handed over, and a boot world that lacks their
    /// places would cancel them for being late. Call before
    /// [`restore`](Self::restore).
    pub fn await_handover(&mut self, deadline: Duration, boot_world: Option<WorldInstall>) {
        self.core.await_handover();
        self.handover = Some(HandoverWait {
            since: clock::now(),
            deadline,
            boot_world,
            overdue: false,
            reason: None,
        });
    }

    /// Solution's last answer leaves the handover waiting, for `reason` (`None`
    /// when it did not say why). Past the deadline the standing alarm moves to
    /// the new reason's code. A fleet no longer waiting ignores it.
    pub fn handover_waiting(&mut self, reason: Option<HandoverWaitReason>) {
        let Some(wait) = &mut self.handover else {
            return;
        };
        if wait.reason == reason {
            return;
        }
        let was = std::mem::replace(&mut wait.reason, reason);
        if !wait.overdue {
            return;
        }
        let (code, message, params) = waiting_alarm(wait.reason.as_ref(), wait.deadline.as_secs());
        let was = waiting_alarm_code(was.as_ref());
        if was != code {
            self.core.stand_fleet_alarm(was, None);
        }
        tracing::warn!("{message}");
        self.core.stand_fleet_alarm(code, Some((message, params)));
    }

    /// Solution has no solution running for this fleet: stand released until
    /// one starts, taking orders only to say so (`FleetNotReady`). A boot world
    /// held for the deadline goes in now, as no handover will bring another,
    /// unless restored orders wait for their solution's world. A fleet no
    /// longer waiting (it went on with its boot world) is left as it is.
    pub fn no_handover(&mut self) {
        let restored = self.active_mission_count() > 0;
        let Some(wait) = &mut self.handover else {
            return;
        };
        let boot = wait.boot_world.take();
        tracing::info!("no solution runs for this fleet: it stands released until one starts");
        if restored && boot.is_some() {
            tracing::warn!("restored orders wait for their solution: the boot world stays out");
        } else if let Some(boot) = boot {
            let outcome = self.install_world(boot);
            tracing::info!(?outcome, "the boot world is in");
        }
        self.stop = Some(ServiceStop::Released);
        self.end_handover();
    }

    fn end_handover(&mut self) {
        if let Some(wait) = self.handover.take()
            && wait.overdue
        {
            tracing::info!(
                waited_s = clock::since(wait.since).as_secs(),
                "the handover came in after its deadline"
            );
            self.core
                .stand_fleet_alarm(waiting_alarm_code(wait.reason.as_ref()), None);
        }
        self.core.end_handover();
    }

    /// The boot sequence's watches: a failover to raise once this run serves,
    /// and the handover deadline.
    fn watch_boot(&mut self) {
        #[cfg(feature = "serve")]
        self.raise_failover_once_served();
        let restored = self.active_mission_count() > 0;
        let Some(wait) = &mut self.handover else {
            return;
        };
        if wait.overdue || clock::since(wait.since) < wait.deadline {
            return;
        }
        let secs = wait.deadline.as_secs();
        if restored && wait.boot_world.take().is_some() {
            tracing::warn!(
                "no handover within {secs} s, but restored orders wait for their solution: the boot world stays out"
            );
        } else if let Some(boot) = wait.boot_world.take() {
            tracing::warn!("no handover within {secs} s: going on with the boot world");
            let outcome = self.install_world(boot);
            tracing::info!(?outcome, "the boot world is in");
            self.end_handover();
            return;
        }
        wait.overdue = true;
        let (code, message, params) = waiting_alarm(wait.reason.as_ref(), secs);
        tracing::warn!("{message}");
        self.core.stand_fleet_alarm(code, Some((message, params)));
    }

    /// Raise `failover` once this run serves: after the handover and the
    /// robots' reclaim, when the orders no robot reclaimed are known.
    #[cfg(feature = "serve")]
    pub fn expect_failover(&mut self, failover: crate::ledger::Failover) {
        self.failover = Some(failover);
    }

    #[cfg(feature = "serve")]
    fn raise_failover_once_served(&mut self) {
        if self.failover.is_none() || self.run_state().phase != crate::wire::BootPhase::Serving {
            return;
        }
        let Some(failover) = self.failover.take() else {
            return;
        };
        let outcome = self.core.reclaim_outcome();
        let (code, message, params) = failover.alarm(outcome.held, outcome.failed);
        tracing::warn!("{message}");
        self.core.note_fleet_event(code, message, params);
    }

    /// Where this run stands in its boot sequence.
    #[must_use]
    pub fn run_state(&self) -> RunState {
        let phase = if self.closing {
            crate::wire::BootPhase::Stopping
        } else if self.core.awaiting_handover() {
            crate::wire::BootPhase::AwaitingHandover
        } else if self.core.reclaiming() {
            crate::wire::BootPhase::Reclaiming
        } else {
            crate::wire::BootPhase::Serving
        };
        let blockers = self.core.swap_blockers();
        RunState {
            phase,
            serving_solution: self.serving.clone(),
            handover_overdue: self.handover.as_ref().is_some_and(|w| w.overdue),
            stop_state: self.stop.as_ref().map(ServiceStop::name),
            world_hash: self.world_hash.clone(),
            under_way: blockers.missions.len() + blockers.parking.len(),
            charging: blockers.charging.len(),
            active_alarms: self.active_alarms().count(),
            active_alarms_by_grade: crate::wire::alarms_by_grade(self.active_alarms()),
            ledger_stalled: self.ledger_stalled,
            estop_latched: self.estop_latch.state().fleet_stopped(),
            estop_latch_unread: self.estop_latch.is_unread(),
            applied_policy: self
                .applied_policy
                .as_ref()
                .map(|applied| applied.source.clone()),
        }
    }

    /// Quarantine the orders the runs before kept dying with, and tell the robots
    /// at work on them to stop; returns how many missions it held.
    pub async fn quarantine_orders(&mut self, orders: &[Uuid]) -> usize {
        let mut held = 0;
        let mut stops = Vec::new();
        for order in orders {
            let (missions, told) = self.core.quarantine_order(*order);
            held += missions;
            stops.extend(told);
        }
        self.deliver_cancels(stops).await;
        held
    }

    /// Enter the shutdown sequence: orders are refused and nothing
    /// new is assigned from here on.
    pub fn begin_closing(&mut self) {
        self.closing = true;
        self.core.forget_held_for_ledger();
    }

    /// Whether a stop from `owner` is a stop of the fleet. Before any solution
    /// has started since boot, the fleet serves whoever asks.
    fn serves(&self, owner: &str) -> bool {
        match &self.stop {
            Some(ServiceStop::Draining { owner: stopping }) => stopping == owner,
            Some(ServiceStop::Released) => false,
            None => self.serving.as_deref().is_none_or(|s| s == owner),
        }
    }

    /// Let go a solution the fleet does not serve: withdraw its roster, leave
    /// the work alone.
    fn let_go(&mut self, owner: &str) -> StopOutcome {
        let declared = self.catalogs.remove(owner).is_some();
        if self.rosters.contains_key(owner) {
            self.apply_robot_roster(owner, Vec::new(), None);
            tracing::info!(solution = %owner, "a solution the fleet does not serve stopped: its roster is withdrawn");
        } else if declared {
            self.rebuild_settings();
        }
        StopOutcome {
            released: true,
            blocking_missions: Vec::new(),
        }
    }

    fn stop_outcome(&self) -> StopOutcome {
        StopOutcome {
            released: self.stop == Some(ServiceStop::Released),
            blocking_missions: self.core.swap_blockers().missions,
        }
    }

    /// Once a draining stop has nothing left running, withdraw the solution's
    /// roster (the robots stay registered) and tell Solution.
    fn settle_stop(&mut self) {
        let Some(ServiceStop::Draining { owner }) = self.stop.clone() else {
            return;
        };
        if !self.core.stop_drained() {
            return;
        }
        self.catalogs.remove(&owner);
        self.apply_robot_roster(&owner, Vec::new(), None);
        self.stop = Some(ServiceStop::Released);
        self.serving = None;
        tracing::info!(solution = %owner, "the fleet let the solution go");
        if let Some(tx) = &self.signal_tx {
            let _ = tx.send(FleetSignal::Released { solution_id: owner });
        }
    }

    async fn deliver_cancels(&mut self, pairs: Vec<(Uuid, Uuid)>) {
        let sends: Vec<_> = pairs
            .into_iter()
            .filter_map(|(robot, task)| {
                self.handles
                    .iter()
                    .find(|h| h.robot_id == robot)
                    .map(|h| (robot, h.command_tx.clone(), task))
            })
            .collect();
        for (robot, command_tx, task) in sends {
            send_cancel(robot, &command_tx, task).await;
        }
    }

    /// How far an idle robot may be moved before a reserved swap, as the host set
    /// it. See
    /// [`FleetCore::set_park_limit_m`](crate::fleet_core::FleetCore::set_park_limit_m).
    /// One saved from the console replaces it.
    pub fn set_park_limit_m(&mut self, limit_m: f64) {
        self.network_config.set_host_park_limit(limit_m);
        self.apply_live_limits();
    }

    /// How a robot of each drive grade spends time on a route. See
    /// [`FleetCore::set_drive_times`](crate::fleet_core::FleetCore::set_drive_times).
    pub fn set_drive_times(&mut self, times: crate::fleet_core::GradeTimes) {
        self.core.set_drive_times(times);
    }

    /// What each thing in the way of a route adds to it. See
    /// [`FleetCore::set_busy_weights`](crate::fleet_core::FleetCore::set_busy_weights).
    pub fn set_busy_weights(&mut self, weights: crate::fleet_core::BusyWeights) {
        self.core.set_busy_weights(weights);
    }

    /// How far a robot may stand from the route network, as the host set it. See
    /// [`FleetCore::set_off_graph_tolerance`](crate::fleet_core::FleetCore::set_off_graph_tolerance).
    /// A value saved from the console replaces its own.
    pub fn set_off_graph_tolerance(&mut self, default_m: f64, factor: f64) {
        self.network_config.set_host_off_graph(default_m, factor);
        self.apply_live_limits();
    }

    /// The claim window this run starts with (see
    /// [`FleetCore::set_claim_window_ms`](crate::fleet_core::FleetCore::set_claim_window_ms)).
    /// One saved from the console replaces it for the waits after a restart.
    pub fn set_claim_window_ms(&mut self, window_ms: u64) {
        self.comms.set_restart_claim_ms(window_ms);
        self.core.set_claim_window_ms(window_ms);
    }

    /// Size the live-order intake guard as the host set it. Without it the guard
    /// follows the robots registered; a choice saved from the console replaces
    /// either.
    pub fn set_max_live_orders(&mut self, limit: usize) {
        self.intake_config
            .set_host(u64::try_from(limit).unwrap_or(u64::MAX));
        self.apply_live_limits();
    }

    /// Set the energy-policy `SoC` thresholds (charge at/below `low_soc`, stop at
    /// `target_soc`).
    #[must_use]
    pub fn with_energy_policy(mut self, low_soc: f64, target_soc: f64) -> Self {
        self.core.set_energy_policy(low_soc, target_soc);
        self
    }

    /// Snapshot of every registered charger (id + readout) — for status/fanout.
    #[must_use]
    pub fn charger_readouts(
        &self,
    ) -> Vec<(probe_charger::ChargerId, probe_charger::ChargerReadout)> {
        self.core.charger_readouts()
    }

    /// What a robot with a roster declaration may exercise: the declaration,
    /// plus the channel fidelity the adapter carrying the robot reports.
    /// Fidelity is the (robot, adapter) pair's, not the model's, so a
    /// declaration that names none does not take it away; the fleet's watch
    /// on lost work and its recovery key on it. See ADR-052.
    ///
    /// The channel limit cuts what the declaration claims, never what the
    /// adapter reports: a conduit adapter reports full fidelity without
    /// naming the channel, and a declaration that does not name it either
    /// would otherwise strip that fidelity, leaving the robot's word that it
    /// holds nothing unread.
    fn declared_on_channel(declared: &Capabilities, reported: &Capabilities) -> Capabilities {
        let fidelity: Vec<&str> = reported
            .entries
            .iter()
            .map(probe_fleet_interface::CapabilityId::as_str)
            .filter(|id| {
                capability::definition(id)
                    .is_some_and(|def| def.grain == capability::Grain::Fidelity)
            })
            .collect();
        let mut caps = declared.clone();
        for &id in &fidelity {
            caps.add(id);
        }
        let mut caps = capability::within_channel(caps);
        for id in fidelity {
            caps.add(id);
        }
        caps
    }

    /// Register a robot, spawning its Actor task. Returns the robot id.
    ///
    /// An id already registered keeps its actor: the new session is dropped.
    pub fn register_robot(&mut self, mut session: RobotSession) -> Uuid {
        let robot_id = session.robot_id();
        session.was_on(self.core.known_of(robot_id), self.core.new_place_after());
        self.tell_map();
        let map_rx = self.map_tx.subscribe();
        session.set_map(map_rx.borrow().clone());
        if self.handles.iter().any(|h| h.robot_id == robot_id) {
            tracing::warn!(%robot_id, "robot is already registered — the second session is dropped");
            return robot_id;
        }
        // The name a session brings is not taken when a roster gave it to
        // another robot.
        let serial_number = self.declared_names.get(&robot_id).cloned().or_else(|| {
            session
                .serial_number()
                .filter(|own| !self.declared_names.values().any(|given| given == own))
                .map(str::to_string)
        });
        let reported_capabilities = session.capabilities().clone();
        let capabilities = self.declared_capabilities.get(&robot_id).map_or_else(
            || reported_capabilities.clone(),
            |declared| Self::declared_on_channel(declared, &reported_capabilities),
        );
        let initial = RobotReport {
            snapshot: session.snapshot().clone(),
            consecutive_failures: session.consecutive_failures(),
            heard_at: session.last_heard(),
            link: session.link_marks(),
            settings: session.settings_report(),
            release: estop::Released::default(),
        };
        self.estop_latch.add_robot(robot_id);
        let (report_tx, report_rx) = watch::channel(initial);
        let (command_tx, command_rx) = mpsc::channel(COMMAND_BUFFER);
        let (way_tx, way_rx) = watch::channel(Vec::new());
        let (pose_tx, pose_rx) = watch::channel(None);
        let traffic_queued = TrafficQueued::default();

        let actor = RobotActor {
            session,
            sent: Vec::new(),
            report_tx,
            events_tx: self.events_tx.clone(),
            undelivered_tx: self.undelivered_tx.clone(),
            safety_tx: self.safety_tx.clone(),
            counters_tx: self.counters_tx.clone(),
            link_drops_tx: self.link_drops_tx.clone(),
            signal_notes_tx: self.signal_notes_tx.clone(),
            signal_lost: Arc::clone(&self.signal_lost),
            command_rx,
            way_rx,
            map_rx,
            pose_rx,
            pose: None,
            pose_answers_tx: self.pose_answers_tx.clone(),
            traffic_queued: Arc::clone(&traffic_queued),
            counters_waiting: Arc::default(),
            estop_rx: self.estop_tx.subscribe(),
            poll_dt_ms: self.poll_dt_ms,
            comms: Arc::clone(&self.comms),
            panics: 0,
            last_fault: RobotFaultState::None,
            latch: Arc::clone(&self.estop_latch),
            latch_sent: None,
            latch_stop: 0,
            latch_stopping: false,
            latch_changed: self.estop_latch.subscribe(),
            release: estop::Release::default(),
        };
        let join = tokio::spawn(actor.run());

        self.handles.push(RobotActorHandle {
            robot_id,
            serial_number,
            capabilities,
            reported_capabilities,
            report_rx,
            command_tx,
            way_tx,
            pose_tx,
            way_told: Vec::new(),
            traffic_queued,
            join,
            comms: Arc::clone(&self.comms),
        });
        self.apply_live_limits();
        robot_id
    }

    /// The live offline threshold every Actor reads; the REST surface writes it.
    #[must_use]
    pub fn comms(&self) -> Arc<CommsConfig> {
        Arc::clone(&self.comms)
    }

    /// The fleet's emergency stop latch, which the REST surface releases.
    #[must_use]
    pub fn estop_latch(&self) -> Arc<EstopLatch> {
        Arc::clone(&self.estop_latch)
    }

    /// Times the fleet loop's phases, the core's included, into `times` from
    /// now on.
    pub fn set_tick_times(&mut self, times: Arc<TickTimes>) {
        self.core.set_tick_times(Arc::clone(&times));
        self.tick_times = Some(times);
    }

    /// Where the fleet loop's phases are timed, if anywhere.
    #[must_use]
    pub fn tick_times(&self) -> Option<Arc<TickTimes>> {
        self.tick_times.clone()
    }

    /// The live software-update time limit every tick applies; the REST surface
    /// writes it.
    #[must_use]
    pub fn sw_update_config(&self) -> Arc<crate::sw_update_config::SwUpdateConfig> {
        Arc::clone(&self.sw_update)
    }

    /// The live drive-stall limit every tick applies; the REST surface writes it.
    #[must_use]
    pub fn drive_stall_config(&self) -> Arc<crate::drive_stall_config::DriveStallConfig> {
        Arc::clone(&self.drive_stall)
    }

    /// The live clock thresholds every tick applies; the REST surface writes
    /// them.
    #[must_use]
    pub fn clock_tolerance_config(
        &self,
    ) -> Arc<crate::clock_tolerance_config::ClockToleranceConfig> {
        Arc::clone(&self.clock_tolerance)
    }

    /// The live-order guard every tick applies; the REST surface writes it.
    #[must_use]
    pub fn intake_config(&self) -> Arc<IntakeConfig> {
        Arc::clone(&self.intake_config)
    }

    /// The live network limits every tick applies; the REST surface writes them.
    #[must_use]
    pub fn network_config(&self) -> Arc<NetworkConfig> {
        Arc::clone(&self.network_config)
    }

    /// How long the order ledger keeps a finished order; the REST surface writes
    /// it, and the ledger given it reads it.
    #[must_use]
    pub fn order_retention_config(&self) -> Arc<OrderRetentionConfig> {
        Arc::clone(&self.order_retention)
    }

    /// The live layout rollout every tick applies; the REST surface writes it.
    #[must_use]
    pub fn layout_rollout_config(&self) -> Arc<LayoutRolloutConfig> {
        Arc::clone(&self.layout_rollout_config)
    }

    /// The bundles robots fetch, kept by every tick; the bundle listener serves
    /// them and names its base URL here.
    #[must_use]
    pub fn bundle_shelf(&self) -> Arc<BundleShelf> {
        Arc::clone(&self.bundles)
    }

    /// Number of registered robots.
    #[must_use]
    pub fn robot_count(&self) -> usize {
        self.handles.len()
    }

    /// The latest digital-twin snapshot of every robot (for status / fanout).
    #[must_use]
    pub fn robot_snapshots(&self) -> Vec<RobotSnapshot> {
        self.handles
            .iter()
            .map(|h| h.latest_report().snapshot)
            .collect()
    }

    /// The controller each of `robots` is connected with now; a robot the fleet
    /// does not hold, does not hear, or whose boot has not announced is left
    /// out. See ADR-091.
    #[must_use]
    pub fn counters_links(&self, robots: &[Uuid]) -> Vec<CountersLink> {
        use probe_fleet_interface::handover::features;
        self.handles
            .iter()
            .filter(|h| robots.contains(&h.robot_id))
            .filter_map(|h| {
                let snapshot = h.latest_report().snapshot;
                if snapshot.silent || !snapshot.reported {
                    return None;
                }
                let announce = current_announce(&snapshot)?;
                Some(CountersLink {
                    robot: h.robot_id,
                    chain_id: announce.counters_chain_id.clone(),
                    host_id: announce.host_id.clone(),
                    restore_target: announce.carries(features::COUNTERS_RESTORE_TARGET),
                })
            })
            .collect()
    }

    /// Asks `robot` `command` on its lifetime counters; the answer goes to
    /// `reply`, without the fleet's loop waiting for it. A robot the fleet does
    /// not hold or does not hear is answered at once as not connected, and one
    /// whose boot did not name the command as not carrying it, without being
    /// asked. See ADR-091.
    pub fn counters_command(
        &self,
        robot: Uuid,
        command: probe_fleet_interface::CountersCommand,
        reply: oneshot::Sender<CountersReply>,
    ) {
        use probe_fleet_interface::AdapterError;
        let Some(handle) = self.handles.iter().find(|h| h.robot_id == robot) else {
            let _ = reply.send(Err(AdapterError::NotConnected(
                "the fleet holds no such robot".to_owned(),
            )));
            return;
        };
        if let Some(refusal) = counters_refusal(&handle.latest_report().snapshot, command.feature())
        {
            let _ = reply.send(refusal);
            return;
        }
        if let Err(full) = handle
            .command_tx
            .try_send(Command::Counters { command, reply })
            && let Command::Counters { reply, .. } = full.into_inner()
        {
            let _ = reply.send(Err(AdapterError::NotConnected(
                "the robot's actor did not take the command".to_owned(),
            )));
        }
    }

    /// The limits `robot` reports it drives by and the hardware ceiling it
    /// announced: `None` for a robot this fleet does not hold.
    #[must_use]
    pub fn drive_limits_of(&self, robot: Uuid) -> Option<DriveLimitsRead> {
        self.handles.iter().find(|h| h.robot_id == robot).map(|h| {
            let snapshot = h.latest_report().snapshot;
            DriveLimitsRead {
                hardware: snapshot
                    .handover
                    .announce
                    .as_ref()
                    .and_then(|announce| announce.hardware),
                reported: snapshot.drive_limits,
            }
        })
    }

    /// What the fleet hands `robot` of its model's settings and what the robot makes of
    /// them, as it last said: `None` for a robot this fleet does not hold. See ADR-088.
    #[must_use]
    pub fn robot_settings_of(
        &self,
        robot: Uuid,
    ) -> Option<crate::robot_settings::RobotSettingsLive> {
        let handle = self.handles.iter().find(|h| h.robot_id == robot)?;
        let report = handle.latest_report();
        let sent = self
            .settings_known()
            .then(|| handed_settings(&self.declared_settings, robot, &report.snapshot));
        // Of two rosters declaring the robot its settings are the later one's.
        let declared = self
            .rosters
            .values()
            .rev()
            .find(|roster| roster.declarations.contains_key(&robot))
            .and_then(|roster| roster.settings.get(&robot));
        Some(crate::robot_settings::RobotSettingsLive::read(
            robot,
            sent.as_ref(),
            declared.map_or(&[], |declared| &declared.refused),
            report.snapshot.handover.announce.as_ref(),
            report.settings.as_deref(),
        ))
    }

    /// Snapshots paired with the master-data serial each robot is called by.
    ///
    /// Kept separate from [`robot_snapshots`](Self::robot_snapshots) because the
    /// serial is master data, not reported state: folding it into the
    /// digital twin would let a stale adapter report overwrite it.
    #[must_use]
    pub fn robot_snapshots_with_serial(&self) -> Vec<(RobotSnapshot, Option<String>)> {
        self.handles
            .iter()
            .map(|h| {
                (
                    h.latest_report().snapshot,
                    h.serial_number().map(str::to_string),
                )
            })
            .collect()
    }

    /// The software-update hold the fleet keeps `robot` under, for the console.
    /// See [`FleetCore::update_hold_of`].
    #[must_use]
    pub fn update_hold_of(&self, robot: Uuid) -> Option<Uuid> {
        self.core.update_hold_of(robot)
    }

    /// Robots inside a fleet-managed charge cycle (any stage), for the console
    /// roster's charging group.
    #[must_use]
    pub fn charging_robots(&self) -> Vec<Uuid> {
        self.core.charging_robots()
    }

    /// Whether the fleet remembers a payload aboard `robot` between orders, for
    /// the console. See [`FleetCore::remembers_payload`].
    #[must_use]
    pub fn remembers_payload(&self, robot: Uuid) -> bool {
        self.core.remembers_payload(robot)
    }

    /// Whether one of the payloads `robot` carries is in no slot anyone knows, for the console.
    /// See [`FleetCore::remembers_in_no_slot`].
    #[must_use]
    pub fn remembers_in_no_slot(&self, robot: Uuid) -> bool {
        self.core.remembers_in_no_slot(robot)
    }

    /// The fleet's judgement of what a robot reports, for the console. See
    /// [`FleetCore::readiness_of`].
    #[must_use]
    pub fn readiness_of(&self, robot: Uuid) -> Option<&crate::readiness::Readiness> {
        self.core.readiness_of(robot)
    }

    /// Which move of its own the fleet holds for `robot`, for the console. See
    /// [`FleetCore::own_move_of`].
    #[must_use]
    pub fn own_move_of(&self, robot: Uuid) -> Option<&'static str> {
        self.core.own_move_of(robot)
    }

    /// Whether `robot` is stopped for having moved with no order, and waits for a person.
    /// See [`FleetCore::is_stray`].
    #[must_use]
    pub fn is_stopped_uncommanded(&self, robot: Uuid) -> bool {
        self.core.is_stray(robot)
    }

    /// Whether `robot`'s circuit breaker has tripped, by the same count and
    /// threshold the tick hands the core.
    #[must_use]
    pub fn breaker_tripped(&self, robot: Uuid) -> bool {
        self.handles
            .iter()
            .find(|h| h.robot_id == robot)
            .is_some_and(|h| h.latest_report().consecutive_failures >= self.threshold)
    }

    /// Whether each robot carries a payload now, for the console. See
    /// [`FleetCore::payloads_shown`].
    #[must_use]
    pub fn payloads_shown(
        &self,
        decks: &std::collections::HashMap<Uuid, Vec<crate::fleet_core::SlotAboard>>,
    ) -> std::collections::HashMap<Uuid, crate::payload_hold::PayloadJudgement> {
        self.core.payloads_shown(decks)
    }

    /// The planned node chain for a robot's in-flight routed task, for the fanout.
    #[must_use]
    pub fn route_of(&self, robot_id: Uuid) -> Option<&[String]> {
        self.core.route_of(robot_id)
    }

    /// The robot a task is pinned to while in flight — used for event attribution.
    #[must_use]
    pub fn robot_of_task(&self, task: Uuid) -> Option<Uuid> {
        self.core.robot_of_task(task)
    }

    /// The robot each charge station is working for, keyed by charger id.
    #[must_use]
    pub fn charger_occupants(&self) -> std::collections::HashMap<String, Uuid> {
        self.core.charger_occupants()
    }

    /// Zone occupancy/reservation states for the fanout.
    #[must_use]
    pub fn zone_states(&self, positions: &[(Uuid, f64, f64)]) -> Vec<crate::fleet_core::ZoneState> {
        self.core.zone_states(positions)
    }

    /// Active missions.
    #[must_use]
    pub fn missions(&self) -> &[Mission] {
        self.core.missions()
    }

    /// Orders the fleet is carrying, and finished ones not yet retired.
    #[must_use]
    pub fn orders(&self) -> &[crate::order_manager::OrderRecord] {
        self.core.orders()
    }

    /// See [`FleetCore::recent_orders`].
    pub fn recent_orders(&self) -> impl Iterator<Item = &crate::order_manager::OrderRecord> {
        self.core.recent_orders()
    }

    /// See [`FleetCore::live_payload_identity`].
    #[must_use]
    pub fn payload_identity(
        &self,
        record: &crate::order_manager::OrderRecord,
    ) -> Option<probe_host_interface::HostPayloadIdentity> {
        self.core.live_payload_identity(record)
    }

    /// See [`FleetCore::cancel_waits_for`].
    #[must_use]
    pub fn cancel_waits_for(
        &self,
        record: &crate::order_manager::OrderRecord,
    ) -> Option<crate::wire::CancelWaitsFor> {
        self.core.cancel_waits_for(record)
    }

    /// See [`FleetCore::given_again`].
    #[must_use]
    pub fn given_again(
        &self,
        record: &crate::order_manager::OrderRecord,
    ) -> Option<crate::wire::GivenAgain> {
        self.core.given_again(record.missions())
    }

    /// See [`FleetCore::retire_on_commit`].
    pub fn retire_on_commit(&mut self) {
        self.core.retire_on_commit();
    }

    /// Have the fleet loop keep `beat` for the lease holder.
    #[cfg(feature = "serve")]
    pub fn set_loop_beat(&mut self, beat: crate::lease::LoopBeat) {
        self.loop_beat = Some(beat);
    }

    /// The robots' link drops as they come, taken once by whoever keeps them
    /// for the dead-spot map. They go past the tick: nothing the fleet decides
    /// reads them. Dropping the receiver keeps none. See ADR-110.
    pub fn take_link_drops_rx(&mut self) -> Option<mpsc::Receiver<crate::link_drops::LinkDrop>> {
        self.link_drops_rx.take()
    }

    /// Takes what the robot actors note for the signal map: the notes, and how many
    /// found no room on the way. `None` after the first call.
    pub fn take_signal_notes_rx(&mut self) -> Option<(mpsc::Receiver<SignalNote>, Arc<AtomicU64>)> {
        let notes = self.signal_notes_rx.take()?;
        Some((notes, Arc::clone(&self.signal_lost)))
    }

    /// The robots' counter rows as they come, taken once by whoever keeps the
    /// fleet's copy. Rows go past the tick: nothing the fleet decides reads
    /// them. Dropping the receiver keeps no copy. See ADR-091.
    pub fn take_counters_rx(
        &mut self,
    ) -> Option<mpsc::Receiver<probe_fleet_interface::RobotCounters>> {
        self.counters_rx.take()
    }

    /// Where whoever keeps the counters publishes how many rows wait untaken,
    /// taken once; the tick reads it for the `fleet_counters_untaken` alarm.
    pub fn take_counters_backlog_tx(
        &mut self,
    ) -> Option<watch::Sender<crate::fleet_core::CountersBacklog>> {
        self.counters_backlog_tx.take()
    }

    /// The beat the fleet loop is to keep, taken once by the loop.
    #[cfg(feature = "serve")]
    pub fn take_loop_beat(&mut self) -> Option<crate::lease::LoopBeat> {
        self.loop_beat.take()
    }

    /// See [`FleetCore::retire_finished`].
    pub fn retire_finished(&mut self, committed: &[Uuid]) {
        self.core.retire_finished(committed);
    }

    /// Standing active alarms across the fleet (ADR-054) — the always-on alarm
    /// panel's source.
    pub fn active_alarms(&self) -> impl Iterator<Item = &probe_alarm::Alarm> {
        self.core.active_alarms()
    }

    /// The highest active alarm grade for one robot, if any (ADR-054) — the
    /// per-robot roster tint the fanout joins onto each `RobotLive`.
    #[must_use]
    pub fn robot_alarm_grade(&self, robot_id: Uuid) -> Option<probe_alarm::AlarmGrade> {
        self.core.robot_alarm_grade(robot_id)
    }

    /// The recorded event log.
    #[must_use]
    pub fn event_log(&self) -> &EventLog {
        self.core.event_log()
    }

    /// Record whether `sink` is taking writes. See
    /// [`FleetCore::judge_history_sink`](crate::fleet_core::FleetCore::judge_history_sink).
    pub fn judge_history_sink(&mut self, sink: crate::fleet_core::HistorySink, stalled: bool) {
        self.core.judge_history_sink(sink, stalled);
    }

    /// Take the events recorded since the last take. See
    /// [`FleetCore::take_events`](crate::fleet_core::FleetCore::take_events).
    pub fn take_events(&mut self) -> Vec<probe_event::ProbeEvent> {
        self.core.take_events()
    }

    /// The sim-clock playback rate (the loop paces wall-time by it).
    #[must_use]
    pub fn rate(&self) -> f64 {
        self.core.rate()
    }

    /// Whether the sim clock is paused (the loop freezes ticking).
    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.core.is_paused()
    }

    /// Set the sim-clock rate (e.g. 2.0 = twice real-time).
    ///
    /// # Errors
    /// Propagates [`probe_clock::ClockError`] for a non-positive rate.
    pub fn set_rate(&mut self, rate: f64) -> Result<(), probe_clock::ClockError> {
        self.core.set_rate(rate)
    }

    /// Pause / resume the sim clock.
    ///
    /// # Errors
    /// Propagates [`probe_clock::ClockError`] on an illegal transition.
    pub fn pause(&mut self) -> Result<(), probe_clock::ClockError> {
        self.core.pause()
    }

    /// Resume the sim clock.
    ///
    /// # Errors
    /// Propagates [`probe_clock::ClockError`] if not paused.
    pub fn resume(&mut self) -> Result<(), probe_clock::ClockError> {
        self.core.resume()
    }

    /// Safety events seen on the Fast Path so far (for the demo / tests).
    #[must_use]
    pub fn safety_events(&self) -> Vec<SafetyEvent> {
        self.safety_log
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Send an interrupt to a robot's Actor (operator pause / cancel / estop →
    /// Fast Path, ADR-015 §10). Returns whether the command was delivered to the
    /// Actor; the actual outcome arrives later as a task event.
    pub async fn interrupt_robot(&self, robot_id: Uuid, interrupt: Interrupt) -> bool {
        let command_tx = self
            .handles
            .iter()
            .find(|h| h.robot_id == robot_id)
            .map(|h| h.command_tx.clone());
        match command_tx {
            Some(tx) => tx
                .send_timeout(Command::Interrupt(interrupt), INTERRUPT_SEND_TIMEOUT)
                .await
                .is_ok(),
            None => false,
        }
    }

    /// Accept and start a mission.
    ///
    /// # Errors
    /// Returns the domain error if the mission cannot transition to `Running`.
    pub fn submit_mission(&mut self, mission: Mission) -> Result<(), crate::FleetDomainError> {
        self.core.submit_mission(mission)
    }

    /// Accept an upstream order, converting it to missions.
    ///
    /// # Errors
    /// Propagates the domain error if conversion or mission start fails.
    pub fn submit_order(
        &mut self,
        order: crate::order::Order,
        external_id: impl Into<String>,
    ) -> Result<Vec<crate::ids::MissionId>, crate::FleetDomainError> {
        self.core.submit_order(order, external_id)
    }

    /// Every order the core holds, shaped for the ledger (ADR-077).
    #[must_use]
    pub fn order_ledger_rows(&self) -> Vec<crate::fleet_core::OrderLedgerRow> {
        self.core.order_ledger_rows(&self.robot_states())
    }

    /// Quarantine `orders` and return their ledger rows as held.
    pub async fn quarantine_for_ledger(
        &mut self,
        orders: &[Uuid],
    ) -> Vec<crate::fleet_core::OrderLedgerRow> {
        self.quarantine_orders(orders).await;
        self.order_ledger_rows_of(orders)
    }

    /// The ledger rows of `orders` alone.
    #[must_use]
    pub fn order_ledger_rows_of(&self, orders: &[Uuid]) -> Vec<crate::fleet_core::OrderLedgerRow> {
        let orders: HashSet<Uuid> = orders.iter().copied().collect();
        self.core
            .order_ledger_rows_of(&self.robot_states(), &orders)
    }

    /// What this tick hands the order ledger: every order's stamp, the rows of
    /// the orders `wanted` picks by them, and what the fleet decided about its
    /// robots that no report brings back. An order whose stamp stands since its
    /// row was last handed over has that row still, so the ledger asks only for
    /// the rest and no other row is shaped.
    pub fn ledger_offer(
        &mut self,
        wanted: impl FnOnce(&[(Uuid, crate::fleet_core::LedgerStamp)]) -> HashSet<Uuid>,
    ) -> crate::fleet_core::LedgerOffer {
        let inputs = self.robot_states();
        let stamps = self.core.order_ledger_stamps(&inputs);
        let wanted = wanted(&stamps);
        let mut rows = if wanted.is_empty() {
            Vec::new()
        } else {
            self.core.order_ledger_rows_of(&inputs, &wanted)
        };
        for line in rows.iter_mut().flat_map(|row| &mut row.moves) {
            line.solution_id = self.core.served().map(str::to_owned);
        }
        self.core.note_turns_handed_over();
        crate::fleet_core::LedgerOffer {
            stamps,
            rows,
            fleet_state: Some(self.core.fleet_state_rows()),
            payload_marks: self.core.take_payload_marks(),
            priority_raises: self.core.take_priority_raises(),
            put_aways: self.core.take_put_aways(),
        }
    }

    /// Where the robot of `snapshot` is known to stand: where its reports last said it
    /// did while localized, or before a restart if they have not. A robot no roster
    /// names any more is not kept its place of before the restart: people took it off.
    pub(crate) fn place_of(&self, snapshot: &RobotSnapshot) -> Option<(f64, f64)> {
        let robot = snapshot.robot_id;
        snapshot
            .last_place
            .or_else(|| self.core.place_kept(robot).filter(|_| self.is_named(robot)))
    }

    /// Has the link stretch table in force be worked out again for as long as what is
    /// returned is kept.
    #[cfg(test)]
    pub(crate) fn link_stretches_worked_out_again(&mut self) -> impl Sized + use<> {
        self.core.link_stretches_worked_out_again()
    }

    /// What the fleet makes of where the robot of `snapshot` says it is. One that has given
    /// no place since a restart may still be where it said it was before that, whether that
    /// was believed or not.
    fn placing_of(&self, snapshot: &RobotSnapshot) -> Placing {
        let robot = snapshot.robot_id;
        let mut placing = snapshot.placing.clone();
        if placing.unsure.is_none() && snapshot.last_place.is_none() {
            placing.unsure = self.core.place_said(robot).filter(|_| self.is_named(robot));
        }
        placing
    }

    /// Whether people took the robot of `snapshot` off the floor, as far as the fleet can
    /// tell: the solution in service does not name it, and it is not heard, or says itself that
    /// it is on another map. A robot with something held for it may be on its way yet, and one
    /// the console switched off stands where it does. With no solution in service there is no
    /// roster to go by.
    fn is_carried_off(&self, snapshot: &RobotSnapshot) -> bool {
        let robot = snapshot.robot_id;
        let gone = if snapshot.placing.elsewhere {
            self.core.holds_but_its_way(robot)
        } else {
            snapshot.silent && self.core.holds_nothing_for(robot)
        };
        gone && self.stop.is_none() && self.serving.is_some() && !self.is_named(robot)
    }

    /// Whether a roster names `robot`, or none was heard yet.
    fn is_named(&self, robot: Uuid) -> bool {
        !self.roster_heard || self.declared_capabilities.contains_key(&robot)
    }

    /// Snapshot each robot Actor's latest report as a [`RobotInput`] with **no**
    /// task events — the shape [`FleetCore::begin_tick`] needs minus the per-tick
    /// event drain. The tick fills `task_events` in afterward; the console order
    /// path leaves them empty, because draining events here would steal them from
    /// the next tick and admission reads robot state, not events.
    fn robot_states(&self) -> Vec<RobotInput> {
        self.handles
            .iter()
            .map(|handle| {
                let report = handle.latest_report();
                let carried_off = self.is_carried_off(&report.snapshot);
                let placing = self.placing_of(&report.snapshot);
                RobotInput {
                    robot_id: handle.robot_id,
                    serial_number: handle.serial_number().map(str::to_string),
                    capabilities: handle.capabilities.clone(),
                    available: report.snapshot.is_available()
                        && self.stops_let_work(&report.snapshot),
                    silent: report.snapshot.silent,
                    settling: report.snapshot.settling,
                    carried_off,
                    heard: report.snapshot.reported,
                    link: report.link,
                    signal: report.snapshot.link.as_ref().and_then(|sample| {
                        let known = sample.medium != LinkMedium::Unknown;
                        Some((sample.medium, sample.signal_dbm?)).filter(|_| known)
                    }),
                    tripped: report.consecutive_failures >= self.threshold,
                    battery: report.snapshot.known_battery(),
                    battery_said: report.snapshot.health.battery.is_some()
                        && !report.snapshot.charge_old,
                    position: (report.snapshot.x, report.snapshot.y),
                    localized: report.snapshot.localized && !carried_off,
                    last_place: self.place_of(&report.snapshot).filter(|_| !carried_off),
                    placing: Placing {
                        unsure: placing.unsure.filter(|_| !carried_off),
                        ..placing
                    },
                    paused: report.snapshot.paused,
                    task_events: Vec::new(),
                    reported_task: report.snapshot.current_task,
                    reported_executing: report.snapshot.reported_executing,
                    answered: report.snapshot.answered,
                    route_next: report
                        .snapshot
                        .route_next
                        .and_then(|n| usize::try_from(n).ok()),
                    drive: report.snapshot.drives(),
                    release: report.snapshot.release,
                    held_route: report.snapshot.held_route.clone(),
                    route_answers: Vec::new(),
                    speed_cap: report.snapshot.speed_cap,
                    theta: report.snapshot.theta,
                    run_state: report.snapshot.run_state,
                    reported_mission: report.snapshot.reported_mission,
                    reported_completed: report.snapshot.reported_completed.clone(),
                    reported_alarms: report.snapshot.reported_alarms.clone(),
                    frame_alarms: report.snapshot.frame_alarms().to_vec(),
                    reported_fault: report.snapshot.fault,
                    reported_load: crate::deck::load_of_all(
                        report.snapshot.handover.announce.as_ref(),
                        report.snapshot.load,
                        &report.snapshot.slot_loads,
                    ),
                    reported_slot_loads: report.snapshot.slot_loads.clone(),
                    last_scan: report.snapshot.last_scan.clone(),
                    doors_left_open: report.snapshot.doors_left_open.clone(),
                    system_reset_refusals: report.snapshot.system_reset_refusals.clone(),
                    ending_for_system_reset: report.snapshot.ending_for_system_reset,
                    awaits_route: report.snapshot.awaits_route,
                    work_left: report.snapshot.work_left,
                    field_violation: report.snapshot.field_violation,
                    automatic: report.snapshot.mode.is_automatic(),
                    mode_unsaid: report.snapshot.mode == RobotModeState::Unknown,
                    longer_side_m: self.declared_sizes.get(&handle.robot_id).copied(),
                    footprint: self.declared_footprints.get(&handle.robot_id).copied(),
                    model_id: self.declared_models.get(&handle.robot_id).cloned(),
                    handover: report.snapshot.handover.clone(),
                }
            })
            .collect()
    }

    /// Take one order the console operator submitted and return the verdict
    /// synchronously, judged against the current robot states.
    ///
    /// Unlike [`submit_order`](Self::submit_order) this runs the full admission
    /// (it is not "an operator saying take this" but an order that must clear the
    /// same gate upstream orders do), stamped
    /// [`OrderSource::Console`](crate::order::OrderSource::Console).
    pub fn submit_console_order(
        &mut self,
        order: probe_host_interface::HostOrder,
    ) -> ProcessOutcome {
        let inputs = self.robot_states();
        self.core.submit_console_order(order, &inputs)
    }

    /// Cancel an active mission (ADR-015 §10), sending `CancelTask` to the Actor
    /// of every robot executing its tasks (hard cancel).
    ///
    /// # Errors
    /// Propagates [`crate::FleetDomainError`] (not found / already terminal).
    pub async fn cancel_mission(
        &mut self,
        mission_uuid: Uuid,
    ) -> Result<(), crate::FleetDomainError> {
        self.tell_awaited_answers();
        for (robot, task) in self.core.cancel_mission(mission_uuid)? {
            let command_tx = self
                .handles
                .iter()
                .find(|h| h.robot_id == robot)
                .map(|h| h.command_tx.clone());
            if let Some(command_tx) = command_tx {
                send_cancel(robot, &command_tx, task).await;
            }
        }
        Ok(())
    }

    /// Run one Fleet tick: drain Actor events and reports into [`RobotInput`]s,
    /// let the core decide, dispatch the decided tasks to their Actors (awaiting
    /// each ack), confirm the accepted ones, and complete finished missions.
    pub async fn tick(&mut self) -> TickReport {
        self.tick_gated::<NoGate>(None).await
    }

    /// The task events come since the last tick, by robot, and beside them the
    /// robots' answers about the routes they hold. First the events held for a
    /// dispatch's answer that has come, then the new ones; a report on a task
    /// whose answer is still to come waits with it. An answer about a route is
    /// about no task's progress: it waits on no dispatch's answer and goes to
    /// the core apart from the task events. See ADR-113.
    fn drain_events(
        &mut self,
    ) -> (
        HashMap<Uuid, Vec<RobotTaskEvent>>,
        HashMap<Uuid, Vec<crate::fleet_core::RouteAnswer>>,
    ) {
        let mut events_by_robot: HashMap<Uuid, Vec<RobotTaskEvent>> = HashMap::new();
        for (robot_id, event) in std::mem::take(&mut self.answered_reports) {
            events_by_robot.entry(robot_id).or_default().push(event);
        }
        let mut answers_by_robot: HashMap<Uuid, Vec<crate::fleet_core::RouteAnswer>> =
            HashMap::new();
        while let Ok((robot_id, event)) = self.events_rx.try_recv() {
            let event = match crate::fleet_core::RouteAnswer::of(event) {
                Ok(answer) => {
                    answers_by_robot.entry(robot_id).or_default().push(answer);
                    continue;
                }
                Err(event) => event,
            };
            if let Some(waiting) = self.awaited.get_mut(&event.task_id()) {
                waiting.reports.push((robot_id, event));
                continue;
            }
            events_by_robot.entry(robot_id).or_default().push(event);
        }
        (events_by_robot, answers_by_robot)
    }

    /// [`tick`](Self::tick) with the ledger in front of the robots: a task of
    /// an order is sent only once `ledger` holds the order and that this robot
    /// may have the task, on the way it is sent. A fleet
    /// that dies after sending then leaves no robot on work its successor does
    /// not know (see ADR-077). What is held back is not confirmed, so
    /// the core offers it again on a later tick. A drive of the fleet's own (to a charger, a
    /// wait node, back onto the network) waits as well while the ledger follows: a successor
    /// not told of it lets others onto its way. Traffic interrupts do not wait.
    pub async fn tick_gated<G: DispatchGate>(&mut self, ledger: Option<&mut G>) -> TickReport {
        let tick_lap = Lap::start(self.tick_times.as_ref());
        self.tell_where_untold();
        let (mut events_by_robot, mut answers_by_robot) = self.drain_events();

        // Gather inputs from each Actor's latest report, then hand each robot
        // the task events drained above (the console order path reuses
        // `robot_states` without this second step — it must not steal the tick's
        // events).
        let mut inputs = self.robot_states();
        // A robot whose answer to work sent it is still to come is not free.
        // Work decided for it would go out behind the first, and a robot that
        // finished the first at once and took up another mission would start
        // its finished list over before any tick read the first as done.
        let answering: HashSet<Uuid> = self.awaited.values().map(|w| w.robot_id).collect();
        for input in &mut inputs {
            input.task_events = events_by_robot.remove(&input.robot_id).unwrap_or_default();
            input.route_answers = answers_by_robot.remove(&input.robot_id).unwrap_or_default();
            if answering.contains(&input.robot_id) {
                input.available = false;
            }
        }
        while let Ok((robot, interrupt)) = self.undelivered_rx.try_recv() {
            self.core.interrupt_undelivered(robot, &interrupt);
        }
        while let Ok((robot, request, answer)) = self.pose_answers_rx.try_recv() {
            self.core.pose_answered(robot, request, answer);
        }
        self.core.end_unanswered_poses();

        self.watch_boot();
        self.hold_swap_for_layouts();
        self.core
            .set_sw_update_timeout_ms(self.sw_update.timeout_ms());
        self.core.judge_drive_stalls_by(&self.drive_stall);
        self.keep_blocked_danger();
        self.core
            .set_clock_tolerance(self.clock_tolerance.tolerance());
        self.core.set_comms_danger_after_ms(
            u64::try_from(self.comms.danger_after().as_millis()).unwrap_or(u64::MAX),
        );
        self.core.set_link_notes(self.comms.link_notes());
        self.core
            .set_restart_claim_window_ms(self.comms.restart_claim_ms());
        self.apply_live_limits();
        let lap = Lap::start(self.tick_times.as_ref());
        self.tell_awaited_answers();
        self.judge_stops(&inputs);
        self.let_go_unserved();
        self.tell_turns_written(ledger.as_deref());
        let decision = self.core.begin_tick(&inputs);
        lap.end(Phase::Core);
        self.settle_world_swap();
        self.tell_ways();
        self.forget_again();
        for (robot, task) in &decision.released {
            self.forget_task(*robot, *task).await;
        }

        self.settle_stop();

        // Robots whose command channel stayed full this tick. Their Actor is wedged,
        // so nothing more is sent to them until the next tick: one wedged Actor must
        // not hold up every other robot's commands.
        let mut wedged = self.deliver_traffic(&decision.interrupts).await;
        self.send_inits(&decision.inits);
        let wanted = self.send_settings();
        self.judge_settings(&wanted);
        self.send_layouts();
        self.judge_field_reach();

        let ledger_down = ledger.as_deref().is_some_and(DispatchGate::ledger_down);
        let lap = Lap::start(self.tick_times.as_ref());
        // A readiness signal waits for the ledger as a dispatch does.
        let signals = decision.signals.iter().map(|signal| signal.hold_ticket);
        let mut held = self
            .held_back(ledger, &decision.dispatches, signals.collect())
            .await;
        let signals_held = held.split_off(decision.dispatches.len());
        lap.end(Phase::LedgerHold);
        self.send_signals(&decision.signals, &signals_held);
        let held_long = self
            .dispatch_held_since
            .is_some_and(|since| clock::since(since) >= self.dispatch_hold_grace);
        self.ledger_stalled = ledger_down || held_long;
        self.core.judge_ledger(self.ledger_stalled);
        self.core
            .judge_counters_backlog(*self.counters_backlog_rx.borrow());
        self.core.judge_estop_latch(
            self.estop_latch
                .unread_for()
                .is_some_and(|waited| waited >= self.latch_unread_grace),
            self.estop_latch.is_not_kept(),
        );
        self.core.judge_long_waits();
        let latched = self.hold_for_latch(!decision.dispatches.is_empty());
        // Answers that came after their tick stopped waiting are the robot's word
        // all the same. The core offered their tasks again this tick; those are
        // not sent.
        let (answered, mut dispatched) = self.take_late_answers();
        let sent = self.send_decided(&decision.dispatches, held, latched, &answered, &mut wedged);
        let lap = Lap::start(self.tick_times.as_ref());
        dispatched += self.await_answers(sent).await;
        // What the tick's end writes has the dispatches still unanswered.
        self.tell_awaited_answers();
        lap.end(Phase::Answers);

        let missions_completed = self.core.finish_tick();
        for robot in self.core.take_mission_successes() {
            self.clear_breaker_now(robot);
        }
        for (robot, task) in self.core.take_failures_forgiven() {
            self.tell_breaker(robot, Command::ForgiveFailure(task));
        }
        tick_lap.end(Phase::Tick);

        TickReport {
            sim_time_ms: decision.sim_time_ms,
            allocations: decision.allocations,
            dispatched,
            missions_completed,
        }
    }

    /// Tells the core which orders sent elsewhere the ledger holds by now; every one where
    /// there is no ledger to hold them.
    fn tell_turns_written<G: DispatchGate>(&mut self, ledger: Option<&G>) {
        if let Some(ledger) = ledger {
            self.core.note_turns_written(|order| ledger.holds(order));
        } else {
            self.core.note_turns_handed_over();
            self.core.note_turns_written(|_| true);
        }
    }

    /// Sends this tick's dispatches that may go out and returns where each
    /// one's answer will come. One held back by the ledger or a latch, or that
    /// its robot's Actor did not take, is not lost: its task stays unconfirmed
    /// and is offered again, and the route the core took for it goes (see
    /// [`FleetCore::dispatch_not_taken`]). A task whose answer has come or is
    /// awaited is not sent again; the route the core took for it is kept for
    /// the robot that answers, which drives it once it accepts.
    ///
    /// [`FleetCore::dispatch_not_taken`]: crate::fleet_core::FleetCore::dispatch_not_taken
    fn send_decided<'a>(
        &mut self,
        dispatches: &'a [crate::fleet_core::DispatchIntent],
        held: Vec<bool>,
        latched: bool,
        answered: &HashSet<Uuid>,
        wedged: &mut Vec<Uuid>,
    ) -> Vec<(
        &'a crate::fleet_core::DispatchIntent,
        oneshot::Receiver<Option<AdapterAck>>,
    )> {
        let mut sent = Vec::new();
        for (intent, held) in dispatches.iter().zip(held) {
            let (task, robot) = (intent.task_uuid, intent.robot_id);
            if answered.contains(&task) || self.awaited.contains_key(&task) {
                let theirs = self.core.drives_task(task, robot)
                    || self.awaited.get(&task).is_some_and(|w| w.robot_id == robot);
                if !theirs {
                    self.core.dispatch_not_taken(task, robot);
                }
                continue;
            }
            if held {
                self.core.hold_for_ledger(task, robot);
                continue;
            }
            // Clone the sender out so we don't hold a borrow of `self.handles`
            // across the `self.core` mutation below.
            let held = latched || self.estop_latch.holds_robot(robot);
            let command_tx = (!held && !wedged.contains(&robot))
                .then(|| {
                    self.handles
                        .iter()
                        .find(|h| h.robot_id == robot)
                        .map(|h| h.command_tx.clone())
                })
                .flatten();
            match command_tx.and_then(|tx| Self::send_dispatch(intent, &tx, wedged)) {
                Some(answer) => sent.push((intent, answer)),
                None => self.core.dispatch_not_taken(task, robot),
            }
        }
        sent
    }

    /// Hands one dispatch to its robot's Actor and returns where its answer will
    /// come, or `None` when the Actor did not take it. A robot whose command
    /// channel is full joins `wedged`, so nothing more goes to it this tick.
    fn send_dispatch(
        intent: &crate::fleet_core::DispatchIntent,
        command_tx: &mpsc::Sender<Command>,
        wedged: &mut Vec<Uuid>,
    ) -> Option<oneshot::Receiver<Option<AdapterAck>>> {
        if let Some(extra) = intent
            .spec
            .parameters
            .get(probe_fleet_interface::HOST_EXTRA_KEY)
        {
            // We never read this data — this is the only place an
            // integrator can confirm it arrived (ADR-036).
            tracing::debug!(
                task = %intent.task_uuid, robot = %intent.robot_id, %extra,
                "dispatching with upstream extra data",
            );
        }

        // try_send: a full channel skips this robot for the tick. The task stays
        // unconfirmed, so the core offers it again on a later tick.
        let (ack_tx, ack_rx) = oneshot::channel();
        match command_tx.try_send(Command::Dispatch {
            spec: Box::new(intent.spec.clone()),
            ack: ack_tx,
        }) {
            Ok(()) => {}
            Err(mpsc::error::TrySendError::Full(_)) => {
                tracing::warn!(
                    task = %intent.task_uuid, robot = %intent.robot_id,
                    "dispatch skipped this tick: the robot's command channel is full",
                );
                wedged.push(intent.robot_id);
                return None;
            }
            Err(mpsc::error::TrySendError::Closed(_)) => {
                tracing::warn!(
                    task = %intent.task_uuid, robot = %intent.robot_id,
                    "dispatch not sent: the robot's actor has stopped",
                );
                return None;
            }
        }
        Some(ack_rx)
    }

    /// Waits for the answers to this tick's dispatches together, up to one
    /// `ack_timeout_ms` for all of them, and hands each to the core. A robot
    /// slow to answer costs the tick that one wait, not one per robot; its
    /// answer is awaited across ticks instead. Returns how many were accepted.
    async fn await_answers(
        &mut self,
        sent: Vec<(
            &crate::fleet_core::DispatchIntent,
            oneshot::Receiver<Option<AdapterAck>>,
        )>,
    ) -> usize {
        let deadline = tokio::time::Instant::now() + Duration::from_millis(self.ack_timeout_ms);
        let mut accepted = 0;
        for (intent, mut answer) in sent {
            match tokio::time::timeout_at(deadline, &mut answer).await {
                Ok(Ok(answer)) => {
                    if self.take_answer(intent.task_uuid, intent.robot_id, answer) {
                        accepted += 1;
                    }
                }
                // The Actor ended without answering: the dispatch may have gone out.
                Ok(Err(_)) => {
                    self.take_answer(intent.task_uuid, intent.robot_id, None);
                }
                Err(_) => {
                    self.awaited.insert(
                        intent.task_uuid,
                        AwaitedAnswer {
                            robot_id: intent.robot_id,
                            sent_at: clock::now(),
                            answer,
                            reports: Vec::new(),
                            overdue: false,
                        },
                    );
                }
            }
        }
        accepted
    }

    /// Takes the answers that came for dispatches awaited across ticks.
    /// Returns the tasks answered now, which are not sent again this tick, and
    /// how many of them were accepted. The robot's reports held for an answer
    /// go to the core on the next tick, after the answer: an ending that came
    /// first then ends the task the acceptance confirmed.
    ///
    /// An answer is awaited until it comes or its Actor ends, however long it
    /// takes: a task given up on while its robot may still take it would be
    /// run by two robots.
    fn take_late_answers(&mut self) -> (HashSet<Uuid>, usize) {
        let mut answered = HashSet::new();
        let mut accepted = 0;
        let awaited = std::mem::take(&mut self.awaited);
        for (task, mut waiting) in awaited {
            match waiting.answer.try_recv() {
                Ok(answer) => {
                    answered.insert(task);
                    if self.take_answer(task, waiting.robot_id, answer) {
                        accepted += 1;
                    }
                    self.answered_reports.append(&mut waiting.reports);
                }
                // The Actor ended without answering: the dispatch may have gone out.
                Err(oneshot::error::TryRecvError::Closed) => {
                    self.take_answer(task, waiting.robot_id, None);
                    self.answered_reports.append(&mut waiting.reports);
                }
                Err(oneshot::error::TryRecvError::Empty) => {
                    if !waiting.overdue && clock::since(waiting.sent_at) >= ANSWER_WAIT_LIMIT {
                        waiting.overdue = true;
                        tracing::warn!(
                            %task, robot = %waiting.robot_id,
                            "dispatch answer not come in {ANSWER_WAIT_LIMIT:?}: still awaited, not offered to another robot",
                        );
                    }
                    self.awaited.insert(task, waiting);
                }
            }
        }
        (answered, accepted)
    }

    /// Hands the core a robot's answer to a dispatch: it confirms work the robot
    /// accepted and paces work it refused. No answer (none came in the
    /// adapter's bound, or the adapter could not be asked) holds the work for
    /// the robot until it is heard ([`FleetCore::dispatch_unanswered`]): the
    /// dispatch may have reached it. Returns whether it was accepted.
    ///
    /// [`FleetCore::dispatch_unanswered`]: crate::fleet_core::FleetCore::dispatch_unanswered
    fn take_answer(&mut self, task: Uuid, robot: Uuid, answer: Option<AdapterAck>) -> bool {
        match answer {
            Some(AdapterAck::Accepted) => {
                self.core.confirm_dispatch(task, robot);
                true
            }
            Some(AdapterAck::Rejected { reason }) if reason == NOT_SENT_UNDER_STOP => {
                self.core.dispatch_not_sent(task, robot);
                false
            }
            Some(AdapterAck::Rejected { reason }) => {
                self.core.refuse_dispatch(task, robot, &reason);
                false
            }
            None => {
                self.core.dispatch_unanswered(task, robot);
                false
            }
            // An answer the fleet does not know: offered again.
            Some(_) => {
                self.core.dispatch_not_taken(task, robot);
                false
            }
        }
    }

    /// Deliver per-hop traffic-gating interrupts (Pause/Resume), bounded like
    /// `interrupt_robot`. Returns the robots whose command channel stayed full.
    ///
    /// The core has already moved the robot's traffic edge when it decided an
    /// interrupt, so one that never reaches the Actor is handed back the way a
    /// refusal is: the next tick re-arms the edge and decides it again.
    async fn deliver_traffic(
        &mut self,
        interrupts: &[crate::fleet_core::InterruptIntent],
    ) -> Vec<Uuid> {
        let mut wedged: Vec<Uuid> = Vec::new();
        for intent in interrupts {
            // A resume under the latch would set a robot reset at the vehicle
            // moving. Handed back like an undelivered one, the robot stays paused
            // and the core decides it again on a later tick.
            if matches!(intent.interrupt, Interrupt::Resume)
                && self.estop_latch.holds_robot(intent.robot_id)
            {
                let _ = self
                    .undelivered_tx
                    .send((intent.robot_id, intent.interrupt.clone()));
                continue;
            }
            let target = self
                .handles
                .iter()
                .find(|h| h.robot_id == intent.robot_id)
                .map(|h| (h.command_tx.clone(), Arc::clone(&h.traffic_queued)));
            let Some((command_tx, queued)) = target else {
                continue;
            };
            // The same hold already waiting in the robot's queue goes out as it is.
            let Some(number) = traffic_queue(&queued).number(&intent.interrupt) else {
                continue;
            };
            let sent = if wedged.contains(&intent.robot_id) {
                Err("the robot's command channel is full")
            } else {
                match command_tx
                    .send_timeout(
                        Command::Traffic(number, intent.interrupt.clone()),
                        INTERRUPT_SEND_TIMEOUT,
                    )
                    .await
                {
                    Ok(()) => {
                        traffic_queue(&queued).queued(number, intent.interrupt.clone());
                        Ok(())
                    }
                    Err(mpsc::error::SendTimeoutError::Timeout(_)) => {
                        wedged.push(intent.robot_id);
                        Err("the robot's command channel is full")
                    }
                    Err(mpsc::error::SendTimeoutError::Closed(_)) => {
                        Err("the robot's actor has stopped")
                    }
                }
            };
            if let Err(why) = sent {
                tracing::warn!(
                    robot = %intent.robot_id, interrupt = ?intent.interrupt,
                    "traffic interrupt not delivered ({why}); decided again next tick",
                );
                let _ = self
                    .undelivered_tx
                    .send((intent.robot_id, intent.interrupt.clone()));
            }
        }
        wedged
    }

    /// Whether this tick's dispatches wait for the emergency stop latch to be
    /// released, logging when that starts and ends.
    fn hold_for_latch(&mut self, any: bool) -> bool {
        let latched = self.estop_latch.holds();
        if latched && any && !self.latch_held {
            if self.estop_latch.is_unread() {
                tracing::warn!("dispatch held: the stored emergency stop latch is not read yet");
            } else {
                tracing::warn!("dispatch held: the fleet's emergency stop is latched");
            }
            self.latch_held = true;
        } else if !latched && self.latch_held {
            tracing::info!("the fleet's emergency stop is over: dispatch resumes");
            self.latch_held = false;
        }
        latched
    }

    /// Hands Solution the readiness `signals` whose hold the ledger holds;
    /// `held` says which wait. An install starts on the signal, so a fleet that
    /// restarts or is taken over must know the hold by then: one that waits goes
    /// out on a later tick. Sending does not block: a closed or absent channel
    /// drops the signal rather than stalling the tick.
    fn send_signals(&mut self, signals: &[UpdateReadySignal], held: &[bool]) {
        for (signal, held) in signals.iter().zip(held) {
            if *held {
                self.core.signal_not_sent(signal.hold_ticket);
            } else if let Some(tx) = &self.signal_tx {
                let _ = tx.send(FleetSignal::UpdateReady(signal.clone()));
            }
        }
    }

    /// Which of the work a tick dispatches, `dispatches`, and then of the update
    /// holds it signals, `signals`, wait for a later tick because `ledger` does
    /// not hold their order yet, or that the robot may have the work and the way
    /// it is sent on. An order that waited for a robot was written long before:
    /// its own row says nothing of the dispatch.
    ///
    /// A move of the fleet's own that drives a way waits too, but not for a ledger that takes
    /// no writes (`down`), nor past [`DISPATCH_HOLD_GRACE`], as where the ledger refuses the
    /// rows of its robot. Charging and giving way go on without the ledger: a robot run flat
    /// or two that face each other stop the line, where the way of an unwritten move is lost
    /// only to a fleet that ends then. A task of no order that drives nowhere never waits.
    ///
    /// The ledger is handed each dispatch as work its robot may have, before it
    /// goes out: from the moment it is sent until the tick's end is written, a
    /// fleet that ends leaves nothing else that says so, and the next would give
    /// the work to another robot. One that then does not go out is off the ledger
    /// with the tick's end, and read back meanwhile, it is offered again once its
    /// robot is heard without it.
    ///
    /// A ledger that did not commit in time is given no second wait until it
    /// has caught up: waiting on every tick would stretch the tick period for
    /// as long as the ledger is away. Its held tasks go out on the tick that
    /// finds their record written: what is held back stands in the ledger's
    /// rows meanwhile, so one always a few ticks behind has it a few ticks later.
    async fn held_back<G: DispatchGate>(
        &mut self,
        ledger: Option<&mut G>,
        dispatches: &[crate::fleet_core::DispatchIntent],
        signals: Vec<Uuid>,
    ) -> Vec<bool> {
        self.core.forget_held_for_ledger();
        let down = ledger.as_deref().is_some_and(DispatchGate::ledger_down);
        let tasks = dispatches.iter().map(|intent| intent.task_uuid);
        let orders: Vec<Option<Uuid>> = tasks
            .chain(signals)
            .map(|task| self.core.order_of_task(task))
            .collect();
        let own_waits: HashSet<Uuid> = dispatches
            .iter()
            .zip(&orders)
            .filter(|(intent, order)| order.is_none() && !intent.spec.route.is_empty() && !down)
            .map(|(intent, _)| intent.robot_id)
            .filter(|robot| {
                let since = self.own_moves_held.get(robot);
                since.is_none_or(|since| clock::since(*since) < self.dispatch_hold_grace)
            })
            .collect();
        let waits = orders.iter().any(Option::is_some) || !own_waits.is_empty();
        let unwritten = match ledger {
            Some(ledger) if waits || !dispatches.is_empty() => {
                if ledger.keeps_up() {
                    self.commit_wait = CommitWait::Open;
                }
                let within = match self.commit_wait {
                    CommitWait::Open if waits => DISPATCH_COMMIT_WAIT,
                    CommitWait::Open | CommitWait::Spent => Duration::ZERO,
                };
                let going = dispatches.iter().map(|i| (i.task_uuid, i.robot_id));
                let sent = self.awaited.iter().map(|(task, w)| (*task, w.robot_id));
                self.core.set_awaited_answers(going.chain(sent).collect());
                let offer = self.ledger_offer(|stamps| ledger.wants(stamps));
                self.tell_awaited_answers();
                let unwritten = ledger.settle(offer, within).await;
                if waits && !ledger.keeps_up() {
                    self.commit_wait = CommitWait::Spent;
                }
                unwritten
            }
            _ => Unwritten::default(),
        };
        // A signal has no robot to say of: the order's row holds its update hold.
        let robots = dispatches.iter().map(|intent| Some(intent.robot_id));
        let held: Vec<bool> = orders
            .iter()
            .zip(robots.chain(std::iter::repeat(None)))
            .map(|(order, robot)| {
                let unknown = robot.is_some_and(|robot| unwritten.robots.contains(&robot));
                match order {
                    Some(order) => unknown || unwritten.orders.contains(order),
                    None => unknown && robot.is_some_and(|robot| own_waits.contains(&robot)),
                }
            })
            .collect();
        let before = std::mem::take(&mut self.own_moves_held);
        self.own_moves_held = own_waits
            .intersection(&unwritten.robots)
            .map(|robot| {
                let since = before.get(robot).copied();
                (*robot, since.unwrap_or_else(clock::now))
            })
            .collect();
        let holding = held.contains(&true);
        if !holding {
            self.dispatch_held_since = None;
        } else if self.dispatch_held_since.is_none() {
            self.dispatch_held_since = Some(clock::now());
        }
        if holding != self.dispatch_held {
            if holding {
                tracing::warn!(
                    "robot commands and update signals held back: the ledger does not hold what they carry out yet"
                );
            } else {
                tracing::info!("robot commands flow again: the ledger holds what they carry out");
            }
            self.dispatch_held = holding;
        }
        held
    }

    /// Stop every Actor and wait for the tasks to finish.
    pub async fn shutdown(self) {
        for handle in &self.handles {
            let _ = handle.command_tx.send(Command::Shutdown).await;
        }
        for handle in self.handles {
            let _ = handle.join.await;
        }
    }
}

/// The Fast Path loop (ADR-015 §1): records each safety event a robot raises in
/// the runtime's safety log, not the `EventLog`, the instant it arrives.
///
/// A robot's emergency stop stops that robot and no other: the robot has already
/// stopped itself and holds the stop until a person clears it, its fault keeps it
/// out of dispatch, and the robots around it go on under traffic control. One
/// robot never stops the line. The fleet stops every robot only for what is the
/// whole fleet's, a solution's immediate stop. See ADR-015 Amendment.
async fn fast_path_loop(
    mut safety_rx: mpsc::Receiver<SafetyEvent>,
    log: Arc<Mutex<Vec<SafetyEvent>>>,
) {
    while let Some(event) = safety_rx.recv().await {
        tracing::warn!(
            robot_id = %event.robot_id,
            kind = ?event.kind,
            "robot safety event: that robot stops; the rest of the fleet carries on"
        );
        log.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet_core::UnstartedOnStop;
    use probe_fleet_interface::{Capabilities, FleetInterfacePort, RobotRunState, capability};

    fn ready(robot: u128, ticket: Uuid) -> FleetSignal {
        FleetSignal::UpdateReady(UpdateReadySignal {
            robot_id: Uuid::from_u128(robot),
            release_id: "r1".to_owned(),
            hold_ticket: ticket,
        })
    }

    /// Repeats of one hold queued behind a slow send go out once; other holds,
    /// and a release, keep their order.
    #[test]
    fn signals_waiting_to_be_sent_say_each_hold_once() {
        let (t1, t2) = (Uuid::new_v4(), Uuid::new_v4());
        let released = FleetSignal::Released {
            solution_id: "s1".to_owned(),
        };
        let waiting = vec![
            ready(1, t1),
            ready(2, t2),
            ready(1, t1),
            released.clone(),
            ready(1, t1),
            released.clone(),
        ];

        assert_eq!(
            FleetSignal::coalesce(waiting),
            vec![ready(2, t2), ready(1, t1), released]
        );
    }
    use probe_router_astar::AstarRouter;
    use probe_scheduler_greedy::GreedyScheduler;
    use probe_traffic_basic::BasicTrafficManager;
    use probe_world::RouteGraph;

    use probe_fleet_interface_stub::{StubAdapter, StubAdapterConfig};

    use crate::mission::MissionSpec;
    use crate::task::{Task, TaskDag};

    /// The five identity and subscription methods of a [`FleetInterfacePort`] whose
    /// `robot_id`, `caps`, `state_rx` and `event_rx` fields it owns, each receiver
    /// handed out once.
    macro_rules! own_channel_port {
        () => {
            fn adapter_id(&self) -> Uuid {
                self.robot_id
            }
            fn robot_id(&self) -> Uuid {
                self.robot_id
            }
            fn capabilities(&self) -> &Capabilities {
                &self.caps
            }
            fn subscribe_state(
                &self,
            ) -> std::sync::mpsc::Receiver<probe_fleet_interface::RobotStateUpdated> {
                self.state_rx.lock().unwrap().take().expect("taken once")
            }
            fn subscribe_events(&self) -> std::sync::mpsc::Receiver<RobotTaskEvent> {
                self.event_rx.lock().unwrap().take().expect("taken once")
            }
        };
    }

    /// The same five methods for a port that wraps another in `inner`.
    macro_rules! inner_port {
        () => {
            fn adapter_id(&self) -> Uuid {
                self.inner.adapter_id()
            }
            fn robot_id(&self) -> Uuid {
                self.inner.robot_id()
            }
            fn capabilities(&self) -> &Capabilities {
                self.inner.capabilities()
            }
            fn subscribe_state(
                &self,
            ) -> std::sync::mpsc::Receiver<probe_fleet_interface::RobotStateUpdated> {
                self.inner.subscribe_state()
            }
            fn subscribe_events(&self) -> std::sync::mpsc::Receiver<RobotTaskEvent> {
                self.inner.subscribe_events()
            }
        };
    }

    fn nav_caps() -> Capabilities {
        let mut c = Capabilities::new();
        c.add(capability::NAVIGATION);
        c
    }

    /// Waits until each robot of `runtime` has reported, for a few polls at the least. On a busy
    /// machine the first report takes longer; one that never comes is given up on.
    async fn first_reports(runtime: &FleetRuntime) {
        let poll = Duration::from_millis(DEFAULT_POLL_DT_MS);
        tokio::time::sleep(poll * 3).await;
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline && !runtime.robot_states().iter().all(|i| i.heard) {
            tokio::time::sleep(poll).await;
        }
    }

    fn runtime() -> FleetRuntime {
        FleetRuntime::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(RouteGraph::default())),
            Box::new(BasicTrafficManager::new()),
        )
    }

    /// The demo site: nodes, zones, ports and three chargers.
    fn demo_world(hash: &str) -> WorldInstall {
        let model = probe_world::WorldModel::from_json(include_str!(
            "../../../deploy/examples/demo-world.ir.json"
        ))
        .expect("demo world");
        crate::world_install::world_install(&model, Some(hash.to_owned()), "m1")
    }

    fn overdue_alarms(rt: &mut FleetRuntime) -> usize {
        rt.take_events()
            .iter()
            .filter(|e| {
                matches!(e, probe_event::ProbeEvent::AlarmRaised { alarm_code, .. }
                    if alarm_code == HANDOVER_OVERDUE_CODE)
            })
            .count()
    }

    /// A failover is raised once the run serves — not while it waits for its
    /// handover, when nothing is known yet of the orders no robot reclaims —
    /// and only once.
    #[cfg(feature = "serve")]
    #[tokio::test]
    async fn a_failover_is_raised_once_the_run_serves() {
        let failovers = |rt: &mut FleetRuntime| {
            rt.take_events()
                .iter()
                .filter(|e| {
                    matches!(e, probe_event::ProbeEvent::AlarmRaised { alarm_code, .. }
                        if alarm_code == crate::ledger::FAILOVER_CODE)
                })
                .count()
        };
        let mut rt = runtime();
        rt.await_handover(Duration::from_secs(30), None);
        rt.expect_failover(crate::ledger::Failover {
            from: "host-a".to_owned(),
            to: "host-b".to_owned(),
            idle_ms: 4_500,
            taken_over: 0,
        });
        rt.tick().await;
        assert_eq!(failovers(&mut rt), 0, "still waiting for the handover");

        rt.begin_service("sol-1").expect("sol-1 starts");
        rt.tick().await;
        rt.tick().await;
        assert_eq!(failovers(&mut rt), 1);
    }

    /// A boot with a Solution waits for its handover; the solution starting
    /// ends the wait.
    #[tokio::test]
    async fn the_handover_ends_the_wait() {
        use crate::wire::BootPhase;
        let mut rt = runtime();
        rt.await_handover(Duration::from_secs(30), None);
        rt.tick().await;
        assert_eq!(rt.run_state().phase, BootPhase::AwaitingHandover);

        rt.begin_service("sol-1").expect("sol-1 starts");
        let state = rt.run_state();
        assert_eq!(state.phase, BootPhase::Serving);
        assert_eq!(state.serving_solution.as_deref(), Some("sol-1"));
    }

    /// Past the deadline a fleet with no world of its own has nothing to serve
    /// with: it says so once and keeps waiting.
    #[tokio::test]
    async fn past_the_deadline_without_a_boot_world_the_fleet_keeps_waiting_and_says_so() {
        use crate::wire::BootPhase;
        let mut rt = runtime();
        rt.await_handover(Duration::ZERO, None);
        rt.tick().await;
        rt.tick().await;
        let state = rt.run_state();
        assert_eq!(state.phase, BootPhase::AwaitingHandover);
        assert!(state.handover_overdue);
        assert_eq!(overdue_alarms(&mut rt), 1, "raised once, not every tick");
        assert!(
            rt.active_alarms()
                .any(|a| a.code.as_str() == HANDOVER_OVERDUE_CODE),
            "it stands while the fleet waits"
        );

        rt.begin_service("sol-1").expect("sol-1 starts");
        assert!(!rt.run_state().handover_overdue);
        assert!(
            !rt.active_alarms()
                .any(|a| a.code.as_str() == HANDOVER_OVERDUE_CODE),
            "the handover clears it"
        );
    }

    /// Past the deadline the alarm says why the fleet still waits, one alarm
    /// for the reason Solution gave last, moving when that reason does; the
    /// handover clears it.
    #[tokio::test]
    async fn past_the_deadline_the_alarm_names_why_the_fleet_still_waits() {
        let standing = |rt: &FleetRuntime| {
            rt.active_alarms()
                .map(|a| a.code.as_str().to_owned())
                .filter(|code| code.starts_with("fleet_handover"))
                .collect::<Vec<_>>()
        };
        let mut rt = runtime();
        rt.await_handover(Duration::ZERO, None);
        let install = Uuid::new_v4();
        rt.handover_waiting(Some(HandoverWaitReason::UnknownInstall(install)));
        rt.tick().await;
        assert_eq!(standing(&rt), [HANDOVER_UNKNOWN_INSTALL_CODE]);
        let alarm = rt
            .active_alarms()
            .find(|a| a.code.as_str() == HANDOVER_UNKNOWN_INSTALL_CODE)
            .expect("standing");
        assert_eq!(alarm.params.get("install"), Some(&install.to_string()));

        rt.handover_waiting(Some(HandoverWaitReason::Unreachable));
        assert_eq!(
            standing(&rt),
            [HANDOVER_UNREACHABLE_CODE],
            "one alarm, for the reason now"
        );
        rt.handover_waiting(None);
        assert_eq!(standing(&rt), [HANDOVER_OVERDUE_CODE]);
        rt.handover_waiting(Some(HandoverWaitReason::Ambiguous {
            host: "fleet-host".to_owned(),
        }));
        assert_eq!(standing(&rt), [HANDOVER_AMBIGUOUS_CODE]);
        rt.handover_waiting(Some(HandoverWaitReason::HandoverFailed {
            detail: "init refused".to_owned(),
        }));
        assert_eq!(standing(&rt), [HANDOVER_FAILED_CODE]);

        rt.begin_service("sol-1").expect("sol-1 starts");
        assert!(standing(&rt).is_empty(), "the handover clears it");
    }

    /// A hand-over's policy is applied whole: keys the fleet does not know
    /// raise the alarm until a policy without them, what a graceful stop does
    /// with unstarted work follows the policy where it says and the
    /// default where it does not, and the run record gets the text
    /// as it came.
    #[tokio::test]
    async fn a_hand_over_applies_its_policy_and_names_what_it_ignored() {
        use crate::site_policy::AppliedPolicy;
        use crate::wire::{BootQuarantineBody, QuarantineFrom};
        let ignored = |rt: &FleetRuntime| {
            rt.active_alarms()
                .any(|a| a.code.as_str() == POLICY_KEYS_IGNORED_CODE)
        };
        let mut rt = runtime();

        let typo = r#"{"charge": {"lowsoc": 0.5}, "stop": {"unstarted": "cancel"}}"#;
        rt.apply_policy(AppliedPolicy::read(typo).unwrap());
        assert!(ignored(&rt), "charge.lowsoc is named");
        assert_eq!(rt.core.unstarted_on_stop(), UnstartedOnStop::Cancel);
        assert_eq!(rt.run_state().applied_policy.as_deref(), Some(typo));

        rt.apply_policy(AppliedPolicy::read(r#"{"charge": {"low_soc": 0.5}}"#).unwrap());
        assert!(!ignored(&rt), "cleared by a policy without unknown keys");
        assert_eq!(
            rt.core.unstarted_on_stop(),
            UnstartedOnStop::Cancel,
            "not set by the policy: the default"
        );
        let body = rt.policy_applied();
        assert!((body.policy.charge.low_soc - 0.5).abs() < 1e-12);
        assert!(body.ignored.is_empty());
        assert_eq!(body.stop_unstarted, UnstartedOnStop::Cancel);
        assert!(body.applied_at_ms.is_some());
        assert!(body.route_cost.by_time, "the default costs routes by time");
        assert_eq!(body.boot_quarantine, None, "no ledger answered at boot");

        // The boot's decision stands beside the policy, whatever this one says.
        let off = BootQuarantineBody {
            on: false,
            from: QuarantineFrom::Policy,
        };
        rt.note_boot_quarantine(off);
        assert_eq!(rt.policy_applied().boot_quarantine, Some(off));
    }

    /// Solution has nothing to hand over: the fleet stands released and takes
    /// orders only to refuse them.
    #[tokio::test]
    async fn no_handover_stands_the_fleet_released() {
        use crate::wire::BootPhase;
        let mut rt = runtime();
        rt.await_handover(Duration::from_secs(30), None);
        rt.no_handover();
        let state = rt.run_state();
        assert_eq!(state.phase, BootPhase::Serving);
        assert_eq!(state.stop_state, Some("released"));

        rt.begin_service("sol-1").expect("the next solution starts");
        assert_eq!(rt.run_state().stop_state, None);
    }

    /// Past the deadline a fleet with a boot world installs it and goes on
    /// with it.
    #[tokio::test]
    async fn past_the_deadline_a_boot_world_is_gone_on_with() {
        use crate::wire::BootPhase;
        let mut rt = runtime();
        rt.await_handover(Duration::ZERO, Some(demo_world("boot")));
        rt.tick().await;
        let state = rt.run_state();
        assert_eq!(state.phase, BootPhase::Serving);
        assert_eq!(state.serving_solution, None);
        assert_eq!(overdue_alarms(&mut rt), 0);
        assert_eq!(rt.world_hash(), Some("boot"), "the boot world is in");
        assert!(rt.layout().is_some(), "robots are handed its layout now");
    }

    /// With no solution to hand over, a held boot world goes in at once.
    #[tokio::test]
    async fn no_handover_puts_a_held_boot_world_in() {
        let mut rt = runtime();
        rt.await_handover(Duration::from_secs(30), Some(demo_world("boot")));
        rt.no_handover();
        assert_eq!(rt.world_hash(), Some("boot"));
        assert_eq!(rt.run_state().stop_state, Some("released"));
    }

    /// While the handover may still come, a boot world stays out of the fleet:
    /// robots are handed no layout of it, and the handover's world goes in at
    /// once, as with no world in nothing holds a swap back.
    #[tokio::test]
    async fn a_boot_world_stays_out_while_the_handover_may_come() {
        let mut rt = runtime();
        rt.await_handover(Duration::from_secs(30), Some(demo_world("boot")));
        rt.tick().await;
        assert_eq!(rt.world_hash(), None);
        assert!(rt.layout().is_none(), "no boot layout handed to robots");

        assert_eq!(rt.install_world(demo_world("h1")), WorldOutcome::Installed);
        rt.begin_service("sol-1").expect("sol-1 starts");
        rt.tick().await;
        assert_eq!(
            rt.world_hash(),
            Some("h1"),
            "the boot world never replaces it"
        );
    }

    /// A mission bound for a place the boot world does not have.
    fn mission_to_a_solution_place() -> Mission {
        let task = Task::new("navigate")
            .with_capability(capability::NAVIGATION)
            .with_target("P-OF-THE-SOLUTION");
        Mission::new(MissionSpec::new("m"), TaskDag::new(vec![task]).unwrap())
    }

    /// Orders brought back from the ledger belong to the solution that has not
    /// handed over yet: past the deadline the boot world stays out rather than
    /// cancel them for places only that solution's world has, and the fleet
    /// keeps waiting and says so.
    #[tokio::test]
    async fn past_the_deadline_a_boot_world_stays_out_of_restored_orders() {
        use crate::wire::BootPhase;
        let mut rt = runtime();
        rt.await_handover(Duration::ZERO, Some(demo_world("boot")));
        let mission = mission_to_a_solution_place();
        let id = mission.id();
        rt.submit_mission(mission).expect("restored");
        rt.tick().await;
        rt.tick().await;
        assert_eq!(rt.world_hash(), None, "the boot world stays out");
        assert!(
            rt.missions()
                .iter()
                .any(|m| m.id() == id && !m.state().is_terminal()),
            "the restored order is not cancelled"
        );
        let state = rt.run_state();
        assert_eq!(state.phase, BootPhase::AwaitingHandover);
        assert!(state.handover_overdue);
        assert_eq!(overdue_alarms(&mut rt), 1);
    }

    /// With no solution running, restored orders keep the boot world out too:
    /// the fleet stands released with them until their solution starts.
    #[tokio::test]
    async fn no_handover_keeps_a_boot_world_out_of_restored_orders() {
        let mut rt = runtime();
        rt.await_handover(Duration::from_secs(30), Some(demo_world("boot")));
        let mission = mission_to_a_solution_place();
        let id = mission.id();
        rt.submit_mission(mission).expect("restored");
        rt.no_handover();
        assert_eq!(rt.world_hash(), None, "the boot world stays out");
        assert!(
            rt.missions()
                .iter()
                .any(|m| m.id() == id && !m.state().is_terminal()),
            "the restored order is not cancelled"
        );
        assert_eq!(rt.run_state().stop_state, Some("released"));
    }

    /// An idle fleet takes the world at once; the same world again costs nothing.
    #[tokio::test]
    async fn an_idle_fleet_installs_a_world_and_a_repeat_is_free() {
        let mut rt = runtime();
        assert_eq!(rt.world_hash(), None);
        assert_eq!(rt.install_world(demo_world("h1")), WorldOutcome::Installed);
        assert_eq!(rt.world_hash(), Some("h1"));
        assert!(
            rt.core.charger_count() > 0,
            "the world's chargers came with it"
        );
        let chargers = rt.core.charger_count();

        assert_eq!(rt.install_world(demo_world("h1")), WorldOutcome::Unchanged);
        assert_eq!(rt.core.charger_count(), chargers, "not registered twice");

        assert_eq!(rt.install_world(demo_world("h2")), WorldOutcome::Installed);
        assert_eq!(rt.core.charger_count(), chargers, "replaced, not appended");
    }

    /// The layout a robot downloads follows the route network only: a world
    /// that changes its equipment or protocols keeps it, a moved node does not,
    /// and a boot world with no pack hash still has one.
    #[tokio::test]
    async fn a_world_has_the_layout_of_its_route_network_alone() {
        let model = probe_world::WorldModel::from_json(include_str!(
            "../../../deploy/examples/demo-world.ir.json"
        ))
        .expect("demo world");
        let layout_of = |model: &probe_world::WorldModel, hash: Option<&str>, map: &str| {
            let mut rt = runtime();
            rt.install_world(crate::world_install::world_install(
                model,
                hash.map(str::to_owned),
                map,
            ));
            rt.layout()
                .cloned()
                .expect("an installed world has a layout")
        };
        let base = layout_of(&model, Some("h1"), "m1");

        let mut station_work = model.clone();
        station_work.semantic.equipments.pop();
        station_work.semantic.ports.clear();
        assert!(!model.semantic.equipments.is_empty());
        assert_eq!(
            layout_of(&station_work, Some("h2"), "m1"),
            base,
            "equipment and ports are not in the layout"
        );

        let mut moved = model.clone();
        moved.navigation.route_nodes[0].position.y += 0.5;
        moved.build_route_graph();
        assert_ne!(layout_of(&moved, Some("h3"), "m1").hash, base.hash);

        let boot = layout_of(&model, None, crate::world_install::BOOT_WORLD_MAP);
        assert_eq!(boot.map, crate::world_install::BOOT_WORLD_MAP);
        assert_ne!(boot.hash, base.hash, "the map is part of the bundle");
    }

    /// A mission that has not started does not hold a swap back: it starts on
    /// the new world.
    #[tokio::test]
    async fn a_waiting_mission_does_not_hold_the_swap_back() {
        let mut rt = runtime();
        rt.install_world(demo_world("h1"));
        rt.submit_mission(nav_mission()).expect("submit");
        assert_eq!(rt.install_world(demo_world("h2")), WorldOutcome::Installed);
        assert_eq!(rt.world_hash(), Some("h2"));
    }

    /// Work under way reserves the swap; asking for the running world again
    /// withdraws it (the latest word wins).
    #[tokio::test]
    async fn work_under_way_reserves_the_swap_and_the_latest_word_wins() {
        let mut rt = runtime();
        rt.install_world(demo_world("h1"));
        rt.core.submit_mission(nav_mission()).expect("submit");
        let robot = Uuid::new_v4();
        let decision = rt.core.begin_tick(&[crate::fleet_core::RobotInput {
            robot_id: robot,
            serial_number: None,
            capabilities: nav_caps(),
            available: true,
            silent: false,
            settling: false,
            carried_off: false,
            link: crate::session::LinkMarks::default(),
            signal: None,
            tripped: false,
            battery: 1.0,
            battery_said: true,
            // On the demo world's `N-WH-N`: a robot off the graph gets no work.
            position: (14.0, 30.0),
            localized: true,
            last_place: None,
            placing: crate::place_check::Placing::default(),
            paused: false,
            task_events: Vec::new(),
            reported_task: None,
            reported_executing: None,
            answered: None,
            route_next: None,
            drive: crate::drive_shadow::DriveNow::default(),
            release: None,
            held_route: None,
            route_answers: Vec::new(),
            speed_cap: None,
            theta: 0.0,
            run_state: RobotRunState::Idle,
            reported_mission: None,
            reported_completed: Vec::new(),
            reported_alarms: Vec::new(),
            frame_alarms: Vec::new(),
            reported_fault: RobotFaultState::None,
            reported_load: None,
            reported_slot_loads: Vec::new(),
            last_scan: None,
            doors_left_open: Vec::new(),
            system_reset_refusals: Vec::new(),
            heard: true,
            ending_for_system_reset: false,
            awaits_route: false,
            work_left: false,
            field_violation: false,
            automatic: true,
            mode_unsaid: false,
            longer_side_m: None,
            model_id: None,
            handover: crate::robot_handover::HandoverInput::default(),
            footprint: None,
        }]);
        rt.core
            .confirm_dispatch(decision.dispatches[0].task_uuid, robot);

        assert_eq!(
            rt.install_world(demo_world("h2")),
            WorldOutcome::Reserved {
                missions: 1,
                charging: 0
            }
        );
        let status = rt.world_status();
        assert_eq!(status.current.as_deref(), Some("h1"));
        assert_eq!(status.reserved_hash.as_deref(), Some("h2"));
        assert_eq!(status.blockers.missions.len(), 1);

        assert_eq!(rt.install_world(demo_world("h1")), WorldOutcome::Unchanged);
        assert!(!rt.world_status().reserved, "withdrawn");
    }

    /// A stop with nothing running lets the solution go at once: its roster is
    /// withdrawn, Solution hears of it, and the next solution may start.
    #[tokio::test]
    async fn a_stop_with_nothing_running_releases_the_solution_at_once() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut rt = runtime().with_signal_sink(tx);
        let robot = Uuid::new_v4();
        let adapter = StubAdapter::new(StubAdapterConfig::new(robot, nav_caps(), 1));
        rt.register_robot(RobotSession::new(Box::new(adapter)).with_serial_number("SIM-01"));
        let mut caps = nav_caps();
        caps.add(capability::LOAD_HANDLING);
        rt.apply_robot_roster(
            "sol-1",
            vec![RobotDeclaration {
                serial_number: "SIM-01".to_string(),
                robot_id: robot,
                capabilities: caps,
                longer_side_m: None,
                deviation: None,
                drive: crate::drive_settings::ModelDrive::default(),
                settings: crate::robot_settings::DeclaredSettings::default(),
                slots: Vec::new(),
                model_id: None,
                footprint: None,
            }],
            None,
        );

        let outcome = rt.stop_for_solution("sol-1", false, None).await;
        assert!(outcome.released);
        assert_eq!(
            rx.try_recv().ok(),
            Some(FleetSignal::Released {
                solution_id: "sol-1".to_owned()
            })
        );
        assert!(
            !rt.handles[0].capabilities.has(capability::LOAD_HANDLING),
            "the solution's declarations are withdrawn"
        );
        assert!(rt.begin_service("sol-2").is_ok());
    }

    /// While the work a stopping solution started still runs, the next solution
    /// may not start.
    #[tokio::test]
    async fn a_new_solution_waits_while_the_last_one_drains() {
        let mut rt = runtime();
        rt.install_world(demo_world("h1"));
        rt.core.submit_mission(nav_mission()).expect("submit");
        let robot = Uuid::new_v4();
        let mut on_node = RobotInput {
            robot_id: robot,
            serial_number: None,
            capabilities: nav_caps(),
            available: true,
            silent: false,
            settling: false,
            carried_off: false,
            link: crate::session::LinkMarks::default(),
            signal: None,
            tripped: false,
            battery: 1.0,
            battery_said: true,
            position: (14.0, 30.0),
            localized: true,
            last_place: None,
            placing: crate::place_check::Placing::default(),
            paused: false,
            task_events: Vec::new(),
            reported_task: None,
            reported_executing: None,
            answered: None,
            route_next: None,
            drive: crate::drive_shadow::DriveNow::default(),
            release: None,
            held_route: None,
            route_answers: Vec::new(),
            speed_cap: None,
            theta: 0.0,
            run_state: RobotRunState::Idle,
            reported_mission: None,
            reported_completed: Vec::new(),
            reported_alarms: Vec::new(),
            frame_alarms: Vec::new(),
            reported_fault: RobotFaultState::None,
            reported_load: None,
            reported_slot_loads: Vec::new(),
            last_scan: None,
            doors_left_open: Vec::new(),
            system_reset_refusals: Vec::new(),
            heard: true,
            ending_for_system_reset: false,
            awaits_route: false,
            work_left: false,
            field_violation: false,
            automatic: true,
            mode_unsaid: false,
            longer_side_m: None,
            model_id: None,
            handover: crate::robot_handover::HandoverInput::default(),
            footprint: None,
        };
        let task = rt
            .core
            .begin_tick(std::slice::from_ref(&on_node))
            .dispatches[0]
            .task_uuid;
        rt.core.confirm_dispatch(task, robot);
        on_node.available = false;

        let outcome = rt.stop_for_solution("sol-1", false, None).await;
        assert!(!outcome.released);
        assert_eq!(outcome.blocking_missions.len(), 1);
        assert!(
            rt.begin_service("sol-2").is_err(),
            "sol-1 is still stopping"
        );
    }

    /// The previous solution's stop arriving after the next one started (a stop
    /// worker's stale ask) lets that solution go and leaves the next one serving.
    #[tokio::test]
    async fn a_late_stop_from_the_previous_solution_leaves_the_next_serving() {
        let mut rt = runtime();
        rt.install_world(demo_world("h1"));
        assert!(rt.stop_for_solution("sol-1", false, None).await.released);
        rt.begin_service("sol-2").expect("sol-2 starts");
        let mission = nav_mission();
        let pending = mission.id();
        rt.core.submit_mission(mission).expect("submit");

        let outcome = rt.stop_for_solution("sol-1", false, None).await;
        assert!(outcome.released, "sol-1 was let go already");
        assert!(!rt.core.is_stopping(), "sol-2 still takes orders");
        assert!(
            rt.core
                .missions()
                .iter()
                .any(|m| m.id() == pending && !m.state().is_terminal()),
            "sol-2's work is not cancelled"
        );
    }

    /// The lines of an order's work name the solution it was for, those written once that
    /// has stopped too: the last work of a stop ends as it is let go.
    #[tokio::test]
    async fn the_lines_of_work_name_the_solution_that_was_served() {
        fn solutions(rt: &mut FleetRuntime) -> Vec<Option<String>> {
            let offer = rt.ledger_offer(|stamps| stamps.iter().map(|(order, _)| *order).collect());
            let lines = offer.rows.into_iter().flat_map(|row| row.moves);
            lines.map(|line| line.solution_id).collect()
        }
        let mut rt = runtime();
        *rt.core = crate::fleet_core::core_with_a_use();
        assert_eq!(solutions(&mut rt), [None, None]);
        rt.begin_service("sol-1").expect("it starts");
        let named = vec![Some("sol-1".to_owned()); 2];
        assert_eq!(solutions(&mut rt), named);
        assert!(rt.stop_for_solution("sol-1", false, None).await.released);
        assert_eq!(rt.run_state().serving_solution, None);
        assert_eq!(solutions(&mut rt), named);
    }

    /// Two solutions on one fleet: the one a later start superseded stops without
    /// touching the work or the robots of the one the fleet serves — even
    /// immediately.
    #[tokio::test]
    async fn a_superseded_solution_stops_without_stopping_the_fleet() {
        let mut rt = runtime();
        rt.install_world(demo_world("h1"));
        let (of_a, of_b) = (Uuid::new_v4(), Uuid::new_v4());
        let adapter = StubAdapter::new(StubAdapterConfig::new(of_b, nav_caps(), 1));
        rt.register_robot(RobotSession::new(Box::new(adapter)).with_serial_number("SIM-01"));
        let declare = |robot_id: Uuid, serial: &str| {
            let mut caps = nav_caps();
            caps.add(capability::LOAD_HANDLING);
            vec![RobotDeclaration {
                serial_number: serial.to_string(),
                robot_id,
                capabilities: caps,
                longer_side_m: None,
                deviation: None,
                drive: crate::drive_settings::ModelDrive::default(),
                settings: crate::robot_settings::DeclaredSettings::default(),
                slots: Vec::new(),
                model_id: None,
                footprint: None,
            }]
        };
        rt.apply_robot_roster("sol-a", declare(of_a, "SIM-A"), None);
        rt.begin_service("sol-a").expect("sol-a starts");
        rt.apply_robot_roster("sol-b", declare(of_b, "SIM-01"), None);
        rt.begin_service("sol-b").expect("sol-b starts");
        let mission = nav_mission();
        let pending = mission.id();
        rt.core.submit_mission(mission).expect("submit");

        let outcome = rt.stop_for_solution("sol-a", true, None).await;
        assert!(outcome.released);
        assert!(!rt.core.is_stopping(), "sol-b still takes orders");
        assert!(
            !rt.estop_latch().is_engaged(),
            "a stop the fleet does not take latches nothing"
        );
        assert!(
            rt.core
                .missions()
                .iter()
                .any(|m| m.id() == pending && !m.state().is_terminal()),
            "sol-b's work is not cancelled"
        );
        assert!(!rt.rosters["sol-a"].declarations.contains_key(&of_a));
        assert!(
            rt.handles[0].capabilities.has(capability::LOAD_HANDLING),
            "sol-b's declarations stay"
        );

        let outcome = rt.stop_for_solution("sol-b", false, None).await;
        assert!(rt.core.is_stopping(), "the served solution stops the fleet");
        assert!(outcome.released, "nothing had started");
    }

    /// A solution the fleet has let go takes its payload declaration with it: what
    /// it declared is not judged against, and its exposure limits are not applied
    /// to the next solution's payloads.
    #[tokio::test]
    async fn a_solution_let_go_takes_its_payload_declaration_with_it() {
        use crate::drive_settings::{Catalog, CatalogPayload};
        let declares = |name: &str, exposure: u64| {
            Catalog::from([(
                name.to_owned(),
                CatalogPayload {
                    max_exposure_secs: Some(exposure),
                    ..CatalogPayload::default()
                },
            )])
        };
        let mut rt = runtime();
        rt.set_payload_catalog("sol-a", declares("wafer", 60));
        rt.begin_service("sol-a").expect("sol-a starts");
        rt.set_payload_catalog("sol-b", declares("tray", 30));
        rt.begin_service("sol-b").expect("sol-b starts");
        assert_eq!(rt.core.payload_facts().max_exposure_secs("wafer"), Some(60));

        // A stop of a solution the fleet no longer serves lets it go.
        assert!(rt.stop_for_solution("sol-a", false, None).await.released);
        let facts = rt.core.payload_facts();
        assert!(facts.unknown("wafer"), "sol-a's declaration is gone");
        assert_eq!(facts.max_exposure_secs("tray"), Some(30));

        // The served solution's stop settles, and its declaration goes too: no
        // solution declares, so no payload type is judged.
        assert!(rt.stop_for_solution("sol-b", false, None).await.released);
        assert!(rt.core.payload_facts().declared.is_none());

        // A later solution declaring the same name gets its own limit.
        rt.set_payload_catalog("sol-c", declares("wafer", 300));
        rt.begin_service("sol-c").expect("sol-c starts");
        assert_eq!(
            rt.core.payload_facts().max_exposure_secs("wafer"),
            Some(300)
        );
    }

    /// A robot is asked to read a type's identifier only where the type is tracked by
    /// instance and names a way to read it this fleet knows.
    #[tokio::test]
    async fn a_payload_type_is_read_only_when_tracked_with_a_way_to_read_it() {
        use crate::drive_settings::{Catalog, CatalogPayload};
        use probe_fleet_interface::ScanSource;
        let mut rt = runtime();
        rt.begin_service("sol-1").expect("sol-1 starts");
        for (tracking, rule, read) in [
            (true, Some("barcode"), Some(ScanSource::Barcode)),
            (true, Some("rfid"), Some(ScanSource::Rfid)),
            (false, Some("barcode"), None),
            (true, Some("none"), None),
            (true, None, None),
            (true, Some("hologram"), None),
        ] {
            rt.set_payload_catalog(
                "sol-1",
                Catalog::from([(
                    "wafer".to_owned(),
                    CatalogPayload {
                        instance_tracking: tracking,
                        label_rule: rule.map(str::to_owned),
                        ..CatalogPayload::default()
                    },
                )]),
            );
            let declared = rt.core.payload_facts().declared.as_ref().expect("declared");
            assert_eq!(declared["wafer"].scan_by, read, "{tracking} {rule:?}");
        }
    }

    /// A payload type whose `on_cancel` is a word the fleet does not know is left to
    /// the site's policy, and the alarm of ignored options names it beside the
    /// policy's own unknown keys, for as long as each is there.
    #[tokio::test]
    async fn a_payload_types_unknown_word_is_left_to_the_policy_and_named() {
        use crate::drive_settings::{Catalog, CatalogPayload};
        use crate::site_policy::AppliedPolicy;
        let says = |word: Option<&str>| {
            Catalog::from([(
                "wafer".to_owned(),
                CatalogPayload {
                    on_cancel: word.map(str::to_owned),
                    ..CatalogPayload::default()
                },
            )])
        };
        let named = |rt: &FleetRuntime| {
            rt.active_alarms()
                .find(|a| a.code.as_str() == POLICY_KEYS_IGNORED_CODE)
                .map(|a| a.params["keys"].clone())
        };
        let read = |rt: &FleetRuntime| rt.core.payload_facts().on_cancel("wafer");
        let mut rt = runtime();
        rt.set_payload_catalog("sol-1", says(Some("ask_first")));
        rt.apply_policy(AppliedPolicy::read(r#"{"chrage": {}}"#).unwrap());
        rt.begin_service("sol-1").expect("sol-1 starts");
        assert_eq!(read(&rt), None);
        assert_eq!(
            named(&rt).as_deref(),
            Some("chrage, wafer.on_cancel=ask_first")
        );

        rt.set_payload_catalog("sol-1", says(Some("accept_hold")));
        assert_eq!(read(&rt), Some(LadenCancel::AcceptHold));
        assert_eq!(named(&rt).as_deref(), Some("chrage"));

        rt.set_payload_catalog("sol-1", says(Some("ask_first")));
        rt.apply_policy(AppliedPolicy::read("").unwrap());
        assert_eq!(named(&rt).as_deref(), Some("wafer.on_cancel=ask_first"));
        rt.set_payload_catalog("sol-1", says(None));
        assert_eq!(named(&rt), None);
    }

    /// So with what becomes of a wrong payload, and the words of one type are all named.
    #[tokio::test]
    async fn an_unknown_word_for_a_wrong_payload_is_left_to_the_policy_and_named() {
        use crate::drive_settings::{Catalog, CatalogPayload};
        let mut rt = runtime();
        let mut says = |on_mismatch: &str, carry_unread| {
            let wafer = CatalogPayload {
                on_cancel: Some("ask_first".to_owned()),
                on_mismatch: Some(on_mismatch.to_owned()),
                carry_unread,
                ..CatalogPayload::default()
            };
            rt.set_payload_catalog("sol-1", Catalog::from([("wafer".to_owned(), wafer)]));
            let facts = rt.core.payload_facts();
            let read = (facts.on_mismatch("wafer"), facts.carries_unread("wafer"));
            let mut alarms = rt.active_alarms();
            let ignored = alarms.find(|a| a.code.as_str() == POLICY_KEYS_IGNORED_CODE);
            (read, ignored.map(|a| a.params["keys"].clone()))
        };
        let (read, named) = says("tidy_up", false);
        assert_eq!(read, (None, false));
        let both = "wafer.on_cancel=ask_first, wafer.on_mismatch=tidy_up";
        assert_eq!(named.as_deref(), Some(both));
        let (read, named) = says("put_away", true);
        assert_eq!(read, (Some(OnMismatch::PutAway), true));
        assert_eq!(named.as_deref(), Some("wafer.on_cancel=ask_first"));
    }

    /// Two solutions that both declare one payload name: the one the fleet
    /// serves is judged by, whichever sorts last, and the other's takes over
    /// when the service moves to it.
    #[tokio::test]
    async fn the_served_solutions_payload_declaration_wins_a_name_clash() {
        use crate::drive_settings::{Catalog, CatalogPayload};
        let declares = |exposure: u64| {
            Catalog::from([(
                "wafer".to_owned(),
                CatalogPayload {
                    max_exposure_secs: Some(exposure),
                    ..CatalogPayload::default()
                },
            )])
        };
        let mut rt = runtime();
        rt.set_payload_catalog("sol-a", declares(60));
        rt.begin_service("sol-a").expect("sol-a starts");
        // The successor declares before the fleet lets sol-a go.
        rt.set_payload_catalog("sol-b", declares(300));
        assert_eq!(
            rt.core.payload_facts().max_exposure_secs("wafer"),
            Some(60),
            "the served solution's limit applies"
        );

        rt.begin_service("sol-b").expect("sol-b starts");
        assert_eq!(
            rt.core.payload_facts().max_exposure_secs("wafer"),
            Some(300),
            "the limit follows the service"
        );
    }

    fn nav_mission() -> Mission {
        let task = Task::new("navigate").with_capability(capability::NAVIGATION);
        let dag = TaskDag::new(vec![task]).unwrap();
        Mission::new(MissionSpec::new("m"), dag)
    }

    /// The commissioned declaration wins over what the adapter reports, in both
    /// orders — commissioning and connection have no fixed sequence (ADR-038).
    #[tokio::test]
    async fn declared_capabilities_override_what_the_adapter_reports() {
        let id = Uuid::new_v4();
        let declaration = || {
            let mut caps = Capabilities::new();
            caps.add(capability::NAVIGATION);
            caps.add(capability::LOAD_HANDLING);
            vec![RobotDeclaration {
                serial_number: "SIM-01".to_string(),
                robot_id: id,
                capabilities: caps,
                longer_side_m: None,
                deviation: None,
                drive: crate::drive_settings::ModelDrive::default(),
                settings: crate::robot_settings::DeclaredSettings::default(),
                slots: Vec::new(),
                model_id: None,
                footprint: None,
            }]
        };
        let session = || {
            let adapter = StubAdapter::new(StubAdapterConfig::new(id, nav_caps(), 1));
            RobotSession::new(Box::new(adapter)).with_serial_number("SIM-01")
        };

        // Declared first, then connected.
        let mut declared_first = runtime();
        assert_eq!(
            declared_first
                .apply_robot_roster("sol-1", declaration(), None)
                .reached,
            0
        );
        declared_first.register_robot(session());
        assert!(
            declared_first.handles[0]
                .capabilities
                .has(capability::LOAD_HANDLING)
        );

        // Connected first, then declared.
        let mut connected_first = runtime();
        connected_first.register_robot(session());
        assert!(
            !connected_first.handles[0]
                .capabilities
                .has(capability::LOAD_HANDLING)
        );
        assert_eq!(
            connected_first
                .apply_robot_roster("sol-1", declaration(), None)
                .reached,
            1
        );
        assert!(
            connected_first.handles[0]
                .capabilities
                .has(capability::LOAD_HANDLING)
        );
    }

    fn declare(serial: &str, robot_id: Uuid, ids: &[&str]) -> Vec<RobotDeclaration> {
        let mut capabilities = Capabilities::new();
        for id in ids {
            capabilities.add(*id);
        }
        vec![RobotDeclaration {
            serial_number: serial.to_string(),
            robot_id,
            capabilities,
            longer_side_m: None,
            deviation: None,
            drive: crate::drive_settings::ModelDrive::default(),
            settings: crate::robot_settings::DeclaredSettings::default(),
            slots: Vec::new(),
            model_id: None,
            footprint: None,
        }]
    }

    /// The declared channel caps what the declaration grants.
    #[tokio::test]
    async fn a_robot_without_the_conduit_channel_does_not_get_the_conduit_tier() {
        let mut runtime = runtime();
        let id = Uuid::new_v4();
        let adapter = StubAdapter::new(StubAdapterConfig::new(id, nav_caps(), 1));
        runtime.register_robot(RobotSession::new(Box::new(adapter)).with_serial_number("SIM-01"));

        let over_vda = [capability::VDA5050, capability::DAG_EXECUTION];
        runtime.apply_robot_roster("sol-1", declare("SIM-01", id, &over_vda), None);
        assert!(
            !runtime.handles[0]
                .capabilities
                .has(capability::DAG_EXECUTION)
        );

        let over_conduit = [capability::CONDUIT, capability::DAG_EXECUTION];
        runtime.apply_robot_roster("sol-1", declare("SIM-01", id, &over_conduit), None);
        assert!(
            runtime.handles[0]
                .capabilities
                .has(capability::DAG_EXECUTION)
        );
    }

    /// A declared channel with no robot behind it yet is what the serve layer
    /// connects; a robot declaring no channel is not listed.
    #[tokio::test]
    async fn declared_channels_without_a_robot_are_listed_for_connection() {
        use probe_fleet_interface::capability::Channel;
        let mut runtime = runtime();
        let id = Uuid::new_v4();
        let mut roster = declare("R-conduit", id, &[capability::CONDUIT]);
        roster.extend(declare("R-vda", Uuid::new_v4(), &[capability::VDA5050]));
        roster.extend(declare("R-none", Uuid::new_v4(), &[capability::NAVIGATION]));
        runtime.apply_robot_roster("sol-1", roster, None);

        let mut listed = runtime.unconnected_channels();
        listed.sort_by(|a, b| a.serial_number.cmp(&b.serial_number));
        let named: Vec<_> = listed
            .iter()
            .map(|r| (r.serial_number.as_str(), r.channel))
            .collect();
        assert_eq!(
            named,
            [("R-conduit", Channel::Conduit), ("R-vda", Channel::Vda5050)]
        );
        assert_eq!(listed[0].robot_id, id);

        let adapter = StubAdapter::new(StubAdapterConfig::new(id, nav_caps(), 1));
        runtime
            .register_robot(RobotSession::new(Box::new(adapter)).with_serial_number("R-conduit"));
        let remaining: Vec<_> = runtime
            .unconnected_channels()
            .iter()
            .map(|r| r.serial_number.clone())
            .collect();
        assert_eq!(
            remaining,
            ["R-vda"],
            "a registered robot is connected, and the others still wait"
        );

        // The same robot registered under another serial (the env override) is
        // connected too: a second channel would take over its broker session.
        let vda_id = listed[1].robot_id;
        let adapter = StubAdapter::new(StubAdapterConfig::new(vda_id, nav_caps(), 2));
        runtime.register_robot(RobotSession::new(Box::new(adapter)).with_serial_number("OTHER"));
        assert!(runtime.unconnected_channels().is_empty());
    }

    /// A robot id already registered keeps its one actor: a second session for
    /// it is refused, whatever serial it carries.
    #[tokio::test]
    async fn registering_an_existing_robot_id_keeps_one_actor() {
        let mut runtime = runtime();
        let id = Uuid::new_v4();
        let first = StubAdapter::new(StubAdapterConfig::new(id, nav_caps(), 1));
        runtime.register_robot(RobotSession::new(Box::new(first)).with_serial_number("R-1"));
        let second = StubAdapter::new(StubAdapterConfig::new(id, nav_caps(), 2));
        runtime.register_robot(RobotSession::new(Box::new(second)).with_serial_number("R-2"));

        assert_eq!(runtime.robot_count(), 1);
        assert_eq!(runtime.handles[0].serial_number.as_deref(), Some("R-1"));
    }

    /// A robot not heard from yet reaches the tick with no charge, not an empty
    /// battery: the charge alarms would stand at their highest grade until its
    /// first report.
    #[tokio::test]
    async fn a_robot_not_heard_from_has_no_charge_in_its_input() {
        let mut runtime = runtime();
        let sent = Arc::new(Mutex::new(Vec::new()));
        runtime.register_robot(RobotSession::new(Box::new(DeafPort::unheard(
            Uuid::new_v4(),
            sent,
        ))));
        assert!(!runtime.handles[0].latest_report().snapshot.reported);
        assert!(runtime.robot_states()[0].battery.is_nan());
    }

    /// The model's size rides the declaration to the robot's tick input, and a
    /// roster without it takes it away again.
    #[tokio::test]
    async fn a_declared_size_reaches_the_robot_input() {
        let mut runtime = runtime();
        let id = Uuid::new_v4();
        let adapter = StubAdapter::new(StubAdapterConfig::new(id, nav_caps(), 1));
        runtime.register_robot(RobotSession::new(Box::new(adapter)).with_serial_number("SIM-01"));
        let declare = |side| {
            vec![RobotDeclaration {
                serial_number: "SIM-01".to_string(),
                robot_id: id,
                capabilities: nav_caps(),
                longer_side_m: side,
                deviation: None,
                drive: crate::drive_settings::ModelDrive::default(),
                settings: crate::robot_settings::DeclaredSettings::default(),
                slots: Vec::new(),
                model_id: None,
                footprint: None,
            }]
        };

        runtime.apply_robot_roster("sol-1", declare(Some(0.9)), None);
        assert_eq!(runtime.robot_states()[0].longer_side_m, Some(0.9));

        runtime.apply_robot_roster("sol-1", declare(None), None);
        assert_eq!(runtime.robot_states()[0].longer_side_m, None);
    }

    /// A robot that registered without a serial is reached by its id like any
    /// other, and takes the roster's name.
    #[tokio::test]
    async fn a_robot_registered_without_a_serial_is_reached_by_its_id() {
        let mut runtime = runtime();
        let id = Uuid::new_v4();
        let adapter = StubAdapter::new(StubAdapterConfig::new(id, nav_caps(), 1));
        runtime.register_robot(RobotSession::new(Box::new(adapter)));

        let mut caps = Capabilities::new();
        caps.add(capability::LOAD_HANDLING);
        let outcome = runtime.apply_robot_roster(
            "sol-1",
            vec![RobotDeclaration {
                serial_number: "SIM-01".to_string(),
                robot_id: id,
                capabilities: caps,
                longer_side_m: None,
                deviation: None,
                drive: crate::drive_settings::ModelDrive::default(),
                settings: crate::robot_settings::DeclaredSettings::default(),
                slots: Vec::new(),
                model_id: None,
                footprint: None,
            }],
            None,
        );
        assert_eq!(outcome.reached, 1);
        assert!(
            runtime.handles[0]
                .capabilities
                .has(capability::LOAD_HANDLING)
        );
        assert_eq!(runtime.handles[0].serial_number(), Some("SIM-01"));
    }

    /// A roster is the whole set, so a robot that stops appearing has had its
    /// declaration withdrawn — and the robot falls back to what its adapter
    /// reports, which is where it stood before anyone commissioned it.
    ///
    /// It is *not* deregistered. Absence from this solution's roster and
    /// inability to work here are different facts (ADR-039 ③): a unit lent from
    /// another floor is absent and working.
    #[tokio::test]
    async fn a_robot_that_leaves_the_roster_loses_its_declaration_not_its_registration() {
        let mut runtime = runtime();
        let id = Uuid::new_v4();
        let adapter = StubAdapter::new(StubAdapterConfig::new(id, nav_caps(), 1));
        runtime.register_robot(RobotSession::new(Box::new(adapter)).with_serial_number("SIM-01"));

        // The adapter reports navigation; the operator declares more.
        let mut declared_caps = nav_caps();
        declared_caps.add(capability::LOAD_HANDLING);
        let declared = runtime.apply_robot_roster(
            "sol-1",
            vec![RobotDeclaration {
                serial_number: "SIM-01".to_string(),
                robot_id: id,
                capabilities: declared_caps,
                longer_side_m: None,
                deviation: None,
                drive: crate::drive_settings::ModelDrive::default(),
                settings: crate::robot_settings::DeclaredSettings::default(),
                slots: Vec::new(),
                model_id: None,
                footprint: None,
            }],
            None,
        );
        assert_eq!((declared.added, declared.reached), (1, 1));
        assert!(
            runtime.handles[0]
                .capabilities
                .has(capability::LOAD_HANDLING)
        );

        let withdrawn = runtime.apply_robot_roster("sol-1", Vec::new(), None);
        assert_eq!(withdrawn.removed, 1);
        assert_eq!(runtime.robot_count(), 1);
        assert!(
            !runtime.handles[0]
                .capabilities
                .has(capability::LOAD_HANDLING)
        );
        assert!(runtime.handles[0].capabilities.has(capability::NAVIGATION));
    }

    /// The place a restart read back of a robot not heard since is kept for it while a
    /// roster names the robot, and not once people took it off.
    #[tokio::test]
    async fn a_place_read_back_goes_with_the_robots_declaration() {
        let mut runtime = runtime();
        let id = Uuid::new_v4();
        runtime.restore(crate::persist::FleetPersistSnapshot {
            fleet_state: vec![crate::persist::FleetStateRow {
                robot_id: id,
                kind: "last_place".to_owned(),
                body: serde_json::json!({"x": 4.0, "y": 2.0}),
            }],
            ..crate::persist::FleetPersistSnapshot::default()
        });
        let adapter = StubAdapter::new(StubAdapterConfig::new(id, nav_caps(), 1));
        runtime.register_robot(RobotSession::new(Box::new(adapter)).with_serial_number("R-1"));
        let mut placed = |roster: Vec<RobotDeclaration>| {
            runtime.apply_robot_roster("sol-1", roster, None);
            let robot = &runtime.robot_states()[0];
            assert!(!robot.heard);
            robot.place()
        };
        let declared = declare("R-1", id, &[capability::NAVIGATION]);
        assert_eq!(placed(declared), Some((4.0, 2.0)));
        assert_eq!(placed(Vec::new()), None);
    }

    /// So is where it said it was, not believed by the run before. What it says itself
    /// stands over that.
    #[tokio::test]
    async fn where_a_robot_said_it_was_before_a_restart_is_kept_from_others_until_it_is_heard() {
        let mut runtime = runtime();
        let id = Uuid::new_v4();
        let place = serde_json::json!({"x": 4.0, "y": 2.0, "said": [9.0, 2.0]});
        runtime.restore(crate::persist::FleetPersistSnapshot {
            fleet_state: vec![crate::persist::FleetStateRow {
                robot_id: id,
                kind: "last_place".to_owned(),
                body: place,
            }],
            ..crate::persist::FleetPersistSnapshot::default()
        });
        let adapter = StubAdapter::new(StubAdapterConfig::new(id, nav_caps(), 1));
        runtime.register_robot(RobotSession::new(Box::new(adapter)).with_serial_number("R-1"));
        for (roster, kept) in [
            (declare("R-1", id, &[capability::NAVIGATION]), true),
            (Vec::new(), false),
            (declare("R-1", id, &[capability::NAVIGATION]), true),
        ] {
            runtime.apply_robot_roster("sol-1", roster, None);
            let inputs = runtime.robot_states();
            assert!(!inputs[0].heard);
            assert_eq!(inputs[0].placing.unsure, kept.then_some((9.0, 2.0)));
            assert_eq!(inputs[0].place(), kept.then_some((4.0, 2.0)));
            runtime.core.begin_tick(&inputs);
        }

        let mut heard = runtime.handles[0].latest_report().snapshot.clone();
        let idle = probe_fleet_interface::RobotRunState::Idle;
        let mut state = probe_fleet_interface::RobotStateUpdated::new(id, 0.0, 0.0, 0.0, idle);
        state.localized = false;
        heard.apply_checked(&state, Placing::default());
        let unsure = |snapshot: &RobotSnapshot| runtime.placing_of(snapshot).unsure;
        assert_eq!(unsure(&heard), Some((9.0, 2.0)), "it does not say where");
        (state.localized, state.x, state.y) = (true, 4.0, 2.0);
        heard.apply_checked(&state, Placing::default());
        assert_eq!(unsure(&heard), None, "it is where it was");
    }

    /// The way a restart read back of a robot not heard since is kept for it until people
    /// take it off the roster of the solution in service, before or after that starts. A
    /// solution that stops takes its roster along, and that says nothing of the robot.
    #[tokio::test]
    async fn a_way_read_back_goes_once_its_robot_is_taken_off_the_roster() {
        let id = Uuid::new_v4();
        let left_behind = || {
            let way = serde_json::json!({"task": Uuid::new_v4(), "route": ["A", "B"], "until": 1});
            crate::persist::FleetPersistSnapshot {
                fleet_state: vec![crate::persist::FleetStateRow {
                    robot_id: id,
                    kind: "unheard_way".to_owned(),
                    body: way,
                }],
                ..crate::persist::FleetPersistSnapshot::default()
            }
        };
        let read_back = || {
            let mut rt = runtime();
            rt.restore(left_behind());
            let adapter = StubAdapter::new(StubAdapterConfig::new(id, nav_caps(), 1));
            rt.register_robot(RobotSession::new(Box::new(adapter)).with_serial_number("R-1"));
            rt
        };
        // The robot's Actor has not run: the test leaves it no time to.
        let kept = |rt: &mut FleetRuntime| {
            let inputs = rt.robot_states();
            assert!(!inputs[0].heard);
            rt.core.begin_tick(&inputs);
            rt.settle_stop();
            rt.core.robots_held_for().count() == 1
        };
        let named = || declare("R-1", id, &[capability::NAVIGATION]);

        let mut rt = read_back();
        rt.apply_robot_roster("sol-1", named(), None);
        rt.begin_service("sol-1").expect("sol-1 starts");
        assert!(kept(&mut rt), "the roster names it");
        rt.stop_for_solution("sol-1", false, None).await;
        assert!(kept(&mut rt));
        assert!(rt.declared_capabilities.is_empty(), "the roster is gone");
        assert!(kept(&mut rt), "with its solution");
        rt.apply_robot_roster("sol-1", named(), None);
        rt.begin_service("sol-1").expect("sol-1 starts again");
        assert!(kept(&mut rt));
        rt.apply_robot_roster("sol-1", Vec::new(), None);
        assert!(!kept(&mut rt), "taken off");

        let mut rt = read_back();
        rt.apply_robot_roster("sol-1", declare("R-2", Uuid::new_v4(), &[]), None);
        assert!(kept(&mut rt), "no solution is in service");
        rt.begin_service("sol-1").expect("sol-1 starts");
        assert!(!kept(&mut rt), "taken off while the fleet was down");

        // The ledger is reached with the solution in service already.
        for on_the_roster in [true, false] {
            let mut rt = runtime();
            let roster = if on_the_roster {
                named()
            } else {
                declare("R-2", Uuid::new_v4(), &[])
            };
            rt.apply_robot_roster("sol-1", roster, None);
            rt.begin_service("sol-1").expect("sol-1 starts");
            rt.restore(left_behind());
            let inputs = rt.robot_states();
            rt.core.begin_tick(&inputs);
            assert_eq!(rt.core.robots_held_for().count() == 1, on_the_roster);
        }
    }

    /// The same hash twice does nothing — that is what lets master-data saves
    /// push broadly instead of working out which fleet each row touched.
    #[tokio::test]
    async fn the_same_snapshot_hash_is_a_no_op() {
        let mut runtime = runtime();
        let id = Uuid::new_v4();
        let roster = || {
            let mut caps = Capabilities::new();
            caps.add(capability::NAVIGATION);
            vec![RobotDeclaration {
                serial_number: "SIM-01".to_string(),
                robot_id: id,
                capabilities: caps,
                longer_side_m: None,
                deviation: None,
                drive: crate::drive_settings::ModelDrive::default(),
                settings: crate::robot_settings::DeclaredSettings::default(),
                slots: Vec::new(),
                model_id: None,
                footprint: None,
            }]
        };

        let first = runtime.apply_robot_roster("sol-1", roster(), Some("h1"));
        assert!(first.applied);
        assert_eq!(first.added, 1);

        let again = runtime.apply_robot_roster("sol-1", roster(), Some("h1"));
        assert!(!again.applied);
        assert_eq!((again.added, again.updated, again.removed), (0, 0, 0));

        // A new hash carrying the same content still applies — the hash is the
        // caller's claim about change, and counting is ours.
        let relabelled = runtime.apply_robot_roster("sol-1", roster(), Some("h2"));
        assert!(relabelled.applied);
        assert_eq!((relabelled.added, relabelled.updated), (0, 0));
    }

    /// `InitFleet` sends no hash, so it always applies — the fleet on the other
    /// end may be a fresh process that remembers nothing.
    #[tokio::test]
    async fn a_roster_without_a_hash_always_applies() {
        let mut runtime = runtime();
        let id = Uuid::new_v4();
        let roster = || {
            vec![RobotDeclaration {
                serial_number: "SIM-01".to_string(),
                robot_id: id,
                capabilities: Capabilities::new(),
                longer_side_m: None,
                deviation: None,
                drive: crate::drive_settings::ModelDrive::default(),
                settings: crate::robot_settings::DeclaredSettings::default(),
                slots: Vec::new(),
                model_id: None,
                footprint: None,
            }]
        };
        assert!(
            runtime
                .apply_robot_roster("sol-1", roster(), Some("h1"))
                .applied
        );
        assert!(runtime.apply_robot_roster("sol-1", roster(), None).applied);
        // …and having applied without one, the remembered hash is gone, so the
        // hash that was current before does not read as "already applied".
        assert!(
            runtime
                .apply_robot_roster("sol-1", roster(), Some("h1"))
                .applied
        );
    }

    /// Changing a declaration is not the same event as learning one; the
    /// operator's report separates them.
    #[tokio::test]
    async fn changed_declarations_count_as_updates_not_additions() {
        let mut runtime = runtime();
        let id = Uuid::new_v4();
        let with = |ids: &[&str]| {
            let mut caps = Capabilities::new();
            for id in ids {
                caps.add(*id);
            }
            vec![RobotDeclaration {
                serial_number: "SIM-01".to_string(),
                robot_id: id,
                capabilities: caps,
                longer_side_m: None,
                deviation: None,
                drive: crate::drive_settings::ModelDrive::default(),
                settings: crate::robot_settings::DeclaredSettings::default(),
                slots: Vec::new(),
                model_id: None,
                footprint: None,
            }]
        };

        assert_eq!(
            runtime
                .apply_robot_roster("sol-1", with(&["navigation"]), None)
                .added,
            1
        );

        let changed =
            runtime.apply_robot_roster("sol-1", with(&["navigation", "load_handling"]), None);
        assert_eq!((changed.added, changed.updated, changed.removed), (0, 1, 0));

        let same =
            runtime.apply_robot_roster("sol-1", with(&["navigation", "load_handling"]), None);
        assert_eq!((same.added, same.updated, same.removed), (0, 0, 0));
    }

    /// A site is divided among solutions (ADR-039 ③), and one fleet process
    /// serves several of them today. So "my list is now empty" must recall only
    /// the sender's robots — otherwise the first solution to save master data
    /// would strip every other one, which whole-snapshot replacement makes very
    /// easy to do by accident.
    #[tokio::test]
    async fn one_owners_empty_roster_leaves_another_owners_robots_declared() {
        let mut runtime = runtime();
        let (first, second) = (Uuid::new_v4(), Uuid::new_v4());
        for (id, serial) in [(first, "SIM-01"), (second, "SIM-02")] {
            let adapter = StubAdapter::new(StubAdapterConfig::new(id, nav_caps(), 1));
            runtime.register_robot(RobotSession::new(Box::new(adapter)).with_serial_number(serial));
        }
        let declaring = |robot_id: Uuid, serial: &str| {
            let mut caps = nav_caps();
            caps.add(capability::LOAD_HANDLING);
            vec![RobotDeclaration {
                serial_number: serial.to_string(),
                robot_id,
                capabilities: caps,
                longer_side_m: None,
                deviation: None,
                drive: crate::drive_settings::ModelDrive::default(),
                settings: crate::robot_settings::DeclaredSettings::default(),
                slots: Vec::new(),
                model_id: None,
                footprint: None,
            }]
        };

        runtime.apply_robot_roster("sol-1", declaring(first, "SIM-01"), None);
        runtime.apply_robot_roster("sol-2", declaring(second, "SIM-02"), None);

        // sol-2 gives up its last robot.
        let emptied = runtime.apply_robot_roster("sol-2", Vec::new(), None);
        assert_eq!(emptied.removed, 1);

        let of = |serial: &str| {
            runtime
                .handles
                .iter()
                .find(|h| h.serial_number() == Some(serial))
                .expect("registered")
                .capabilities
                .has(capability::LOAD_HANDLING)
        };
        assert!(
            of("SIM-01"),
            "sol-1's declaration must survive sol-2's recall"
        );
        assert!(!of("SIM-02"));
    }

    /// A roster of the one robot `id`, named `serial`, declaring every fact a
    /// roster carries.
    fn described(id: Uuid, serial: &str) -> Vec<RobotDeclaration> {
        let mut capabilities = nav_caps();
        capabilities.add(capability::LOAD_HANDLING);
        vec![RobotDeclaration {
            serial_number: serial.to_owned(),
            robot_id: id,
            capabilities,
            longer_side_m: Some(1.2),
            deviation: Some(probe_fleet_interface::DeviationLimits {
                path_mm: 500,
                heading_mrad: 785,
            }),
            drive: crate::drive_settings::ModelDrive {
                accepts: Some(std::collections::BTreeSet::from(["tote".to_owned()])),
                ..crate::drive_settings::ModelDrive::default()
            },
            settings: crate::robot_settings::DeclaredSettings::default(),
            slots: Vec::new(),
            model_id: Some("model-1".to_owned()),
            footprint: Some(crate::node_pairs::Footprint {
                length_m: 1.2,
                width_m: 0.8,
                field_side_margin_m: 0.3,
                field_front_margin_m: 0.5,
            }),
        }]
    }

    fn stub_session(id: Uuid, serial: &str) -> RobotSession {
        let adapter = StubAdapter::new(StubAdapterConfig::new(id, nav_caps(), 1));
        RobotSession::new(Box::new(adapter)).with_serial_number(serial)
    }

    /// [`stub_session`] standing at (`x`, `y`): a robot off the route network
    /// is given no work.
    fn stub_at(id: Uuid, serial: &str, (x, y): (f64, f64)) -> RobotSession {
        let config = StubAdapterConfig::new(id, nav_caps(), 1).with_position(x, y, 0.0);
        RobotSession::new(Box::new(StubAdapter::new(config))).with_serial_number(serial)
    }

    /// Declares `tote`, which the robot [`described`] takes, and `drum`, which
    /// it does not.
    fn declare_tote_and_drum(runtime: &mut FleetRuntime) {
        let payload = crate::drive_settings::CatalogPayload::default;
        runtime.set_payload_catalog(
            "sol-1",
            crate::drive_settings::Catalog::from([
                ("tote".to_owned(), payload()),
                ("drum".to_owned(), payload()),
            ]),
        );
    }

    /// A rename changes what a robot is called, not which robot it is.
    #[tokio::test]
    async fn a_renamed_robot_keeps_what_its_roster_declares() {
        let id = Uuid::new_v4();
        let mut runtime = runtime();
        declare_tote_and_drum(&mut runtime);
        runtime.register_robot(stub_session(id, "AMR-1"));
        runtime.apply_robot_roster("sol-1", described(id, "AMR-1"), None);
        let declared = |runtime: &FleetRuntime| {
            let input = runtime.robot_states().remove(0);
            (
                input.capabilities.has(capability::LOAD_HANDLING),
                input.longer_side_m,
                input.footprint,
                input.model_id.clone(),
                runtime.declared_settings.get(&id).cloned(),
                runtime.core.payload_facts().carries(input.robot_id, "drum"),
            )
        };
        let before = declared(&runtime);
        assert!(before.0 && before.4.is_some() && !before.5, "{before:?}");

        runtime.apply_robot_roster("sol-1", described(id, "AMR-2"), None);

        assert_eq!(declared(&runtime), before);
    }

    /// The roster names the robot it declares, connected before or after it,
    /// and the last name stays once the robot leaves the roster.
    #[tokio::test]
    async fn a_roster_renames_the_robot_it_declares() {
        let (connected, late) = (Uuid::new_v4(), Uuid::new_v4());
        let mut runtime = runtime();
        runtime.register_robot(stub_session(connected, "AMR-1"));
        runtime.apply_robot_roster("sol-1", described(connected, "AMR-1"), None);

        let mut roster = described(connected, "AMR-2");
        roster.extend(described(late, "AMR-9"));
        let outcome = runtime.apply_robot_roster("sol-1", roster, None);
        assert_eq!(runtime.handles[0].serial_number(), Some("AMR-2"));
        assert_eq!((outcome.added, outcome.updated, outcome.removed), (1, 1, 0));

        runtime.register_robot(stub_session(late, "AMR-OLD"));
        assert_eq!(runtime.handles[1].serial_number(), Some("AMR-9"));

        runtime.apply_robot_roster("sol-1", Vec::new(), None);
        assert_eq!(runtime.handles[0].serial_number(), Some("AMR-2"));
    }

    /// An order names a robot as master data calls it now.
    #[tokio::test]
    async fn an_order_names_a_renamed_robot_by_its_new_serial() {
        use crate::order::RejectionReason;
        use probe_host_interface::{HostOrder, OrderIntent};
        let id = Uuid::new_v4();
        let mut runtime = runtime();
        runtime.install_world(demo_world("h1"));
        runtime.register_robot(stub_session(id, "AMR-1"));
        runtime.apply_robot_roster("sol-1", described(id, "AMR-1"), None);
        runtime.apply_robot_roster("sol-1", described(id, "AMR-2"), None);
        ticks(&mut runtime).await;
        let to = |external: &str, robot: &str| {
            HostOrder::from_intent(
                external,
                OrderIntent::Move {
                    destination: "N-WH-N".to_owned(),
                    robot: Some(robot.to_owned()),
                },
            )
        };

        let old = runtime.submit_console_order(to("by-old", "AMR-1"));
        assert!(
            matches!(
                old,
                ProcessOutcome::Rejected {
                    reason: RejectionReason::UnknownRobot,
                    ..
                }
            ),
            "{old:?}"
        );
        let new = runtime.submit_console_order(to("by-new", "AMR-2"));
        assert!(matches!(new, ProcessOutcome::Accepted { .. }), "{new:?}");
    }

    /// A robot switched off stays off when its serial is corrected: it is off
    /// by its id.
    #[cfg(feature = "serve")]
    #[tokio::test]
    async fn a_switched_off_robot_stays_off_through_a_rename() {
        use probe_host_interface::{HostOrder, OrderIntent};
        let id = Uuid::new_v4();
        let mut runtime = runtime();
        runtime.install_world(demo_world("h1"));
        runtime.register_robot(stub_at(id, "AMR-1", (30.0, 21.0)));
        runtime.apply_robot_roster("sol-1", described(id, "AMR-1"), None);
        let off = id.to_string();
        let layer = || crate::overrides::Overrides::from_wire([("robot", off.as_str(), false)]);
        runtime.set_overrides(layer());

        runtime.apply_robot_roster("sol-1", described(id, "AMR-2"), None);
        runtime.set_overrides(layer());
        ticks(&mut runtime).await;
        runtime.submit_console_order(HostOrder::from_intent(
            "to-off",
            OrderIntent::Move {
                destination: "N-WH-N".to_owned(),
                robot: Some("AMR-2".to_owned()),
            },
        ));
        ticks(&mut runtime).await;

        let frame = crate::serve::build_update(&runtime, 0, Vec::new());
        assert_eq!(frame.robots[0].enabled, Some(false));
        assert_eq!(frame.robots[0].serial_number.as_deref(), Some("AMR-2"));
        assert_eq!(started_on(&mut runtime), Vec::<Uuid>::new(), "no new work");
        runtime.set_overrides(crate::overrides::Overrides::default());
        ticks(&mut runtime).await;
        assert_eq!(
            started_on(&mut runtime),
            [id],
            "switched on, it takes the work"
        );
        runtime.shutdown().await;
    }

    /// The robots the timeline says a task started on since the last call.
    fn started_on(runtime: &mut FleetRuntime) -> Vec<Uuid> {
        runtime
            .take_events()
            .iter()
            .filter_map(|e| match e {
                probe_event::ProbeEvent::TaskStarted { robot_id, .. } => {
                    Uuid::parse_str(robot_id).ok()
                }
                _ => None,
            })
            .collect()
    }

    /// A name the roster passes to another robot is that robot's alone: an order
    /// naming it goes there, not to the robot that held the name before.
    #[tokio::test]
    async fn a_name_passed_on_leaves_the_robot_that_held_it() {
        use probe_host_interface::{HostOrder, OrderIntent};
        let (gone, new, attached) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let mut runtime = runtime();
        runtime.install_world(demo_world("h1"));
        runtime.register_robot(stub_at(gone, "AMR-1", (52.0, 34.0)));
        runtime.register_robot(stub_at(new, "AMR-9", (30.0, 21.0)));
        runtime.register_robot(stub_at(attached, "AMR-7", (46.0, 8.0)));
        runtime.apply_robot_roster("sol-1", described(gone, "AMR-1"), None);

        let mut roster = described(new, "AMR-1");
        roster.extend(described(Uuid::new_v4(), "AMR-7"));
        runtime.apply_robot_roster("sol-1", roster, None);

        ticks(&mut runtime).await;
        runtime.submit_console_order(HostOrder::from_intent(
            "by-name",
            OrderIntent::Move {
                destination: "N-WH-N".to_owned(),
                robot: Some("AMR-1".to_owned()),
            },
        ));
        ticks(&mut runtime).await;
        assert_eq!(started_on(&mut runtime), [new]);
        assert_eq!(runtime.handles[0].serial_number(), None, "left the roster");
        assert_eq!(runtime.handles[1].serial_number(), Some("AMR-1"));
        assert_eq!(
            runtime.handles[2].serial_number(),
            None,
            "attached by itself"
        );
        runtime.shutdown().await;
    }

    /// A robot attaching with a name the roster has given another does not take
    /// it.
    #[tokio::test]
    async fn an_attaching_robot_does_not_take_a_name_the_roster_gave() {
        let (declared, attached) = (Uuid::new_v4(), Uuid::new_v4());
        let mut runtime = runtime();
        runtime.apply_robot_roster("sol-1", described(declared, "AMR-1"), None);

        runtime.register_robot(stub_session(attached, "AMR-1"));

        assert_eq!(runtime.handles[0].serial_number(), None);
        runtime.shutdown().await;
    }

    /// Two robots swapping names in one roster both take the other's.
    #[tokio::test]
    async fn two_robots_swap_names_in_one_roster() {
        let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
        let mut runtime = runtime();
        runtime.register_robot(stub_session(a, "AMR-1"));
        runtime.register_robot(stub_session(b, "AMR-2"));
        let roster = |first: &str, second: &str| {
            let mut roster = described(a, first);
            roster.extend(described(b, second));
            roster
        };
        runtime.apply_robot_roster("sol-1", roster("AMR-1", "AMR-2"), None);

        runtime.apply_robot_roster("sol-1", roster("AMR-2", "AMR-1"), None);

        assert_eq!(runtime.handles[0].serial_number(), Some("AMR-2"));
        assert_eq!(runtime.handles[1].serial_number(), Some("AMR-1"));
        runtime.shutdown().await;
    }

    /// The id is what a declaration is for: a robot that only shares the
    /// serial gets none of it, and does not stand in for the declared one.
    #[tokio::test]
    async fn a_declaration_reaches_only_the_robot_whose_id_it_names() {
        let (other, declared) = (Uuid::new_v4(), Uuid::new_v4());
        let mut runtime = runtime();
        runtime.register_robot(stub_session(other, "AMR-1"));
        let mut roster = described(declared, "AMR-1");
        roster[0].capabilities.add(capability::CONDUIT);

        let outcome = runtime.apply_robot_roster("sol-1", roster, None);

        assert_eq!(outcome.reached, 0);
        assert!(
            !runtime.handles[0]
                .capabilities
                .has(capability::LOAD_HANDLING)
        );
        let listed: Vec<Uuid> = runtime
            .unconnected_channels()
            .iter()
            .map(|r| r.robot_id)
            .collect();
        assert_eq!(listed, [declared]);
    }

    #[tokio::test]
    async fn stub_robot_completes_a_mission_through_the_runtime() {
        let robot_id = Uuid::new_v4();
        let adapter = StubAdapter::new(StubAdapterConfig::new(robot_id, nav_caps(), 42));

        let mut runtime = runtime();
        runtime.register_robot(RobotSession::new(Box::new(adapter)));
        runtime.submit_mission(nav_mission()).unwrap();
        assert_eq!(runtime.robot_count(), 1);

        // The Actor polls its port every DEFAULT_POLL_DT_MS; sleep a poll
        // period each iteration so the sync→async bridge actually advances
        // before each tick reads it.
        let poll = Duration::from_millis(DEFAULT_POLL_DT_MS + 10);
        let mut completed = false;
        for _ in 0..40 {
            tokio::time::sleep(poll).await;
            let report = runtime.tick().await;
            if report.missions_completed > 0 {
                completed = true;
                break;
            }
        }
        assert!(
            completed,
            "mission should complete through the async runtime"
        );

        let types: Vec<&str> = runtime
            .event_log()
            .events()
            .iter()
            .map(probe_event::ProbeEvent::type_name)
            .collect();
        assert!(types.contains(&"MissionStarted"));
        assert!(types.contains(&"MissionCompleted"));

        runtime.shutdown().await;
    }

    /// A port whose `dispatch` blocks its Actor until the test lets go, standing in
    /// for an adapter wedged on I/O. The Actor stops draining its command channel,
    /// so the channel fills.
    struct WedgedPort {
        robot_id: Uuid,
        caps: Capabilities,
        state_rx:
            Mutex<Option<std::sync::mpsc::Receiver<probe_fleet_interface::RobotStateUpdated>>>,
        event_rx: Mutex<Option<std::sync::mpsc::Receiver<RobotTaskEvent>>>,
        release: Mutex<std::sync::mpsc::Receiver<()>>,
        asked: Arc<std::sync::atomic::AtomicUsize>,
        _state_tx: std::sync::mpsc::Sender<probe_fleet_interface::RobotStateUpdated>,
        _event_tx: std::sync::mpsc::Sender<RobotTaskEvent>,
    }

    impl WedgedPort {
        fn new(release: std::sync::mpsc::Receiver<()>) -> Self {
            let robot_id = Uuid::new_v4();
            let (state_tx, state_rx) = std::sync::mpsc::channel();
            let (event_tx, event_rx) = std::sync::mpsc::channel();
            state_tx
                .send(probe_fleet_interface::RobotStateUpdated::new(
                    robot_id,
                    0.0,
                    0.0,
                    0.0,
                    probe_fleet_interface::RobotRunState::Idle,
                ))
                .unwrap();
            Self {
                robot_id,
                caps: nav_caps(),
                state_rx: Mutex::new(Some(state_rx)),
                event_rx: Mutex::new(Some(event_rx)),
                release: Mutex::new(release),
                asked: Arc::default(),
                _state_tx: state_tx,
                _event_tx: event_tx,
            }
        }
    }

    impl FleetInterfacePort for WedgedPort {
        own_channel_port!();
        fn dispatch(
            &mut self,
            _task: &TaskSpec,
        ) -> Result<probe_fleet_interface::AdapterAck, probe_fleet_interface::AdapterError>
        {
            self.asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            // Returns once the test drops the release sender.
            let _ = self.release.lock().unwrap().recv();
            Ok(probe_fleet_interface::AdapterAck::Accepted)
        }
        fn interrupt(
            &mut self,
            _interrupt: &Interrupt,
        ) -> Result<probe_fleet_interface::AdapterAck, probe_fleet_interface::AdapterError>
        {
            Ok(probe_fleet_interface::AdapterAck::Accepted)
        }
    }

    /// An Actor stuck in its port must not stall the tick: the dispatch it took
    /// is awaited across ticks, not sent again, and every tick still finishes.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_wedged_actor_does_not_stall_the_tick() {
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let port = WedgedPort::new(release_rx);

        let mut runtime = runtime();
        runtime.register_robot(RobotSession::new(Box::new(port)));
        runtime.submit_mission(nav_mission()).unwrap();
        first_reports(&runtime).await;

        for i in 0..COMMAND_BUFFER + 8 {
            let tick = tokio::time::timeout(Duration::from_secs(3), runtime.tick()).await;
            assert!(tick.is_ok(), "tick {i} stalled on a wedged Actor");
        }

        drop(release_tx);
    }

    /// A port that answers each dispatch only after `answer_after`, standing in
    /// for a robot slow to acknowledge, and counts the dispatches it was asked.
    /// Sending ahead, it returns from `send_dispatch` at once and the answer
    /// follows, as a network adapter does. It notes when an emergency stop
    /// reached it.
    struct SlowPort {
        robot_id: Uuid,
        caps: Capabilities,
        answer_after: Duration,
        asked: Arc<std::sync::atomic::AtomicUsize>,
        sends_ahead: bool,
        stopped_at: Arc<Mutex<Option<Instant>>>,
        state_rx:
            Mutex<Option<std::sync::mpsc::Receiver<probe_fleet_interface::RobotStateUpdated>>>,
        event_rx: Mutex<Option<std::sync::mpsc::Receiver<RobotTaskEvent>>>,
        _state_tx: std::sync::mpsc::Sender<probe_fleet_interface::RobotStateUpdated>,
        _event_tx: std::sync::mpsc::Sender<RobotTaskEvent>,
    }

    impl SlowPort {
        fn new(answer_after: Duration, asked: Arc<std::sync::atomic::AtomicUsize>) -> Self {
            let robot_id = Uuid::new_v4();
            let (state_tx, state_rx) = std::sync::mpsc::channel();
            let (event_tx, event_rx) = std::sync::mpsc::channel();
            state_tx
                .send(probe_fleet_interface::RobotStateUpdated::new(
                    robot_id,
                    0.0,
                    0.0,
                    0.0,
                    RobotRunState::Idle,
                ))
                .unwrap();
            Self {
                robot_id,
                caps: nav_caps(),
                answer_after,
                asked,
                sends_ahead: false,
                stopped_at: Arc::default(),
                state_rx: Mutex::new(Some(state_rx)),
                event_rx: Mutex::new(Some(event_rx)),
                _state_tx: state_tx,
                _event_tx: event_tx,
            }
        }

        fn sending_ahead(mut self) -> Self {
            self.sends_ahead = true;
            self
        }
    }

    impl FleetInterfacePort for SlowPort {
        own_channel_port!();
        fn dispatch(
            &mut self,
            _task: &TaskSpec,
        ) -> Result<probe_fleet_interface::AdapterAck, probe_fleet_interface::AdapterError>
        {
            self.asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            std::thread::sleep(self.answer_after);
            Ok(probe_fleet_interface::AdapterAck::Accepted)
        }
        fn send_dispatch(&mut self, task: &TaskSpec) -> probe_fleet_interface::DispatchReceipt {
            if !self.sends_ahead {
                return probe_fleet_interface::DispatchReceipt::answered(self.dispatch(task));
            }
            self.asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let (tx, rx) = std::sync::mpsc::channel();
            let answer_after = self.answer_after;
            std::thread::spawn(move || {
                std::thread::sleep(answer_after);
                let _ = tx.send(Ok(probe_fleet_interface::AdapterAck::Accepted));
            });
            probe_fleet_interface::DispatchReceipt::due(
                rx,
                Instant::now() + Duration::from_secs(10),
            )
        }
        fn interrupt(
            &mut self,
            interrupt: &Interrupt,
        ) -> Result<probe_fleet_interface::AdapterAck, probe_fleet_interface::AdapterError>
        {
            if matches!(interrupt, Interrupt::EmergencyStop) {
                self.stopped_at
                    .lock()
                    .unwrap()
                    .get_or_insert_with(Instant::now);
            }
            Ok(probe_fleet_interface::AdapterAck::Accepted)
        }
    }

    #[tokio::test]
    async fn a_window_saved_from_the_console_leaves_the_one_a_heard_robot_is_given() {
        let mut runtime = runtime();
        runtime.set_claim_window_ms(45_000);
        runtime.comms().apply_restart_claim_secs(1_800).unwrap();
        runtime.tick().await;
        assert_eq!(runtime.core.claim_windows_ms(), (1_800_000, 45_000));
        runtime.shutdown().await;
    }

    /// Robots slow to answer cost a tick one wait, not one each: the tick sends
    /// every dispatch it decided and then waits for the answers together.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn slow_answers_cost_a_tick_one_wait() {
        let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut runtime = runtime();
        for _ in 0..5 {
            let port = SlowPort::new(Duration::from_secs(2), Arc::clone(&asked));
            runtime.register_robot(RobotSession::new(Box::new(port)));
            runtime.submit_mission(nav_mission()).unwrap();
        }
        first_reports(&runtime).await;

        let deadline = Instant::now() + Duration::from_secs(5);
        while asked.load(std::sync::atomic::Ordering::SeqCst) < 5 {
            assert!(
                Instant::now() < deadline,
                "not every robot was sent its dispatch"
            );
            let started = Instant::now();
            runtime.tick().await;
            assert!(
                started.elapsed() < Duration::from_millis(120),
                "a tick took {:?} waiting on slow answers",
                started.elapsed()
            );
        }
        runtime.shutdown().await;
    }

    /// A dispatch whose answer has not come back is not sent again, and the
    /// acceptance that comes late still confirms the work.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_dispatch_is_sent_once_and_its_late_acceptance_holds() {
        let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut runtime = runtime();
        let port = SlowPort::new(Duration::from_millis(400), Arc::clone(&asked));
        runtime.register_robot(RobotSession::new(Box::new(port)));
        runtime.submit_mission(nav_mission()).unwrap();
        first_reports(&runtime).await;

        let mut confirmed = 0;
        for _ in 0..12 {
            confirmed += runtime.tick().await.dispatched;
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert_eq!(
            asked.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "sent again while awaited"
        );
        assert_eq!(confirmed, 1, "the late acceptance was dropped");
        runtime.shutdown().await;
    }

    /// The answer a test gives a dispatch, once it lets go.
    type HeldAnswer = std::sync::mpsc::Sender<
        Result<probe_fleet_interface::AdapterAck, probe_fleet_interface::AdapterError>,
    >;

    /// The dispatches a [`HeldAnswerPort`] took, each with its held answer.
    type HeldDispatches = Arc<Mutex<Vec<(Uuid, HeldAnswer)>>>;

    /// A port that sends ahead and holds each dispatch's answer until the test
    /// gives it, and lets the test report on the task meanwhile, as a robot
    /// whose reports overtake its answer.
    struct HeldAnswerPort {
        robot_id: Uuid,
        caps: Capabilities,
        sent: HeldDispatches,
        state_rx:
            Mutex<Option<std::sync::mpsc::Receiver<probe_fleet_interface::RobotStateUpdated>>>,
        event_rx: Mutex<Option<std::sync::mpsc::Receiver<RobotTaskEvent>>>,
        _state_tx: std::sync::mpsc::Sender<probe_fleet_interface::RobotStateUpdated>,
    }

    impl HeldAnswerPort {
        /// The port, where its dispatches land, and the sender of its reports.
        fn new() -> (
            Self,
            HeldDispatches,
            std::sync::mpsc::Sender<RobotTaskEvent>,
        ) {
            let robot_id = Uuid::new_v4();
            let (state_tx, state_rx) = std::sync::mpsc::channel();
            let (event_tx, event_rx) = std::sync::mpsc::channel();
            state_tx
                .send(probe_fleet_interface::RobotStateUpdated::new(
                    robot_id,
                    0.0,
                    0.0,
                    0.0,
                    RobotRunState::Idle,
                ))
                .unwrap();
            let sent = Arc::default();
            let port = Self {
                robot_id,
                caps: nav_caps(),
                sent: Arc::clone(&sent),
                state_rx: Mutex::new(Some(state_rx)),
                event_rx: Mutex::new(Some(event_rx)),
                _state_tx: state_tx,
            };
            (port, sent, event_tx)
        }

        /// A port whose state reports the test sends: the port, its robot,
        /// where its dispatches land and the sender of its state.
        fn reporting() -> (
            Self,
            Uuid,
            HeldDispatches,
            std::sync::mpsc::Sender<probe_fleet_interface::RobotStateUpdated>,
        ) {
            let robot_id = Uuid::new_v4();
            let (state_tx, state_rx) = std::sync::mpsc::channel();
            let (_event_tx, event_rx) = std::sync::mpsc::channel();
            let sent = Arc::default();
            let port = Self {
                robot_id,
                caps: nav_caps(),
                sent: Arc::clone(&sent),
                state_rx: Mutex::new(Some(state_rx)),
                event_rx: Mutex::new(Some(event_rx)),
                _state_tx: state_tx.clone(),
            };
            (port, robot_id, sent, state_tx)
        }
    }

    /// `robot`'s state report: on `executing` of `mission` when it names one,
    /// idle otherwise, having finished `completed` of that mission.
    fn state_report(
        robot: Uuid,
        executing: Option<Uuid>,
        mission: Option<Uuid>,
        completed: Vec<Uuid>,
    ) -> probe_fleet_interface::RobotStateUpdated {
        let run = if executing.is_some() {
            RobotRunState::Navigating
        } else {
            RobotRunState::Idle
        };
        let mut state = probe_fleet_interface::RobotStateUpdated::new(robot, 0.0, 0.0, 0.0, run);
        state.executing_task = executing;
        state.executing_mission = mission;
        state.completed_tasks = completed;
        state
    }

    impl FleetInterfacePort for HeldAnswerPort {
        own_channel_port!();
        fn dispatch(
            &mut self,
            _task: &TaskSpec,
        ) -> Result<probe_fleet_interface::AdapterAck, probe_fleet_interface::AdapterError>
        {
            unreachable!("the port sends ahead")
        }
        fn send_dispatch(&mut self, task: &TaskSpec) -> probe_fleet_interface::DispatchReceipt {
            let (tx, rx) = std::sync::mpsc::channel();
            self.sent.lock().unwrap().push((task.task_id, tx));
            probe_fleet_interface::DispatchReceipt::due(rx, Instant::now() + Duration::from_mins(1))
        }
        fn interrupt(
            &mut self,
            _interrupt: &Interrupt,
        ) -> Result<probe_fleet_interface::AdapterAck, probe_fleet_interface::AdapterError>
        {
            Ok(probe_fleet_interface::AdapterAck::Accepted)
        }
    }

    /// Ticks until `done` holds, failing after a few seconds.
    async fn tick_until(
        runtime: &mut FleetRuntime,
        what: &str,
        mut done: impl FnMut(&FleetRuntime, &TickReport) -> bool,
    ) {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let report = runtime.tick().await;
            if done(runtime, &report) {
                return;
            }
            assert!(Instant::now() < deadline, "{what}");
            tokio::time::sleep(Duration::from_millis(DEFAULT_POLL_DT_MS)).await;
        }
    }

    /// A robot whose answer to a dispatch is still to come gets no other work
    /// while another robot is free: a second mission's task queued behind the
    /// first could reach a robot that finished the first at once, and the
    /// robot, taking up the new mission, would start its finished list over
    /// before any tick read the first as done. The first then ends on the
    /// robot's report once its acceptance comes.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_robot_whose_answer_is_still_to_come_gets_no_other_work() {
        let (busy_port, busy, busy_sent, busy_state) = HeldAnswerPort::reporting();
        let (port, robot, sent, state) = HeldAnswerPort::reporting();
        let elsewhere = Uuid::new_v4();
        busy_state
            .send(state_report(busy, Some(elsewhere), None, vec![]))
            .unwrap();
        state.send(state_report(robot, None, None, vec![])).unwrap();
        let mut runtime = runtime();
        runtime.register_robot(RobotSession::new(Box::new(busy_port)));
        runtime.register_robot(RobotSession::new(Box::new(port)));
        runtime.submit_mission(nav_mission()).unwrap();
        runtime.submit_mission(nav_mission()).unwrap();
        first_reports(&runtime).await;
        tick_until(&mut runtime, "no work reached the robot", |_, _| {
            !sent.lock().unwrap().is_empty()
        })
        .await;
        let first = sent.lock().unwrap()[0].0;

        // The other robot comes free; a tick runs before the answer comes.
        busy_state
            .send(state_report(busy, None, None, vec![elsewhere]))
            .unwrap();
        tokio::time::sleep(Duration::from_millis(DEFAULT_POLL_DT_MS * 2)).await;
        runtime.tick().await;
        assert!(
            !runtime
                .awaited
                .iter()
                .any(|(task, w)| *task != first && w.robot_id == robot),
            "a second task was decided for the robot still to answer"
        );

        // The robot takes the first and finishes it at once.
        let (_, answer) = sent.lock().unwrap().remove(0);
        answer
            .send(Ok(probe_fleet_interface::AdapterAck::Accepted))
            .unwrap();
        let mission = runtime
            .core
            .missions()
            .iter()
            .find(|m| m.dag().task(crate::TaskId::from_uuid(first)).is_some())
            .map(|m| m.id().as_uuid());
        state
            .send(state_report(robot, None, mission, vec![first]))
            .unwrap();
        tokio::time::sleep(Duration::from_millis(DEFAULT_POLL_DT_MS * 2)).await;
        tick_until(&mut runtime, "the finished task never ended", |rt, _| {
            rt.core.missions().iter().any(|m| {
                m.dag()
                    .task(crate::TaskId::from_uuid(first))
                    .is_some_and(|t| t.state() == crate::task::TaskState::Completed)
            })
        })
        .await;

        // Answers still held would keep the actors waiting out their receipts.
        busy_sent.lock().unwrap().clear();
        sent.lock().unwrap().clear();
        runtime.shutdown().await;
    }

    /// A tick that has a robot's answer has it from the robot's report too, whenever the
    /// Actor next polls: read without it, the report would say the robot is off the work.
    #[tokio::test]
    async fn an_answer_the_tick_has_is_in_the_robots_report() {
        let (port, robot, sent, state) = HeldAnswerPort::reporting();
        state.send(state_report(robot, None, None, vec![])).unwrap();
        let mut runtime = runtime();
        runtime.register_robot(RobotSession::new(Box::new(port)));
        runtime.submit_mission(nav_mission()).unwrap();
        tick_until(&mut runtime, "no work reached the robot", |_, _| {
            !sent.lock().unwrap().is_empty()
        })
        .await;
        let (task, answer) = sent.lock().unwrap().remove(0);
        answer
            .send(Ok(probe_fleet_interface::AdapterAck::Accepted))
            .unwrap();
        while !runtime.awaited.is_empty() {
            tokio::time::sleep(ANSWER_CHECK_EVERY).await;
            runtime.tick().await;
        }
        assert_eq!(runtime.robot_states()[0].answered, Some(task));
        runtime.shutdown().await;
    }

    /// A robot's Actor ends with an answer still to come. The dispatch may have reached the
    /// robot: its work goes to no other.
    #[tokio::test]
    async fn work_whose_actor_ended_before_its_answer_goes_to_no_other_robot() {
        let (port, robot, sent, state) = HeldAnswerPort::reporting();
        state.send(state_report(robot, None, None, vec![])).unwrap();
        let mut runtime = runtime();
        runtime.register_robot(RobotSession::new(Box::new(port)));
        runtime.submit_mission(nav_mission()).unwrap();
        tick_until(&mut runtime, "no work reached the robot", |_, _| {
            !sent.lock().unwrap().is_empty()
        })
        .await;
        let (other_port, other, other_sent, other_state) = HeldAnswerPort::reporting();
        other_state
            .send(state_report(other, None, None, vec![]))
            .unwrap();
        runtime.register_robot(RobotSession::new(Box::new(other_port)));
        runtime.handles[0].join.abort();
        tick_until(&mut runtime, "no other robot is free", |rt, _| {
            let inputs = rt.robot_states();
            let free = inputs.iter().any(|i| i.robot_id == other && i.available);
            free && rt.awaited.is_empty()
        })
        .await;
        for _ in 0..5 {
            runtime.tick().await;
        }
        assert!(other_sent.lock().unwrap().is_empty());
        runtime.shutdown().await;
    }

    /// A roster declaration does not take away the channel fidelity the
    /// adapter carrying the robot reports: the watch on lost work and the
    /// recovery key on it.
    #[tokio::test]
    async fn a_declaration_keeps_the_channel_fidelity_the_adapter_reports() {
        let mut reported = nav_caps();
        reported.add(capability::CONDUIT);
        reported.add(capability::FULL_FIDELITY_STATE);
        let id = Uuid::new_v4();
        let mut runtime = runtime();
        runtime.apply_robot_roster(
            "sol-1",
            declare("SL-002", id, &[capability::NAVIGATION, capability::CONDUIT]),
            None,
        );
        let adapter = StubAdapter::new(StubAdapterConfig::new(id, reported, 1));
        runtime.register_robot(RobotSession::new(Box::new(adapter)).with_serial_number("SL-002"));
        assert!(
            runtime.robot_states()[0]
                .capabilities
                .has(capability::FULL_FIDELITY_STATE),
            "registered after the roster"
        );

        runtime.apply_robot_roster(
            "sol-1",
            declare(
                "SL-002",
                id,
                &[
                    capability::NAVIGATION,
                    capability::CONDUIT,
                    capability::LOAD_HANDLING,
                ],
            ),
            None,
        );
        let input = &runtime.robot_states()[0];
        assert!(
            input.capabilities.has(capability::FULL_FIDELITY_STATE),
            "a roster applied after"
        );
        assert!(
            input.capabilities.has(capability::LOAD_HANDLING),
            "the declaration in force"
        );

        runtime.shutdown().await;
    }

    /// A conduit adapter reports its fidelity but not the channel's name, and
    /// a declaration may name neither: the fidelity stays all the same, while
    /// the conduit tier the declaration claims without the channel goes.
    #[tokio::test]
    async fn a_declaration_without_the_channel_keeps_the_fidelity_the_adapter_reports() {
        let mut reported = nav_caps();
        reported.add(capability::FULL_FIDELITY_STATE);
        let id = Uuid::new_v4();
        let mut runtime = runtime();
        runtime.apply_robot_roster(
            "sol-1",
            declare(
                "SL-003",
                id,
                &[capability::NAVIGATION, capability::DAG_EXECUTION],
            ),
            None,
        );
        let adapter = StubAdapter::new(StubAdapterConfig::new(id, reported, 1));
        runtime.register_robot(RobotSession::new(Box::new(adapter)).with_serial_number("SL-003"));

        let input = &runtime.robot_states()[0];
        assert!(
            input.capabilities.has(capability::FULL_FIDELITY_STATE),
            "the fidelity the adapter reports"
        );
        assert!(
            !input.capabilities.has(capability::DAG_EXECUTION),
            "no conduit tier without the channel"
        );

        runtime.shutdown().await;
    }

    /// A robot's report that its task ended, overtaking the acceptance of that
    /// task and taken by a tick before it, still ends the task once the
    /// acceptance comes: the mission completes, or fails, and the robot is not
    /// left on the task.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_ending_that_overtakes_the_acceptance_ends_the_task() {
        for fails in [false, true] {
            let (port, sent, reports) = HeldAnswerPort::new();
            let robot_id = port.robot_id;
            let mut runtime = runtime();
            runtime.register_robot(RobotSession::new(Box::new(port)));
            runtime.submit_mission(nav_mission()).unwrap();
            first_reports(&runtime).await;
            tick_until(
                &mut runtime,
                "the dispatch never reached the port",
                |_, _| !sent.lock().unwrap().is_empty(),
            )
            .await;
            let task = sent.lock().unwrap()[0].0;

            reports
                .send(RobotTaskEvent::TaskStarted {
                    robot_id,
                    task_id: task,
                })
                .unwrap();
            reports
                .send(if fails {
                    RobotTaskEvent::TaskFailed {
                        door: None,
                        robot_id,
                        task_id: task,
                        error: "navigation_failed".into(),
                        handshake: None,
                        attempt: 0,
                    }
                } else {
                    RobotTaskEvent::TaskCompleted {
                        robot_id,
                        task_id: task,
                    }
                })
                .unwrap();
            // The reports reach the tick while the answer is still held.
            tick_until(
                &mut runtime,
                "the reports never reached the tick",
                |rt, _| rt.awaited.get(&task).is_some_and(|w| w.reports.len() == 2),
            )
            .await;

            let (_, answer) = sent.lock().unwrap().remove(0);
            answer
                .send(Ok(probe_fleet_interface::AdapterAck::Accepted))
                .unwrap();
            let ended = if fails {
                "MissionFailed"
            } else {
                "MissionCompleted"
            };
            tick_until(
                &mut runtime,
                &format!("no {ended} (fails = {fails})"),
                |rt, _| {
                    rt.event_log()
                        .events()
                        .iter()
                        .any(|e| e.type_name() == ended)
                },
            )
            .await;
            assert_eq!(
                runtime.handles[0].latest_report().snapshot.current_task,
                None,
                "the robot is left on its ended task (fails = {fails})"
            );
            runtime.shutdown().await;
        }
    }

    /// An answer awaited past [`ANSWER_WAIT_LIMIT`] is still awaited: the
    /// task is not sent to another robot while the first may yet take it, and
    /// the first's late acceptance confirms it.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_overdue_answer_keeps_the_task_off_other_robots() {
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let wedged = WedgedPort::new(release_rx);
        let wedged_asked = Arc::clone(&wedged.asked);
        let mut runtime = runtime();
        runtime.register_robot(RobotSession::new(Box::new(wedged)).with_serial_number("WEDGED"));
        runtime.submit_mission(nav_mission()).unwrap();
        first_reports(&runtime).await;
        tick_until(
            &mut runtime,
            "the wedged robot was never sent the task",
            |rt, _| {
                wedged_asked.load(std::sync::atomic::Ordering::SeqCst) == 1
                    && !rt.awaited.is_empty()
            },
        )
        .await;

        // Taken out of new work, not stopped: the task it may hold is not cancelled.
        runtime.set_overrides(crate::overrides::Overrides::from_wire([(
            "robot", "WEDGED", false,
        )]));
        let other_asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let other = SlowPort::new(Duration::ZERO, Arc::clone(&other_asked));
        runtime.register_robot(RobotSession::new(Box::new(other)));
        for waiting in runtime.awaited.values_mut() {
            waiting.sent_at = Instant::now()
                .checked_sub(ANSWER_WAIT_LIMIT + Duration::from_millis(1))
                .expect("the clock runs past the wait limit");
        }
        let mut confirmed = 0;
        for _ in 0..10 {
            confirmed += runtime.tick().await.dispatched;
            tokio::time::sleep(Duration::from_millis(DEFAULT_POLL_DT_MS)).await;
        }
        assert_eq!(
            other_asked.load(std::sync::atomic::Ordering::SeqCst),
            0,
            "sent to another robot while the first may still take it"
        );

        drop(release_tx);
        tick_until(
            &mut runtime,
            "the late acceptance was dropped",
            |_, report| {
                confirmed += report.dispatched;
                confirmed == 1
            },
        )
        .await;
        assert_eq!(other_asked.load(std::sync::atomic::Ordering::SeqCst), 0);
        runtime.shutdown().await;
    }

    /// A fleet emergency stop reaches a robot whose dispatch answer is still to
    /// come at once: the Actor does not wait on the answer.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_emergency_stop_does_not_wait_on_a_dispatch_answer() {
        let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let port = SlowPort::new(Duration::from_secs(2), Arc::clone(&asked)).sending_ahead();
        let stopped_at = Arc::clone(&port.stopped_at);
        let mut runtime = runtime();
        runtime.register_robot(RobotSession::new(Box::new(port)));
        runtime.submit_mission(nav_mission()).unwrap();
        first_reports(&runtime).await;
        runtime.tick().await;
        assert_eq!(
            asked.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "the dispatch went out"
        );

        let sent = Instant::now();
        runtime.estop_tx.send(Interrupt::EmergencyStop).unwrap();
        let reached = loop {
            if let Some(at) = *stopped_at.lock().unwrap() {
                break at;
            }
            assert!(
                sent.elapsed() < Duration::from_secs(3),
                "the stop never reached the robot"
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        };
        assert!(
            reached.duration_since(sent) < Duration::from_millis(100),
            "the stop waited {:?} behind the dispatch answer",
            reached.duration_since(sent)
        );
        runtime.shutdown().await;
    }

    /// A dispatch sent ahead is confirmed once its answer comes.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_dispatch_sent_ahead_is_confirmed_when_its_answer_comes() {
        let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let port = SlowPort::new(Duration::from_millis(300), Arc::clone(&asked)).sending_ahead();
        let mut runtime = runtime();
        runtime.register_robot(RobotSession::new(Box::new(port)));
        runtime.submit_mission(nav_mission()).unwrap();
        first_reports(&runtime).await;

        let mut confirmed = 0;
        for _ in 0..10 {
            confirmed += runtime.tick().await.dispatched;
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(confirmed, 1);
        runtime.shutdown().await;
    }

    /// Longer than any test runs: a ledger so late writes nothing.
    const NEVER: Duration = Duration::from_hours(1);

    /// A ledger that writes nothing it is handed until its lag is set otherwise. It records
    /// how long each tick was let wait.
    struct BehindGate {
        ledger: crate::linked_bench::MemoryLedger,
        budgets: Vec<Duration>,
        /// It says that it takes no writes at all.
        down: bool,
    }

    impl Default for BehindGate {
        fn default() -> Self {
            let mut ledger = crate::linked_bench::MemoryLedger::default();
            ledger.lag = NEVER;
            Self {
                ledger,
                budgets: Vec::new(),
                down: false,
            }
        }
    }

    impl DispatchGate for BehindGate {
        fn keeps_up(&self) -> bool {
            self.ledger.keeps_up()
        }

        fn ledger_down(&self) -> bool {
            self.down
        }

        async fn settle(
            &mut self,
            offer: crate::fleet_core::LedgerOffer,
            within: Duration,
        ) -> Unwritten {
            self.budgets.push(within);
            self.ledger.settle(offer, within).await
        }
    }

    /// The kinds of the rows that say what a robot sent work may have, as `rt` would hand
    /// them to the ledger now.
    fn sent_records(rt: &FleetRuntime) -> Vec<String> {
        let rows = rt.core.fleet_state_rows().into_iter().map(|row| row.kind);
        rows.filter(|kind| crate::fleet_core::SENT_RECORDS.contains(&kind.as_str()))
            .collect()
    }

    /// The ledger has held an order for as long as it waited for a robot, and stops writing
    /// before one takes it. The order's row says nothing of that: its work goes out only
    /// once the ledger holds which robot has it. One tick waits for that, not each.
    #[tokio::test]
    async fn work_the_ledger_held_long_before_waits_for_the_record_of_its_robot() {
        let mut rt = runtime_with_an_order();
        first_reports(&rt).await;
        let mut gate = BehindGate::default();
        rt.tick_gated(Some(&mut gate)).await;
        // As it is handed over by a tick with no robot for it.
        rt.core.forget_held_for_ledger();
        gate.ledger.lag = Duration::ZERO;
        let offer = rt.ledger_offer(|stamps| stamps.iter().map(|(order, _)| *order).collect());
        gate.ledger.hand_over(offer);
        assert!(gate.keeps_up());

        gate.ledger.lag = NEVER;
        gate.budgets.clear();
        for _ in 0..3 {
            assert_eq!(rt.tick_gated(Some(&mut gate)).await.dispatched, 0);
        }
        assert_eq!(
            gate.budgets,
            [DISPATCH_COMMIT_WAIT, Duration::ZERO, Duration::ZERO]
        );

        gate.ledger.lag = Duration::ZERO;
        assert_eq!(rt.tick_gated(Some(&mut gate)).await.dispatched, 1);
        rt.shutdown().await;
    }

    /// What the ledger is handed of work held back stands for as long as each tick decides
    /// the same, and goes with the first that does not: left in the ledger, it would keep the
    /// work for a robot that was never sent it.
    #[tokio::test]
    async fn the_record_of_work_held_back_goes_once_a_tick_decides_otherwise() {
        let mut rt = runtime_with_an_order();
        first_reports(&rt).await;
        let mut gate = BehindGate::default();
        for _ in 0..2 {
            rt.tick_gated(Some(&mut gate)).await;
            assert_eq!(sent_records(&rt), crate::fleet_core::SENT_RECORDS);
        }
        rt.begin_closing();
        assert!(sent_records(&rt).is_empty(), "no more work goes out");

        rt.tick_gated(Some(&mut gate)).await;
        assert!(!sent_records(&rt).is_empty());
        let robots = std::mem::take(&mut rt.handles);
        rt.tick_gated(Some(&mut gate)).await;
        assert!(sent_records(&rt).is_empty(), "no robot takes it");
        rt.handles = robots;
        rt.shutdown().await;
    }

    /// A line A—B with one robot at A and an upstream that has sent one order A → B.
    fn runtime_with_an_order() -> FleetRuntime {
        let node = |id: &str, x: f64| probe_world::RouteNode {
            enabled: true,
            id: id.to_owned(),
            label: None,
            position: probe_world::Pose::new(x, 0.0, 0.0),
            constraints: vec![],
            service_point: false,
            wait_models: Vec::new(),
            arrival_radius: None,
        };
        let link = |id: &str, from: &str, to: &str| probe_world::RouteLink {
            trajectory: None,
            enabled: true,
            id: id.to_owned(),
            from: from.to_owned(),
            to: to.to_owned(),
            speed_limit: None,
            cost: None,
            drive: None,
        };
        let graph = RouteGraph::from_nodes_and_links(
            vec![node("A", 0.0), node("B", 10.0)],
            &[link("AB", "A", "B"), link("BA", "B", "A")],
        );
        let mut rt = FleetRuntime::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, Vec::new());
        let robot =
            StubAdapterConfig::new(Uuid::new_v4(), nav_caps(), 7).with_position(0.0, 0.0, 0.0);
        rt.register_robot(RobotSession::new(Box::new(StubAdapter::new(robot))));
        let host = crate::host_queue::QueuedHost::new(
            "order-sim",
            probe_host_interface::HostSystem::Simulator,
        );
        host.submit(probe_host_interface::HostOrder::new(
            "MES-W", "A", "B", "tote",
        ));
        rt.set_host(Box::new(host));
        rt
    }

    /// A line A—B with a robot low on charge at A and a charger at B.
    fn runtime_with_a_charge_to_drive_to() -> FleetRuntime {
        let mut rt = runtime_with_an_order();
        rt.handles.clear();
        rt.set_host(Box::new(crate::host_queue::QueuedHost::new(
            "order-sim",
            probe_host_interface::HostSystem::Simulator,
        )));
        let mut rt = rt
            .with_charger(Box::new(probe_charger::StubCharger::new(
                "dock",
                (10.0, 0.0),
                7_000.0,
            )))
            .with_energy_policy(0.3, 0.9);
        let robot = StubAdapterConfig::new(Uuid::new_v4(), nav_caps(), 7)
            .with_position(0.0, 0.0, 0.0)
            .with_initial_battery(0.2);
        rt.register_robot(RobotSession::new(Box::new(StubAdapter::new(robot))));
        rt
    }

    /// A move of the fleet's own waits for the ledger's record of it as an order's work does:
    /// what the next run is not told of it lets others onto. It waits on no ledger that takes
    /// no writes, nor for longer than its hold is anything but a slow commit: the robot would
    /// run flat, or stay in the way of the others.
    #[tokio::test]
    async fn a_move_of_the_fleets_own_waits_for_its_record_while_the_ledger_follows() {
        for (down, grace) in [(false, false), (true, false), (false, true)] {
            let mut rt = runtime_with_a_charge_to_drive_to();
            first_reports(&rt).await;
            let mut gate = BehindGate {
                down,
                ..BehindGate::default()
            };
            if grace {
                assert_eq!(rt.tick_gated(Some(&mut gate)).await.dispatched, 0);
                rt.dispatch_hold_grace = Duration::ZERO;
            }
            let goes = usize::from(down || grace);
            let sent = rt.tick_gated(Some(&mut gate)).await.dispatched;
            assert_eq!(sent, goes, "down: {down}, past the grace: {grace}");
            if goes == 0 {
                assert_eq!(gate.budgets, [DISPATCH_COMMIT_WAIT]);
                assert!(rt.dispatch_held);
                gate.ledger.lag = Duration::ZERO;
                assert_eq!(rt.tick_gated(Some(&mut gate)).await.dispatched, 1);
            }
            assert!(!rt.dispatch_held);
            rt.shutdown().await;
        }
    }

    /// The ledger is let hold up one tick until it catches up, not once per run of
    /// ticks with something to send: a tick that sends nothing does not reopen the wait.
    #[tokio::test]
    async fn a_tick_with_nothing_to_send_does_not_reopen_the_ledger_wait() {
        let mut rt = runtime_with_an_order();
        first_reports(&rt).await;
        let mut gate = BehindGate::default();
        rt.tick_gated(Some(&mut gate)).await;
        assert_eq!(gate.budgets, [DISPATCH_COMMIT_WAIT], "the first tick waits");

        rt.held_back(Some(&mut gate), &[], Vec::new()).await;
        rt.tick_gated(Some(&mut gate)).await;
        assert_eq!(
            gate.budgets,
            [DISPATCH_COMMIT_WAIT, Duration::ZERO],
            "the ledger has not caught up"
        );
        rt.shutdown().await;
    }

    /// Robot commands held back for one slow commit raise nothing; held past
    /// the grace they stand as the stalled alarm, and it clears once the
    /// ledger holds their order.
    #[tokio::test]
    async fn robot_commands_held_for_the_ledger_stand_as_an_alarm_only_past_the_grace() {
        let stalled = |runtime: &FleetRuntime| {
            runtime
                .active_alarms()
                .any(|a| a.code.as_str() == crate::fleet_core::LEDGER_STALLED_CODE)
        };
        let mut rt = runtime_with_an_order();
        first_reports(&rt).await;
        let mut behind = BehindGate::default();
        rt.tick_gated(Some(&mut behind)).await;
        assert!(rt.dispatch_held, "the order is not written yet");
        assert!(!rt.run_state().ledger_stalled);
        assert!(!stalled(&rt), "one held tick is no alarm");

        rt.dispatch_hold_grace = Duration::ZERO;
        rt.tick_gated(Some(&mut behind)).await;
        assert!(rt.dispatch_held);
        assert!(rt.run_state().ledger_stalled);
        assert!(stalled(&rt), "held past the grace");

        behind.ledger.lag = Duration::ZERO;
        rt.tick_gated(Some(&mut behind)).await;
        assert!(!rt.dispatch_held);
        assert!(!rt.run_state().ledger_stalled);
        assert!(!stalled(&rt));
        rt.shutdown().await;
    }

    /// A gate that keeps what it was offered before the dispatches went out.
    #[derive(Default)]
    struct OfferGate(Vec<crate::fleet_core::LedgerOffer>);

    impl DispatchGate for OfferGate {
        fn keeps_up(&self) -> bool {
            true
        }

        async fn settle(
            &mut self,
            offer: crate::fleet_core::LedgerOffer,
            _: Duration,
        ) -> Unwritten {
            self.0.push(offer);
            Unwritten::default()
        }
    }

    /// An order raised in the tick that gives it to a robot goes to the ledger
    /// with who raised it before the dispatch does: a fleet that dies in between
    /// keeps both or neither.
    #[tokio::test]
    async fn a_raise_goes_to_the_ledger_with_its_row_before_the_dispatch() {
        let mut runtime = runtime_with_an_order();
        first_reports(&runtime).await;
        runtime.core.raise_after_ms(0);
        let mut gate = OfferGate::default();
        runtime.tick_gated(Some(&mut gate)).await;
        let offer = gate.0.first().expect("the order goes out");
        let raised = offer.priority_raises.first().expect("raised");
        assert!(offer.rows.iter().any(|row| row.order_id == raised.order));
        assert!(runtime.take_priority_raises().is_empty());
        runtime.shutdown().await;
    }

    /// A gate whose ledger is up or down as the test says, holding nothing.
    struct LedgerGate(bool);

    impl DispatchGate for LedgerGate {
        fn keeps_up(&self) -> bool {
            true
        }

        fn ledger_down(&self) -> bool {
            self.0
        }

        async fn settle(&mut self, _: crate::fleet_core::LedgerOffer, _: Duration) -> Unwritten {
            Unwritten::default()
        }
    }

    /// A ledger not taking writes stands as the stalled alarm and in the run
    /// state, and both clear once it answers again.
    #[tokio::test]
    async fn a_ledger_that_is_down_stands_as_an_alarm_until_it_answers() {
        let stalled = |runtime: &FleetRuntime| {
            runtime
                .active_alarms()
                .any(|a| a.code.as_str() == crate::fleet_core::LEDGER_STALLED_CODE)
        };
        let mut runtime = runtime();
        let mut gate = LedgerGate(true);
        runtime.tick_gated(Some(&mut gate)).await;
        assert!(runtime.run_state().ledger_stalled);
        assert!(stalled(&runtime));

        gate.0 = false;
        runtime.tick_gated(Some(&mut gate)).await;
        assert!(!runtime.run_state().ledger_stalled);
        assert!(!stalled(&runtime));
    }

    /// The handle of an Actor that runs on and published `snapshot`, its robot last
    /// heard at `heard_at`.
    fn handle_with(
        snapshot: RobotSnapshot,
        heard_at: Instant,
        comms: &Arc<CommsConfig>,
    ) -> RobotActorHandle {
        RobotActorHandle {
            robot_id: snapshot.robot_id,
            serial_number: None,
            capabilities: nav_caps(),
            reported_capabilities: nav_caps(),
            report_rx: watch::channel(RobotReport {
                snapshot,
                consecutive_failures: 0,
                heard_at: Some(heard_at),
                link: crate::session::LinkMarks::default(),
                settings: None,
                release: estop::Released::default(),
            })
            .1,
            command_tx: mpsc::channel(1).0,
            way_tx: watch::channel(Vec::new()).0,
            pose_tx: watch::channel(None).0,
            way_told: Vec::new(),
            traffic_queued: TrafficQueued::default(),
            join: tokio::spawn(std::future::pending()),
            comms: Arc::clone(comms),
        }
    }

    /// An Actor stuck in a port call publishes nothing more, so its last report
    /// would read as fresh forever. Past the threshold since the robot was last
    /// heard it reads as silent although the Actor still runs; within it, not.
    #[tokio::test]
    async fn a_report_older_than_the_threshold_reads_silent_while_the_actor_runs() {
        let robot_id = Uuid::new_v4();
        let mut snapshot = crate::snapshot::RobotSnapshot::initial(robot_id);
        snapshot.reported = true;
        let comms = Arc::new(CommsConfig::default());
        comms.set_unchecked(Duration::from_secs(1));
        let handle = |heard_at| handle_with(snapshot.clone(), heard_at, &comms);

        let wedged = handle(Instant::now().checked_sub(Duration::from_secs(2)).unwrap());
        assert!(!wedged.join.is_finished(), "the Actor still runs");
        assert!(wedged.latest_report().snapshot.silent);

        let fresh = handle(Instant::now());
        assert!(!fresh.latest_report().snapshot.silent);
    }

    /// The tick is told a charge is not said once the report it came in is too old for
    /// it, though the robot does not read as silent yet.
    #[tokio::test]
    async fn an_old_charge_reaches_the_tick_as_not_said() {
        let robot_id = Uuid::new_v4();
        let port = DeafPort::unheard(robot_id, Arc::new(Mutex::new(Vec::new())));
        let report = probe_fleet_interface::RobotStateUpdated {
            battery: Some(0.85),
            ..probe_fleet_interface::RobotStateUpdated::new(
                robot_id,
                0.0,
                0.0,
                0.0,
                RobotRunState::Idle,
            )
        };
        port.state_tx.send(report).unwrap();
        let mut session = RobotSession::new(Box::new(port));
        session.reconcile();
        let heard = session.last_heard().expect("a report");

        let lasts = Duration::from_millis(crate::fleet_core::SOC_UNKNOWN_AFTER_MS);
        let mut runtime = runtime();
        for (age, said) in [(lasts / 2, true), (lasts, false)] {
            session.judge_silence(heard + age, lasts * 2);
            let handle = handle_with(session.snapshot().clone(), heard, &runtime.comms);
            runtime.handles = vec![handle];
            let input = runtime.robot_states().remove(0);
            assert!(!input.silent, "{age:?}");
            assert_eq!(input.battery_said, said, "{age:?}");
        }
    }

    /// Without a limit of its own the order guard follows the fleet: twice the
    /// robots, never below the default. A limit the site set stays.
    #[tokio::test]
    async fn the_order_guard_follows_the_robots_unless_the_site_sets_one() {
        assert_eq!(
            crate::fleet_core::default_max_live_orders(0),
            crate::fleet_core::DEFAULT_MAX_LIVE_ORDERS
        );
        assert_eq!(
            crate::fleet_core::default_max_live_orders(100),
            crate::fleet_core::DEFAULT_MAX_LIVE_ORDERS
        );
        assert_eq!(crate::fleet_core::default_max_live_orders(300), 600);

        let register = |runtime: &mut FleetRuntime, n: usize| {
            for _ in 0..n {
                runtime.register_robot(RobotSession::new(Box::new(StubAdapter::new(
                    StubAdapterConfig::new(Uuid::new_v4(), nav_caps(), 7),
                ))));
            }
        };
        let mut sized = runtime();
        register(&mut sized, 101);
        assert_eq!(sized.core.max_live_orders(), 202);

        let mut set = runtime();
        set.set_max_live_orders(50);
        register(&mut set, 101);
        assert_eq!(set.core.max_live_orders(), 50);
    }

    /// The limits an administrator sets while the fleet runs are the ones the next
    /// tick judges by, over the host's.
    #[tokio::test]
    async fn the_limits_set_while_running_are_what_the_tick_judges_by() {
        use crate::intake_config::StoredIntake;
        use crate::network_config::StoredNetwork;

        let mut runtime = runtime();
        runtime.set_max_live_orders(500);
        runtime.set_off_graph_tolerance(0.7, 1.2);
        runtime.set_park_limit_m(5.0);
        runtime.tick().await;
        assert_eq!(runtime.core.max_live_orders(), 500);
        assert_eq!(runtime.core.network_limits(), (0.7, 1.2, 5.0));

        runtime
            .intake_config()
            .apply(StoredIntake {
                max_live_orders: Some(10),
            })
            .unwrap();
        runtime
            .network_config()
            .apply(StoredNetwork {
                off_graph_size_factor: Some(2.0),
                off_graph_tolerance_m: None,
                world_swap_park_limit_m: Some(30.0),
            })
            .unwrap();
        runtime.tick().await;
        assert_eq!(runtime.core.max_live_orders(), 10);
        assert_eq!(runtime.core.network_limits(), (0.7, 2.0, 30.0));
        runtime.shutdown().await;
    }

    /// Settling a held mission clears the robot's circuit breaker, as resuming
    /// does: left tripped, the robot would take no work with nothing standing to
    /// say why.
    #[tokio::test]
    async fn settling_a_held_mission_clears_the_robots_breaker() {
        let (core, _host, carrier, mission) = crate::fleet_core::tests::held_transport();
        let mut runtime = runtime();
        *runtime.core = core;
        runtime.register_robot(RobotSession::new(Box::new(StubAdapter::new(
            StubAdapterConfig::new(carrier, nav_caps(), 7),
        ))));
        let (tx, mut rx) = mpsc::channel(4);
        runtime.handles[0].command_tx = tx;

        runtime
            .settle_held(mission, &crate::payload_hold::Settlement::Unknown)
            .expect("held");
        assert!(matches!(rx.try_recv(), Ok(Command::ResetBreaker)));
    }

    /// Held work that goes on by itself leaves the failures counted: cleared each time, a drive
    /// that never succeeds would fail and go on without end, and nobody would be called.
    #[tokio::test]
    async fn work_that_goes_on_by_itself_leaves_the_robots_breaker() {
        let (mut core, _host, carrier, _) = crate::fleet_core::tests::held_transport();
        core.set_site_policy(crate::site_policy::SitePolicy {
            min_grade: crate::payload_hold::EvidenceGrade::L3,
            ..crate::site_policy::SitePolicy::default()
        });
        let mut runtime = runtime();
        *runtime.core = core;
        runtime.register_robot(RobotSession::new(Box::new(StubAdapter::new(
            StubAdapterConfig::new(carrier, nav_caps(), 7),
        ))));
        first_reports(&runtime).await;
        let (tx, mut rx) = mpsc::channel(16);
        runtime.handles[0].command_tx = tx;

        runtime.tick().await;
        assert!(runtime.core.held().is_empty(), "it goes on");
        while let Ok(command) = rx.try_recv() {
            assert!(!matches!(command, Command::ResetBreaker));
        }
    }

    /// A tripped breaker is a person's to clear: a new destination has it stand, whatever its
    /// order was held for.
    #[tokio::test]
    async fn a_new_destination_leaves_the_robots_breaker() {
        use crate::payload_hold::EndReason;

        for held_for in [EndReason::CircuitBreaker, EndReason::DeadlineExceeded] {
            let (mut core, _host, carrier, mission) = crate::fleet_core::tests::held_transport();
            core.hold_for(mission, held_for);
            let order = core.order_of_mission(mission).expect("its order");
            let mut runtime = runtime();
            *runtime.core = core;
            runtime.register_robot(RobotSession::new(Box::new(StubAdapter::new(
                StubAdapterConfig::new(carrier, nav_caps(), 7),
            ))));
            first_reports(&runtime).await;
            let (tx, mut rx) = mpsc::channel(4);
            runtime.handles[0].command_tx = tx;

            let key = crate::fleet_core::OrderKey::Id(order);
            let change = runtime.change_destination(&key, "A", Some("r-1"));
            assert!(change.expect("taken").changed);
            assert!(rx.try_recv().is_err(), "{held_for:?}: nothing is sent");
        }
    }

    /// A robot whose place is not believed until a person has seen to it.
    fn doubted_known() -> crate::place_check::Known {
        let doubt = crate::place_check::PlaceDoubt {
            variant: "jumped",
            from: (0.0, 0.0),
            to: (5.0, 0.0),
            times: 3,
            lasting: true,
        };
        crate::place_check::Known {
            doubt: Some(doubt),
            ..crate::place_check::Known::default()
        }
    }

    /// Once the Actor has taken a person's word on where its robot is, the report the next tick
    /// reads says so too, though the robot has said nothing since: read with the doubt still in
    /// it, the alarm the word took down would stand again.
    #[tokio::test(start_paused = true)]
    async fn a_released_doubt_is_gone_from_the_report_before_the_next_poll() {
        let robot = Uuid::new_v4();
        let mut runtime = runtime();
        let adapter = StubAdapter::new(StubAdapterConfig::new(robot, nav_caps(), 7));
        let mut session = RobotSession::new(Box::new(adapter));
        session.was_on(doubted_known(), Duration::from_mins(1));
        runtime.register_robot(session);
        let doubted = |runtime: &FleetRuntime| {
            let report = runtime.handles[0].latest_report();
            report.snapshot.placing.doubt.is_some()
        };
        tokio::time::sleep(Duration::from_millis(DEFAULT_POLL_DT_MS + 1)).await;
        assert!(doubted(&runtime));

        let released = runtime.release_breaker(robot).await.expect("it is doubted");
        assert_eq!(
            (released.failures, released.held_for),
            (0, vec!["place_doubted"])
        );
        // The clock stands still while anything is ready to run, so no poll is due.
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
        assert!(!doubted(&runtime));
    }

    /// Whoever releases a robot may still stand by it, whatever they released it from, and
    /// also where no tick has read yet that its place is doubted: it is not brought back onto
    /// the network at once.
    #[tokio::test(start_paused = true)]
    async fn a_released_robot_stays_a_while_whatever_it_was_released_from() {
        for why in ["breaker", "place_doubted"] {
            let robot = Uuid::new_v4();
            let mut runtime = runtime();
            let adapter = StubAdapter::new(StubAdapterConfig::new(robot, nav_caps(), 7));
            let mut session = RobotSession::new(Box::new(adapter));
            if why == "breaker" {
                runtime.threshold = 0;
            } else {
                session.was_on(doubted_known(), Duration::from_mins(1));
            }
            runtime.register_robot(session);
            for _ in 0..200 {
                tokio::time::sleep(Duration::from_millis(DEFAULT_POLL_DT_MS)).await;
                runtime.tick().await;
            }
            assert!(runtime.core.rejoin_settled(robot), "{why}: long automatic");
            // The doubt as the last tick left it, before it was one for a person.
            runtime.core.trust_place(robot);

            let released = runtime.release_breaker(robot).await.expect("it is held");
            assert_eq!(released.held_for, [why]);
            assert!(!runtime.core.rejoin_settled(robot), "{why}");
            runtime.shutdown().await;
        }
    }

    /// A robot whose session takes nothing is not released: whoever asked is told, and what
    /// holds it stands, for them to ask again.
    #[tokio::test(start_paused = true)]
    async fn a_release_the_actor_does_not_take_releases_nothing() {
        let robot = Uuid::new_v4();
        let mut runtime = runtime();
        let adapter = StubAdapter::new(StubAdapterConfig::new(robot, nav_caps(), 7));
        let mut session = RobotSession::new(Box::new(adapter));
        session.was_on(doubted_known(), Duration::from_mins(1));
        runtime.register_robot(session);
        tokio::time::sleep(Duration::from_millis(DEFAULT_POLL_DT_MS + 1)).await;
        runtime.tick().await;
        assert!(runtime.core.is_doubted(robot));
        // One place is left: the breaker's word would get through, and the doubt's not.
        let (tx, mut rx) = mpsc::channel(2);
        tx.try_send(Command::ForgetTask(Uuid::nil())).unwrap();
        runtime.handles[0].command_tx = tx;

        let refused = runtime.release_breaker(robot).await;
        assert_eq!(refused, Err(ReleaseBreakerError::NotTaken));
        assert!(
            runtime.core.is_doubted(robot),
            "a person is still to see to it"
        );
        assert!(matches!(rx.try_recv(), Ok(Command::ForgetTask(_))));
        assert!(rx.try_recv().is_err(), "nothing of it got through");

        let released = runtime.release_breaker(robot).await.expect("room by now");
        assert_eq!(released.held_for, ["place_doubted"]);
        assert!(!runtime.core.is_doubted(robot));
        assert!(matches!(rx.try_recv(), Ok(Command::TrustPlace)));
        assert!(matches!(rx.try_recv(), Ok(Command::ResetBreaker)));
        runtime.shutdown().await;
    }

    /// Where the fleet knew a robot to have been, and what a person is to see to of it, is
    /// told its session again until that has taken it.
    #[tokio::test(start_paused = true)]
    async fn an_actor_that_did_not_take_where_its_robot_was_is_told_again() {
        let robot = Uuid::new_v4();
        let mut runtime = runtime();
        let adapter = StubAdapter::new(StubAdapterConfig::new(robot, nav_caps(), 7));
        runtime.register_robot(RobotSession::new(Box::new(adapter)));
        let (tx, mut rx) = mpsc::channel(1);
        tx.try_send(Command::ResetBreaker).unwrap();
        runtime.handles[0].command_tx = tx;
        runtime.tell_where_known();
        assert!(matches!(rx.try_recv(), Ok(Command::ResetBreaker)));
        assert!(rx.try_recv().is_err(), "it had no room");
        runtime.tick().await;
        assert!(matches!(rx.try_recv(), Ok(Command::WasOn(..))));
        runtime.tick().await;
        assert!(rx.try_recv().is_err(), "once it has it, it is told no more");
        runtime.shutdown().await;
    }

    /// The core moved the robot's traffic edge when it decided a Pause, so a
    /// Pause that never got into the Actor's queue comes back for the next tick
    /// to decide again, whether the queue was full or the Actor gone.
    #[tokio::test]
    async fn a_traffic_interrupt_that_never_reaches_the_actor_is_handed_back() {
        let robot_id = Uuid::new_v4();
        let mut runtime = runtime();
        runtime.register_robot(RobotSession::new(Box::new(StubAdapter::new(
            StubAdapterConfig::new(robot_id, nav_caps(), 7),
        ))));
        let pause = crate::fleet_core::InterruptIntent {
            robot_id,
            interrupt: Interrupt::Pause,
        };

        let (full_tx, _full_rx) = mpsc::channel(1);
        full_tx.try_send(Command::ResetBreaker).unwrap();
        runtime.handles[0].command_tx = full_tx;
        assert_eq!(
            runtime.deliver_traffic(std::slice::from_ref(&pause)).await,
            vec![robot_id]
        );
        assert!(matches!(
            runtime.undelivered_rx.try_recv(),
            Ok((robot, Interrupt::Pause)) if robot == robot_id
        ));

        let (closed_tx, closed_rx) = mpsc::channel(1);
        drop(closed_rx);
        runtime.handles[0].command_tx = closed_tx;
        assert!(runtime.deliver_traffic(&[pause]).await.is_empty());
        assert!(matches!(
            runtime.undelivered_rx.try_recv(),
            Ok((robot, Interrupt::Pause)) if robot == robot_id
        ));
    }

    /// Putting an order aside while the fleet runs tells the robot at work on it to stop.
    #[tokio::test]
    async fn an_order_put_aside_is_taken_back_from_its_robot() {
        let (mut runtime, robot_id, mut rx, _queue) = traffic_runtime();
        let order = crate::order::Order::new(
            crate::order::OrderSource::OrderSimulator,
            crate::order::OrderSpec::new("M", "B", "pallet"),
        );
        let order_id = order.id().as_uuid();
        runtime.core.submit_order(order, "MES-Q").unwrap();
        let mission = &runtime.core.missions()[0];
        let task = mission.dag().tasks()[0].id().as_uuid();
        runtime.core.confirm_dispatch(task, robot_id);

        assert_eq!(runtime.quarantine_for_ledger(&[order_id]).await.len(), 1);
        let told = std::iter::from_fn(|| rx.try_recv().ok()).any(|command| {
            matches!(command, Command::Interrupt(Interrupt::CancelTask { task_id }) if task_id == task)
        });
        assert!(told, "the robot is told to stop");
    }

    /// The robot's handle and its traffic queue read as a test channel: every
    /// traffic hold queued since the last read, with its number.
    fn traffic_runtime() -> (FleetRuntime, Uuid, mpsc::Receiver<Command>, TrafficQueued) {
        let robot_id = Uuid::new_v4();
        let mut runtime = runtime();
        runtime.register_robot(RobotSession::new(Box::new(StubAdapter::new(
            StubAdapterConfig::new(robot_id, nav_caps(), 7),
        ))));
        let (tx, rx) = mpsc::channel(COMMAND_BUFFER);
        runtime.handles[0].command_tx = tx;
        let queue = Arc::clone(&runtime.handles[0].traffic_queued);
        (runtime, robot_id, rx, queue)
    }

    fn holds(rx: &mut mpsc::Receiver<Command>) -> Vec<(u64, Interrupt)> {
        let mut out = Vec::new();
        while let Ok(command) = rx.try_recv() {
            if let Command::Traffic(number, interrupt) = command {
                out.push((number, interrupt));
            }
        }
        out
    }

    fn hold(robot_id: Uuid, interrupt: Interrupt) -> [crate::fleet_core::InterruptIntent; 1] {
        [crate::fleet_core::InterruptIntent {
            robot_id,
            interrupt,
        }]
    }

    /// A hold decided tick after tick for a robot whose Actor has not taken it
    /// yet is queued once, so a robot that does not answer neither fills its
    /// queue nor is sent the backlog when it answers. A different hold is still
    /// queued behind it in order, and once the Actor takes a hold the same hold
    /// is queued again.
    #[tokio::test]
    async fn a_hold_decided_again_is_queued_once_until_the_actor_takes_it() {
        let (mut runtime, robot, mut rx, queue) = traffic_runtime();
        for _ in 0..3 * COMMAND_BUFFER {
            assert!(
                runtime
                    .deliver_traffic(&hold(robot, Interrupt::Pause))
                    .await
                    .is_empty()
            );
        }
        assert_eq!(holds(&mut rx), vec![(1, Interrupt::Pause)]);
        assert!(runtime.undelivered_rx.try_recv().is_err());

        // Not yet taken: a resume and a pause go in behind it, in order.
        runtime
            .deliver_traffic(&hold(robot, Interrupt::Resume))
            .await;
        runtime
            .deliver_traffic(&hold(robot, Interrupt::Pause))
            .await;
        runtime
            .deliver_traffic(&hold(robot, Interrupt::Pause))
            .await;
        assert_eq!(
            holds(&mut rx),
            vec![(2, Interrupt::Resume), (3, Interrupt::Pause)]
        );

        // Taking the first pause leaves the equal pause queued after it waiting.
        traffic_queue(&queue).took(1);
        runtime
            .deliver_traffic(&hold(robot, Interrupt::Pause))
            .await;
        assert!(holds(&mut rx).is_empty());

        // Taken: the same hold decided again is queued again.
        traffic_queue(&queue).took(3);
        runtime
            .deliver_traffic(&hold(robot, Interrupt::Pause))
            .await;
        assert_eq!(holds(&mut rx), vec![(4, Interrupt::Pause)]);
    }

    /// The Actor may take the waiting pause while a later hold waits on a full
    /// queue and fails: the pause no longer counts as waiting, so the core's next
    /// pause is queued instead of being held back by one already gone.
    #[tokio::test]
    async fn a_pause_taken_while_a_later_hold_fails_is_queued_again() {
        let (mut runtime, robot, mut rx, queue) = traffic_runtime();
        runtime
            .deliver_traffic(&hold(robot, Interrupt::Pause))
            .await;
        assert_eq!(holds(&mut rx), vec![(1, Interrupt::Pause)]);

        let (full_tx, mut full_rx) = mpsc::channel(1);
        full_tx.try_send(Command::ResetBreaker).unwrap();
        runtime.handles[0].command_tx = full_tx;
        let taking = {
            let queue = Arc::clone(&queue);
            tokio::spawn(async move {
                tokio::time::sleep(INTERRUPT_SEND_TIMEOUT / 4).await;
                traffic_queue(&queue).took(1);
            })
        };
        assert_eq!(
            runtime
                .deliver_traffic(&hold(robot, Interrupt::Resume))
                .await,
            vec![robot]
        );
        taking.await.unwrap();
        assert!(matches!(
            runtime.undelivered_rx.try_recv(),
            Ok((_, Interrupt::Resume))
        ));

        let _ = full_rx.try_recv();
        runtime
            .deliver_traffic(&hold(robot, Interrupt::Pause))
            .await;
        assert!(matches!(
            full_rx.try_recv(),
            Ok(Command::Traffic(_, Interrupt::Pause))
        ));

        // A hold that could not be queued is not waiting either.
        let (closed_tx, closed_rx) = mpsc::channel(1);
        drop(closed_rx);
        traffic_queue(&queue).took(u64::MAX - 1);
        runtime.handles[0].command_tx = closed_tx;
        runtime
            .deliver_traffic(&hold(robot, Interrupt::Pause))
            .await;
        assert!(traffic_queue(&queue).waiting.is_none());
    }

    /// A resume queued before the latch came, taken by the Actor once the latch
    /// stands, is not sent but handed back, as one the tick held under it.
    #[tokio::test]
    async fn a_resume_queued_before_the_latch_is_held_back_once_it_stands() {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let robot_id = Uuid::new_v4();
        let mut runtime = runtime();
        runtime.register_robot(RobotSession::new(Box::new(DeafPort::new(
            robot_id,
            Arc::clone(&sent),
        ))));
        stop_all(&runtime);
        runtime.handles[0]
            .command_tx
            .send(Command::Traffic(1, Interrupt::Resume))
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(DEFAULT_POLL_DT_MS * 3)).await;
        let under = sent.lock().unwrap().clone();
        assert!(!under.iter().any(|c| c == "Resume"), "{under:?}");
        let mut handed_back = false;
        while let Ok((robot, interrupt)) = runtime.undelivered_rx.try_recv() {
            handed_back |= robot == robot_id && interrupt == Interrupt::Resume;
        }
        assert!(handed_back);

        runtime.shutdown().await;
    }

    /// A session cleanup the actor did not take is sent again once its queue
    /// frees up, and dropped when the task went out again under the same id.
    #[tokio::test]
    async fn a_session_cleanup_the_actor_did_not_take_is_sent_again() {
        let robot_id = Uuid::new_v4();
        let mut runtime = runtime();
        runtime.register_robot(RobotSession::new(Box::new(StubAdapter::new(
            StubAdapterConfig::new(robot_id, nav_caps(), 7),
        ))));
        let task = Uuid::new_v4();

        let (full_tx, mut full_rx) = mpsc::channel(1);
        full_tx.try_send(Command::ResetBreaker).unwrap();
        runtime.handles[0].command_tx = full_tx;
        runtime.forget_task(robot_id, task).await;
        assert!(matches!(full_rx.recv().await, Some(Command::ResetBreaker)));

        runtime.tick().await;
        let mut sent = false;
        while let Ok(command) = full_rx.try_recv() {
            sent |= matches!(command, Command::ForgetTask(t) if t == task);
        }
        assert!(
            sent,
            "a cleanup that did not get through is kept until it does"
        );
        assert!(runtime.unforgotten.is_empty());

        // A cleanup whose task is out again is left: it would end the new run.
        let (mission, task) = {
            let task = Task::new("navigate").with_capability(capability::NAVIGATION);
            let id = task.id().as_uuid();
            (
                Mission::new(MissionSpec::new("m"), TaskDag::new(vec![task]).unwrap()),
                id,
            )
        };
        runtime.core.submit_mission(mission).unwrap();
        assert!(runtime.core.reconcile_binding(task, robot_id));
        let (full_tx, mut full_rx) = mpsc::channel(1);
        full_tx.try_send(Command::ResetBreaker).unwrap();
        runtime.handles[0].command_tx = full_tx;
        runtime.forget_task(robot_id, task).await;
        let _ = full_rx.recv().await;
        runtime.forget_again();
        assert!(
            full_rx.try_recv().is_err(),
            "nothing sent for a task out again"
        );
        assert!(runtime.unforgotten.is_empty());
    }

    /// However many failures wait for the next tick, a traffic interrupt that did not
    /// reach its robot is among them: the core already moved the robot's edge and will
    /// not decide the same command again on its own.
    #[tokio::test]
    async fn an_undelivered_interrupt_is_kept_however_many_wait() {
        let robot_id = Uuid::new_v4();
        let mut runtime = runtime();
        runtime.register_robot(RobotSession::new(Box::new(StubAdapter::new(
            StubAdapterConfig::new(robot_id, nav_caps(), 7),
        ))));
        let filler = Uuid::new_v4();
        for _ in 0..EVENTS_BUFFER {
            runtime
                .undelivered_tx
                .send((filler, Interrupt::Pause))
                .unwrap();
        }
        let (closed_tx, closed_rx) = mpsc::channel(1);
        drop(closed_rx);
        runtime.handles[0].command_tx = closed_tx;
        let pause = crate::fleet_core::InterruptIntent {
            robot_id,
            interrupt: Interrupt::Pause,
        };
        runtime.deliver_traffic(&[pause]).await;

        let mut kept = false;
        while let Ok((robot, _)) = runtime.undelivered_rx.try_recv() {
            kept |= robot == robot_id;
        }
        assert!(kept, "the robot's undelivered Pause was dropped");
    }

    /// A port that reports once, then panics on the calls the test arms.
    struct PanickingPort {
        robot_id: Uuid,
        caps: Capabilities,
        state_rx:
            Mutex<Option<std::sync::mpsc::Receiver<probe_fleet_interface::RobotStateUpdated>>>,
        event_rx: Mutex<Option<std::sync::mpsc::Receiver<RobotTaskEvent>>>,
        _state_tx: std::sync::mpsc::Sender<probe_fleet_interface::RobotStateUpdated>,
        _event_tx: std::sync::mpsc::Sender<RobotTaskEvent>,
        /// Panic in every `advance` after the first.
        panic_on_poll: bool,
        advanced: bool,
    }

    impl PanickingPort {
        fn new(robot_id: Uuid, panic_on_poll: bool) -> Self {
            let (state_tx, state_rx) = std::sync::mpsc::channel();
            let (event_tx, event_rx) = std::sync::mpsc::channel();
            state_tx
                .send(probe_fleet_interface::RobotStateUpdated::new(
                    robot_id,
                    0.0,
                    0.0,
                    0.0,
                    probe_fleet_interface::RobotRunState::Idle,
                ))
                .unwrap();
            Self {
                robot_id,
                caps: nav_caps(),
                state_rx: Mutex::new(Some(state_rx)),
                event_rx: Mutex::new(Some(event_rx)),
                _state_tx: state_tx,
                _event_tx: event_tx,
                panic_on_poll,
                advanced: false,
            }
        }
    }

    impl FleetInterfacePort for PanickingPort {
        own_channel_port!();
        fn dispatch(
            &mut self,
            _task: &TaskSpec,
        ) -> Result<probe_fleet_interface::AdapterAck, probe_fleet_interface::AdapterError>
        {
            panic!("the adapter failed mid-dispatch");
        }
        fn interrupt(
            &mut self,
            _interrupt: &Interrupt,
        ) -> Result<probe_fleet_interface::AdapterAck, probe_fleet_interface::AdapterError>
        {
            Ok(probe_fleet_interface::AdapterAck::Accepted)
        }
        fn advance(&mut self, _dt_ms: u64) {
            let first = !std::mem::replace(&mut self.advanced, true);
            assert!(first || !self.panic_on_poll, "the adapter failed mid-poll");
        }
    }

    /// One fault in a robot's adapter costs that dispatch, not the robot's
    /// Actor: it answers "not taken" and keeps polling.
    #[tokio::test]
    async fn an_actor_outlives_one_panic_in_its_adapter() {
        let robot_id = Uuid::new_v4();
        let mut runtime = runtime();
        runtime.register_robot(RobotSession::new(Box::new(PanickingPort::new(
            robot_id, false,
        ))));
        runtime.submit_mission(nav_mission()).unwrap();
        first_reports(&runtime).await;

        let report = runtime.tick().await;
        assert_eq!(report.dispatched, 0, "the panicking dispatch is not taken");
        tokio::time::sleep(Duration::from_millis(DEFAULT_POLL_DT_MS * 3)).await;
        assert!(
            !runtime.handles[0].join.is_finished(),
            "the actor carries on"
        );
        assert!(!runtime.handles[0].latest_report().snapshot.silent);
        runtime.shutdown().await;
    }

    /// An adapter that panics on every poll stops its Actor. The robot then
    /// reads as silent at once: offline and out of assignment, not frozen on
    /// its last report.
    #[tokio::test]
    async fn an_actor_that_keeps_panicking_stops_and_its_robot_reads_offline() {
        let robot_id = Uuid::new_v4();
        let mut runtime = runtime();
        runtime.register_robot(RobotSession::new(Box::new(PanickingPort::new(
            robot_id, true,
        ))));
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !runtime.handles[0].join.is_finished() {
            assert!(
                std::time::Instant::now() < deadline,
                "the actor never stopped"
            );
            tokio::time::sleep(Duration::from_millis(DEFAULT_POLL_DT_MS)).await;
        }
        let report = runtime.handles[0].latest_report();
        assert!(report.snapshot.reported);
        assert!(report.snapshot.silent);
        let inputs = runtime.robot_states();
        assert!(inputs[0].silent);
        assert!(!inputs[0].available);
    }

    #[tokio::test]
    async fn emergency_stop_reaches_the_fast_path() {
        let robot_id = Uuid::new_v4();
        let mut adapter = StubAdapter::new(StubAdapterConfig::new(robot_id, nav_caps(), 7));
        // Drive the sim into emergency stop before registering.
        adapter
            .interrupt(&Interrupt::EmergencyStop)
            .expect("interrupt");

        let mut runtime = runtime();
        runtime.register_robot(RobotSession::new(Box::new(adapter)));

        // A few poll periods give the Actor time to step the sim (which emits a
        // state update carrying the estop fault), observe it, and fire the Fast
        // Path.
        let poll = Duration::from_millis(DEFAULT_POLL_DT_MS + 10);
        for _ in 0..5 {
            tokio::time::sleep(poll).await;
            runtime.tick().await;
        }

        let safety = runtime.safety_events();
        assert!(
            safety
                .iter()
                .any(|e| e.robot_id == robot_id && e.kind == SafetyKind::EmergencyStop),
            "emergency stop should reach the fast path, got {safety:?}"
        );

        runtime.shutdown().await;
    }

    fn an_admin() -> Person {
        Person {
            sub: "u1".into(),
            role: "administrator".into(),
        }
    }

    /// Sets a stop of the whole fleet, as read back or engaged on the latch alone: nobody
    /// broadcasts it.
    pub(super) fn stop_all(runtime: &FleetRuntime) {
        let by = StoppedBy::unknown();
        let latch = runtime.estop_latch();
        latch.stop(StopScope::Fleet, LatchCause::Unknown, by);
    }

    pub(super) fn release(runtime: &FleetRuntime) {
        let released = runtime.estop_latch().release(None, an_admin());
        released.expect("a stop in force");
    }

    pub(super) fn resume(runtime: &FleetRuntime) {
        let resumed = runtime.estop_latch().resume(an_admin());
        resumed.expect("every stop released");
    }

    /// One robot's emergency stop stops that robot only: the others keep
    /// running and the fleet is not latched.
    #[tokio::test]
    async fn one_robots_estop_stops_only_that_robot() {
        // Robot A starts in emergency stop; robot B is healthy.
        let id_a = Uuid::new_v4();
        let id_b = Uuid::new_v4();
        let mut a = StubAdapter::new(StubAdapterConfig::new(id_a, nav_caps(), 1));
        a.interrupt(&Interrupt::EmergencyStop).expect("interrupt");
        let b = StubAdapter::new(StubAdapterConfig::new(id_b, nav_caps(), 2));

        let mut runtime = runtime();
        runtime.register_robot(RobotSession::new(Box::new(a)));
        runtime.register_robot(RobotSession::new(Box::new(b)));

        let poll = Duration::from_millis(DEFAULT_POLL_DT_MS + 10);
        for _ in 0..10 {
            tokio::time::sleep(poll).await;
            runtime.tick().await;
        }

        assert!(
            runtime.safety_events().iter().any(|e| e.robot_id == id_a),
            "A's stop is recorded"
        );
        assert_eq!(
            fault_of(&runtime, id_a),
            Some(RobotFaultState::EmergencyStop)
        );
        assert_ne!(
            fault_of(&runtime, id_b),
            Some(RobotFaultState::EmergencyStop),
            "one robot's stop must not stop another"
        );
        assert!(!runtime.estop_latch().is_engaged());
        assert!(!runtime.run_state().estop_latched);

        runtime.shutdown().await;
    }

    fn fault_of(runtime: &FleetRuntime, robot: Uuid) -> Option<RobotFaultState> {
        runtime
            .robot_snapshots()
            .into_iter()
            .find(|s| s.robot_id == robot)
            .map(|s| s.fault)
    }

    /// The fleet's latch, engaged by an immediate stop, stops a robot that joins
    /// after the broadcast, which it never heard.
    #[tokio::test]
    async fn the_fleet_latch_stops_a_robot_that_joins_later() {
        let first = Uuid::new_v4();
        let a = StubAdapter::new(StubAdapterConfig::new(first, nav_caps(), 1));
        let mut runtime = runtime();
        runtime.register_robot(RobotSession::new(Box::new(a)));
        runtime.begin_service("sol-1").expect("sol-1 starts");
        runtime.stop_for_solution("sol-1", true, None).await;
        let poll = Duration::from_millis(DEFAULT_POLL_DT_MS + 10);
        for _ in 0..5 {
            tokio::time::sleep(poll).await;
            runtime.tick().await;
        }
        assert!(runtime.estop_latch().is_engaged());
        assert!(runtime.run_state().estop_latched);

        let late = Uuid::new_v4();
        let c = StubAdapter::new(StubAdapterConfig::new(late, nav_caps(), 3));
        runtime.register_robot(RobotSession::new(Box::new(c)));
        for _ in 0..10 {
            tokio::time::sleep(poll).await;
            runtime.tick().await;
        }
        assert_eq!(
            fault_of(&runtime, late),
            Some(RobotFaultState::EmergencyStop),
            "a robot joining under the latch is stopped"
        );
        assert!(
            !runtime.safety_events().iter().any(|e| e.robot_id == late),
            "the latch's own stop is not a new one to broadcast"
        );

        runtime.shutdown().await;
    }

    /// The served solution's immediate stop is held like a robot's.
    #[tokio::test]
    async fn an_immediate_stop_latches_the_fleet() {
        let mut rt = runtime();
        rt.begin_service("sol-1").expect("sol-1 starts");
        rt.stop_for_solution("sol-1", true, None).await;
        assert_eq!(
            rt.estop_latch().state().stops[0].cause,
            LatchCause::ImmediateStop {
                solution: "sol-1".to_owned()
            }
        );
    }

    /// A robot that takes every command and never reports a stop: what the fleet
    /// sends it is all that can be observed.
    struct DeafPort {
        robot_id: Uuid,
        caps: Capabilities,
        sent: Arc<Mutex<Vec<String>>>,
        state_rx:
            Mutex<Option<std::sync::mpsc::Receiver<probe_fleet_interface::RobotStateUpdated>>>,
        event_rx: Mutex<Option<std::sync::mpsc::Receiver<RobotTaskEvent>>>,
        state_tx: std::sync::mpsc::Sender<probe_fleet_interface::RobotStateUpdated>,
        _event_tx: std::sync::mpsc::Sender<RobotTaskEvent>,
        /// Refuses every dispatch with this reason.
        refuse: Option<&'static str>,
    }

    impl DeafPort {
        fn new(robot_id: Uuid, sent: Arc<Mutex<Vec<String>>>) -> Self {
            let port = Self::unheard(robot_id, sent);
            port.state_tx
                .send(probe_fleet_interface::RobotStateUpdated::new(
                    robot_id,
                    0.0,
                    0.0,
                    0.0,
                    probe_fleet_interface::RobotRunState::Idle,
                ))
                .unwrap();
            port
        }

        /// One that has not reported yet.
        fn unheard(robot_id: Uuid, sent: Arc<Mutex<Vec<String>>>) -> Self {
            let (state_tx, state_rx) = std::sync::mpsc::channel();
            let (event_tx, event_rx) = std::sync::mpsc::channel();
            Self {
                robot_id,
                caps: nav_caps(),
                sent,
                state_rx: Mutex::new(Some(state_rx)),
                event_rx: Mutex::new(Some(event_rx)),
                state_tx,
                _event_tx: event_tx,
                refuse: None,
            }
        }
    }

    impl FleetInterfacePort for DeafPort {
        own_channel_port!();
        fn dispatch(
            &mut self,
            _task: &TaskSpec,
        ) -> Result<probe_fleet_interface::AdapterAck, probe_fleet_interface::AdapterError>
        {
            self.sent.lock().unwrap().push("dispatch".to_owned());
            Ok(self
                .refuse
                .map_or(probe_fleet_interface::AdapterAck::Accepted, |reason| {
                    probe_fleet_interface::AdapterAck::Rejected {
                        reason: reason.to_owned(),
                    }
                }))
        }
        fn interrupt(
            &mut self,
            interrupt: &Interrupt,
        ) -> Result<probe_fleet_interface::AdapterAck, probe_fleet_interface::AdapterError>
        {
            self.sent.lock().unwrap().push(format!("{interrupt:?}"));
            Ok(probe_fleet_interface::AdapterAck::Accepted)
        }
        fn release_stop(
            &mut self,
        ) -> Result<probe_fleet_interface::ReleaseReceipt, probe_fleet_interface::AdapterError>
        {
            self.sent.lock().unwrap().push("ReleaseStop".to_owned());
            Ok(probe_fleet_interface::ReleaseReceipt::answered(
                probe_fleet_interface::ReleaseAnswer::Taken,
            ))
        }
    }

    /// The fleet stops a robot again right after it let it out of a stop. The robot's last
    /// report is from before the release and says that it is stopped: the stop goes out all
    /// the same, after the release.
    #[tokio::test]
    async fn a_stop_goes_out_after_a_release_the_robot_has_not_reported_yet() {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let robot_id = Uuid::new_v4();
        let port = DeafPort::unheard(robot_id, Arc::clone(&sent));
        let mut stopped = probe_fleet_interface::RobotStateUpdated::new(
            robot_id,
            0.0,
            0.0,
            0.0,
            probe_fleet_interface::RobotRunState::Idle,
        );
        stopped.fault = RobotFaultState::EmergencyStop;
        port.state_tx.send(stopped).unwrap();
        let mut runtime = runtime();
        runtime.register_robot(RobotSession::new(Box::new(port)));
        let a_while = Duration::from_millis(DEFAULT_POLL_DT_MS * 3);
        tokio::time::sleep(a_while).await;
        let stop = || {
            let by = StoppedBy::unknown();
            let cause = LatchCause::RobotStoppedByPerson;
            let latch = runtime.estop_latch();
            latch.stop(StopScope::Robot(robot_id), cause, by);
        };
        stop();
        tokio::time::sleep(a_while).await;
        assert_eq!(*sent.lock().unwrap(), [""; 0], "it says it is stopped");
        release(&runtime);
        tokio::time::sleep(a_while).await;
        stop();
        tokio::time::sleep(a_while).await;
        assert_eq!(*sent.lock().unwrap(), ["ReleaseStop", "EmergencyStop"]);

        runtime.shutdown().await;
    }

    /// A robot that connects is handed how the fleet's stops stand with it: stopped, then
    /// standing until the resume though it says it holds no pause, then neither. A stop of
    /// another robot is not named to it.
    #[tokio::test]
    async fn a_handover_names_the_stage_of_the_fleets_stop() {
        let handed = async |runtime: &mut FleetRuntime| {
            let inits = Arc::new(Mutex::new(Vec::new()));
            let robot = Uuid::new_v4();
            let port = AnnouncingPort::new(robot, Arc::clone(&inits));
            runtime.register_robot(RobotSession::new(Box::new(port)));
            for _ in 0..5 {
                tokio::time::sleep(Duration::from_millis(DEFAULT_POLL_DT_MS + 10)).await;
                runtime.tick().await;
            }
            let inits = inits.lock().unwrap();
            let init = inits.last().expect("handed over");
            (init.emergency_stop, init.paused)
        };
        let mut runtime = runtime();
        assert_eq!(handed(&mut runtime).await, (false, false));
        let another = runtime.handles[0].robot_id;
        runtime.estop_latch().stop(
            StopScope::Robot(another),
            LatchCause::RobotStoppedByPerson,
            StoppedBy::unknown(),
        );
        assert_eq!(handed(&mut runtime).await, (false, false));
        stop_all(&runtime);
        assert!(handed(&mut runtime).await.0);
        release(&runtime);
        assert_eq!(handed(&mut runtime).await, (false, true));
        resume(&runtime);
        assert_eq!(handed(&mut runtime).await, (false, false));

        runtime.shutdown().await;
    }

    /// Under the latch nothing is dispatched, and a robot that keeps reporting no
    /// stop is sent one again about once a second, not every poll. The work goes out once
    /// the fleet is resumed, and not for the release alone.
    #[tokio::test]
    async fn nothing_is_dispatched_under_the_latch_and_a_robot_not_stopped_is_stopped_again() {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let mut runtime = runtime();
        stop_all(&runtime);
        runtime.register_robot(RobotSession::new(Box::new(DeafPort::new(
            Uuid::new_v4(),
            Arc::clone(&sent),
        ))));
        runtime.submit_mission(nav_mission()).unwrap();

        let poll = Duration::from_millis(DEFAULT_POLL_DT_MS + 10);
        let until = std::time::Instant::now() + Duration::from_millis(2500);
        while std::time::Instant::now() < until {
            tokio::time::sleep(poll).await;
            runtime.tick().await;
        }
        let under = sent.lock().unwrap().clone();
        assert!(!under.iter().any(|c| c == "dispatch"), "{under:?}");
        let stops = under.iter().filter(|c| *c == "EmergencyStop").count();
        assert!((2..=4).contains(&stops), "about one a second: {under:?}");

        release(&runtime);
        for _ in 0..5 {
            tokio::time::sleep(poll).await;
            runtime.tick().await;
        }
        let released = sent.lock().unwrap().clone();
        assert!(!released.iter().any(|c| c == "dispatch"), "{released:?}");
        resume(&runtime);
        for _ in 0..5 {
            tokio::time::sleep(poll).await;
            runtime.tick().await;
        }
        let after = sent.lock().unwrap().clone();
        assert!(after.iter().any(|c| c == "dispatch"), "{after:?}");
        assert_eq!(
            after.iter().filter(|c| *c == "EmergencyStop").count(),
            stops,
            "released: no more stops"
        );

        runtime.shutdown().await;
    }

    /// A robot that refuses its work is not sent it again every tick: its
    /// refusal reaches the core, which waits before offering the work again.
    #[tokio::test]
    async fn work_a_robot_refuses_is_not_sent_again_every_tick() {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let mut runtime = runtime();
        let mut port = DeafPort::new(Uuid::new_v4(), Arc::clone(&sent));
        port.refuse = Some("drop without an equipment step");
        runtime.register_robot(RobotSession::new(Box::new(port)));
        runtime.submit_mission(nav_mission()).unwrap();

        let ticks = 25;
        for _ in 0..ticks {
            tokio::time::sleep(Duration::from_millis(DEFAULT_POLL_DT_MS + 10)).await;
            runtime.tick().await;
        }
        let sends = sent
            .lock()
            .unwrap()
            .iter()
            .filter(|c| *c == "dispatch")
            .count();
        assert!((1..=4).contains(&sends), "{sends} sends in {ticks} ticks");

        runtime.shutdown().await;
    }

    /// A robot that has not reported is left to the offline path: the latch does
    /// not send to a robot it cannot know is not stopped.
    #[tokio::test]
    async fn the_latch_sends_nothing_to_a_robot_that_has_not_reported() {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let mut runtime = runtime();
        stop_all(&runtime);
        runtime.register_robot(RobotSession::new(Box::new(DeafPort::unheard(
            Uuid::new_v4(),
            Arc::clone(&sent),
        ))));
        for _ in 0..5 {
            tokio::time::sleep(Duration::from_millis(DEFAULT_POLL_DT_MS + 10)).await;
            runtime.tick().await;
        }
        assert!(sent.lock().unwrap().is_empty());

        runtime.shutdown().await;
    }

    /// Under the latch a traffic resume is not delivered but handed back, so the
    /// robot stays paused and the core decides it again; a pause still goes out.
    #[tokio::test]
    async fn the_latch_holds_a_resume_back_and_lets_a_pause_through() {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let robot_id = Uuid::new_v4();
        let mut runtime = runtime();
        runtime.register_robot(RobotSession::new(Box::new(DeafPort::new(
            robot_id,
            Arc::clone(&sent),
        ))));
        let intents = |interrupt| {
            vec![crate::fleet_core::InterruptIntent {
                robot_id,
                interrupt,
            }]
        };
        stop_all(&runtime);
        runtime.deliver_traffic(&intents(Interrupt::Resume)).await;
        runtime.deliver_traffic(&intents(Interrupt::Pause)).await;
        assert!(matches!(
            runtime.undelivered_rx.try_recv(),
            Ok((id, Interrupt::Resume)) if id == robot_id
        ));
        tokio::time::sleep(Duration::from_millis(DEFAULT_POLL_DT_MS * 3)).await;
        let under = sent.lock().unwrap().clone();
        assert!(under.iter().any(|c| c == "Pause"), "{under:?}");
        assert!(!under.iter().any(|c| c == "Resume"), "{under:?}");

        release(&runtime);
        runtime.deliver_traffic(&intents(Interrupt::Resume)).await;
        tokio::time::sleep(Duration::from_millis(DEFAULT_POLL_DT_MS * 3)).await;
        assert!(!sent.lock().unwrap().iter().any(|c| c == "Resume"));
        resume(&runtime);
        runtime.deliver_traffic(&intents(Interrupt::Resume)).await;
        tokio::time::sleep(Duration::from_millis(DEFAULT_POLL_DT_MS * 3)).await;
        assert!(sent.lock().unwrap().iter().any(|c| c == "Resume"));

        runtime.shutdown().await;
    }

    /// Until the stored latch is read, nothing is dispatched and no resume goes
    /// out, as if a stop stood; but no stop is sent for it. Once it is read
    /// released, the work goes out.
    #[tokio::test]
    async fn an_unread_latch_holds_dispatch_and_resume_and_sends_no_stop() {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let robot_id = Uuid::new_v4();
        let mut runtime = runtime();
        runtime.estop_latch().await_stored();
        runtime.register_robot(RobotSession::new(Box::new(DeafPort::new(
            robot_id,
            Arc::clone(&sent),
        ))));
        runtime.submit_mission(nav_mission()).unwrap();

        let poll = Duration::from_millis(DEFAULT_POLL_DT_MS + 10);
        for _ in 0..8 {
            tokio::time::sleep(poll).await;
            runtime.tick().await;
        }
        runtime
            .deliver_traffic(&[crate::fleet_core::InterruptIntent {
                robot_id,
                interrupt: Interrupt::Resume,
            }])
            .await;
        tokio::time::sleep(poll).await;
        let under = sent.lock().unwrap().clone();
        assert!(!under.iter().any(|c| c == "dispatch"), "{under:?}");
        assert!(!under.iter().any(|c| c == "Resume"), "{under:?}");
        assert!(!under.iter().any(|c| c == "EmergencyStop"), "{under:?}");

        runtime.estop_latch().mark_read();
        for _ in 0..5 {
            tokio::time::sleep(poll).await;
            runtime.tick().await;
        }
        assert!(sent.lock().unwrap().iter().any(|c| c == "dispatch"));

        runtime.shutdown().await;
    }

    /// A latch unread past its grace, and a latch write the database did not
    /// take, each stand as a fleet alarm and clear once they end; the run state
    /// tells an unread latch apart from an engaged one.
    #[tokio::test]
    async fn an_unread_or_unsaved_latch_stands_as_an_alarm_until_it_ends() {
        let standing =
            |rt: &FleetRuntime, code: &str| rt.active_alarms().any(|a| a.code.as_str() == code);
        let unread = crate::fleet_core::ESTOP_LATCH_UNREAD_CODE;
        let not_saved = crate::fleet_core::ESTOP_LATCH_NOT_SAVED_CODE;
        let mut runtime = runtime();
        runtime.estop_latch().await_stored();
        runtime.tick().await;
        assert!(!standing(&runtime, unread), "within its grace");
        assert!(runtime.run_state().estop_latch_unread);
        assert!(!runtime.run_state().estop_latched);

        runtime.latch_unread_grace = Duration::ZERO;
        runtime.tick().await;
        assert!(standing(&runtime, unread));
        runtime.estop_latch().mark_read();
        runtime.tick().await;
        assert!(!standing(&runtime, unread));
        assert!(!runtime.run_state().estop_latch_unread);

        runtime.estop_latch().note_saved(false);
        runtime.tick().await;
        assert!(standing(&runtime, not_saved));
        runtime.estop_latch().note_saved(true);
        runtime.tick().await;
        assert!(!standing(&runtime, not_saved));

        runtime.shutdown().await;
    }

    /// A robot that announces one boot and records the handovers it is sent.
    struct AnnouncingPort {
        robot_id: Uuid,
        caps: Capabilities,
        inits: Arc<Mutex<Vec<InitRobot>>>,
        state_rx:
            Mutex<Option<std::sync::mpsc::Receiver<probe_fleet_interface::RobotStateUpdated>>>,
        event_rx: Mutex<Option<std::sync::mpsc::Receiver<RobotTaskEvent>>>,
        announce_rx: Mutex<Option<std::sync::mpsc::Receiver<probe_fleet_interface::RobotAnnounce>>>,
        senders: (
            std::sync::mpsc::Sender<probe_fleet_interface::RobotStateUpdated>,
            std::sync::mpsc::Sender<RobotTaskEvent>,
            std::sync::mpsc::Sender<probe_fleet_interface::RobotAnnounce>,
        ),
    }

    impl AnnouncingPort {
        fn new(robot_id: Uuid, inits: Arc<Mutex<Vec<InitRobot>>>) -> Self {
            let (state_tx, state_rx) = std::sync::mpsc::channel();
            let (event_tx, event_rx) = std::sync::mpsc::channel();
            let (announce_tx, announce_rx) = std::sync::mpsc::channel();
            state_tx
                .send(probe_fleet_interface::RobotStateUpdated::new(
                    robot_id,
                    0.0,
                    0.0,
                    0.0,
                    probe_fleet_interface::RobotRunState::Idle,
                ))
                .unwrap();
            announce_tx
                .send(probe_fleet_interface::RobotAnnounce {
                    unsaid: Vec::new(),
                    robot_id,
                    boot_id: "boot-1".to_owned(),
                    software_version: "1.0.0".to_owned(),
                    contract_version: 1,
                    model: "m".to_owned(),
                    capabilities: vec![capability::NAVIGATION.to_owned()],
                    load_types: None,
                    announced_at_ms: 0,
                    drive: None,
                    hardware: None,
                    software_features: Vec::new(),
                    counters_chain_id: String::new(),
                    host_id: String::new(),
                    slots: Vec::new(),
                })
                .unwrap();
            Self {
                robot_id,
                caps: nav_caps(),
                inits,
                state_rx: Mutex::new(Some(state_rx)),
                event_rx: Mutex::new(Some(event_rx)),
                announce_rx: Mutex::new(Some(announce_rx)),
                senders: (state_tx, event_tx, announce_tx),
            }
        }
    }

    impl FleetInterfacePort for AnnouncingPort {
        own_channel_port!();
        fn dispatch(
            &mut self,
            _task: &TaskSpec,
        ) -> Result<probe_fleet_interface::AdapterAck, probe_fleet_interface::AdapterError>
        {
            Ok(probe_fleet_interface::AdapterAck::Accepted)
        }
        fn interrupt(
            &mut self,
            _interrupt: &Interrupt,
        ) -> Result<probe_fleet_interface::AdapterAck, probe_fleet_interface::AdapterError>
        {
            Ok(probe_fleet_interface::AdapterAck::Accepted)
        }
        fn subscribe_announce(
            &self,
        ) -> Option<std::sync::mpsc::Receiver<probe_fleet_interface::RobotAnnounce>> {
            self.announce_rx.lock().unwrap().take()
        }
        fn init(
            &mut self,
            init: &InitRobot,
        ) -> Result<probe_fleet_interface::AdapterAck, probe_fleet_interface::AdapterError>
        {
            self.inits.lock().unwrap().push(init.clone());
            Ok(probe_fleet_interface::AdapterAck::Accepted)
        }
    }

    /// A robot the fleet sets its model's own settings on, driven by hand.
    struct SetRobot {
        runtime: FleetRuntime,
        id: Uuid,
        inits: Arc<Mutex<Vec<InitRobot>>>,
        syncs: Arc<Mutex<Vec<probe_fleet_interface::SyncRobot>>>,
        states: std::sync::mpsc::Sender<probe_fleet_interface::RobotStateUpdated>,
        announces: std::sync::mpsc::Sender<probe_fleet_interface::RobotAnnounce>,
        reports: std::sync::mpsc::Sender<probe_fleet_interface::RobotSettingsReport>,
    }

    impl SetRobot {
        /// Declared `settings` and announced as `boot-1`, whose software names
        /// `features`.
        fn declared(settings: crate::robot_settings::DeclaredSettings, features: &[&str]) -> Self {
            let id = Uuid::new_v4();
            let inits = Arc::new(Mutex::new(Vec::new()));
            let syncs = Arc::new(Mutex::new(Vec::new()));
            let inner = AnnouncingPort::new(id, Arc::clone(&inits));
            let (states, announces) = (inner.senders.0.clone(), inner.senders.2.clone());
            let (reports, settings_rx) = std::sync::mpsc::channel();
            let mut runtime = runtime();
            runtime.settings_syncs =
                SettingsTracker::with_pace(Duration::from_millis(20), Duration::from_millis(100));
            let mut robot = Self {
                runtime,
                id,
                inits,
                syncs: Arc::clone(&syncs),
                states,
                announces,
                reports,
            };
            robot.declare(settings);
            robot.announce("boot-1", features);
            let port = ReportingPort {
                inner: SettingsPort { inner, syncs },
                settings_rx: Mutex::new(Some(settings_rx)),
            };
            robot
                .runtime
                .register_robot(RobotSession::new(Box::new(port)).with_serial_number("SIM-07"));
            robot
        }

        fn declare(&mut self, settings: crate::robot_settings::DeclaredSettings) {
            self.declare_with(settings, Vec::new());
        }

        /// As [`declare`](Self::declare), of a model with `slots`.
        fn declare_with(
            &mut self,
            settings: crate::robot_settings::DeclaredSettings,
            slots: Vec<crate::deck::DeclaredSlot>,
        ) {
            let roster = vec![RobotDeclaration {
                serial_number: "SIM-07".to_owned(),
                robot_id: self.id,
                capabilities: nav_caps(),
                longer_side_m: None,
                deviation: Some(probe_fleet_interface::DeviationLimits {
                    path_mm: 500,
                    heading_mrad: 785,
                }),
                drive: crate::drive_settings::ModelDrive::default(),
                settings,
                slots,
                model_id: None,
                footprint: None,
            }];
            self.runtime.apply_robot_roster("sol-1", roster, None);
        }

        fn announce(&self, boot: &str, features: &[&str]) {
            self.announce_slots(boot, features, &[]);
        }

        /// As [`announce`](Self::announce), naming `slots`.
        fn announce_slots(&self, boot: &str, features: &[&str], slots: &[&str]) {
            self.announces
                .send(probe_fleet_interface::RobotAnnounce {
                    unsaid: Vec::new(),
                    robot_id: self.id,
                    boot_id: boot.to_owned(),
                    software_version: "1.0.0".to_owned(),
                    contract_version: probe_fleet_interface::CONTRACT_VERSION,
                    model: "m".to_owned(),
                    capabilities: vec![capability::NAVIGATION.to_owned()],
                    load_types: None,
                    announced_at_ms: 0,
                    drive: None,
                    hardware: None,
                    software_features: features.iter().map(|f| (*f).to_owned()).collect(),
                    counters_chain_id: String::new(),
                    host_id: String::new(),
                    slots: slots.iter().map(|slot| (*slot).to_owned()).collect(),
                })
                .unwrap();
        }

        /// The robot's frame past the handover of `boot`, holding settings of `hash`.
        fn holds(&self, boot: &str, hash: Option<String>) {
            let mut frame = probe_fleet_interface::RobotStateUpdated::new(
                self.id,
                0.0,
                0.0,
                0.0,
                probe_fleet_interface::RobotRunState::Idle,
            );
            frame.handover = probe_fleet_interface::HandoverReport {
                boot_id: Some(boot.to_owned()),
                handover_boot_id: Some(boot.to_owned()),
                robot_settings_hash: hash,
                ..probe_fleet_interface::HandoverReport::default()
            };
            self.states.send(frame).unwrap();
        }

        /// The robot says it refuses `refused` of the settings of `hash`.
        fn refuses(&self, boot: &str, hash: &str, refused: &[(&str, &str)]) {
            let report = probe_fleet_interface::RobotSettingsReport {
                boot_id: boot.to_owned(),
                hash: hash.to_owned(),
                refused: refused
                    .iter()
                    .map(|(path, reason)| probe_fleet_interface::SettingRefused::new(*path, reason))
                    .collect(),
                ..probe_fleet_interface::RobotSettingsReport::default()
            };
            self.reports.send(report).unwrap();
        }

        /// The hash of the settings last sent, in a handover or an update.
        fn sent_hash(&self) -> String {
            let update = self.syncs.lock().unwrap().last().map(|s| s.hash.clone());
            update.unwrap_or_else(|| {
                let inits = self.inits.lock().unwrap();
                inits
                    .last()
                    .expect("handed over")
                    .robot_settings_hash
                    .clone()
            })
        }

        /// The params of the alarm `code` standing on the robot.
        fn alarm(&self, code: &str) -> Option<std::collections::BTreeMap<String, String>> {
            self.runtime
                .core
                .active_alarms()
                .find(|a| a.code.as_str() == code && a.source == self.id.to_string())
                .map(|a| a.params.clone())
        }
    }

    fn declared_settings(json: serde_json::Value) -> crate::robot_settings::DeclaredSettings {
        crate::robot_settings::DeclaredSettings {
            settings: serde_json::from_value(json).unwrap(),
            refused: Vec::new(),
        }
    }

    /// The time after which a blocked robot is in danger, set on the console, goes to the
    /// robots beside what their model sets, and to one whose model sets nothing. At the
    /// robots' own time they are handed none: a robot that takes no alarm settings has
    /// nothing to refuse then.
    #[tokio::test]
    async fn the_time_a_blocked_robot_is_given_goes_to_the_robots() {
        use probe_fleet_interface::handover::features::SETTINGS_MODEL;

        for model in [
            serde_json::json!({}),
            serde_json::json!({ "alarms": { "resume_hold_ms": 4_000 } }),
        ] {
            let mut robot = SetRobot::declared(declared_settings(model.clone()), &[SETTINGS_MODEL]);
            ticks(&mut robot.runtime).await;
            let init = robot.inits.lock().unwrap().last().cloned().expect("handed");
            let own = init.robot_settings.expect("said");
            let given = |set: &probe_fleet_interface::RobotSettings| {
                let alarms = set.model.alarms.as_ref();
                alarms.and_then(|alarms| alarms.blocked_danger_ms)
            };
            assert_eq!(given(&own), None);
            robot.holds("boot-1", Some(own.hash()));
            ticks(&mut robot.runtime).await;

            let last = |robot: &SetRobot| {
                let sync = robot.syncs.lock().unwrap().last().cloned().expect("sent");
                let probe_fleet_interface::SyncScope::RobotSettings { settings } = sync.scope
                else {
                    panic!("settings: {:?}", sync.scope);
                };
                (settings, sync.generation)
            };
            robot.runtime.drive_stall.apply_s(30, 240).unwrap();
            ticks(&mut robot.runtime).await;
            let (longer, first) = last(&robot);
            assert_eq!(given(&longer), Some(240_000), "{model}");
            let hold = |set: &probe_fleet_interface::RobotSettings| {
                set.model.alarms.as_ref().and_then(|a| a.resume_hold_ms)
            };
            assert_eq!(hold(&longer), hold(&own), "what the model sets stands");
            robot.holds("boot-1", Some(longer.hash()));
            ticks(&mut robot.runtime).await;

            robot.runtime.drive_stall.apply_s(30, 180).unwrap();
            ticks(&mut robot.runtime).await;
            let (back, second) = last(&robot);
            assert_eq!(back, own, "their own time again");
            assert!(second > first);
        }
    }

    /// A robot that does not name the feature is handed the deviation limits and the
    /// drive alone, under the hash of those: it reports that hash and is sent nothing
    /// again, and an alarm says what it does not take. Once it comes back on software
    /// that takes them it is handed all.
    #[tokio::test]
    async fn an_older_robot_is_handed_what_it_takes_and_is_not_sent_it_again() {
        use probe_fleet_interface::handover::features::SETTINGS_MODEL;

        let mut robot = SetRobot::declared(
            declared_settings(serde_json::json!({
                "start_warning": { "warning_ms": 3_000 },
                "fork": { "wait_ms": 30_000 },
            })),
            &[],
        );
        ticks(&mut robot.runtime).await;
        let init = robot.inits.lock().unwrap().last().cloned().expect("handed");
        let settings = init.robot_settings.expect("said");
        assert!(settings.model.is_empty() && settings.deviation.is_some());
        assert_eq!(init.robot_settings_hash, settings.hash());

        // The robot works the hash out itself, as one that never read it does.
        robot.holds("boot-1", Some(settings.hash()));
        for _ in 0..3 {
            ticks(&mut robot.runtime).await;
        }
        assert!(robot.syncs.lock().unwrap().is_empty(), "never sent again");
        assert_eq!(robot.alarm(SETTINGS_UNDELIVERED_CODE), None);
        let told = robot.alarm(SETTINGS_UNSUPPORTED_CODE).expect("told");
        assert_eq!(told["path"], "start_warning, fork");

        // A newer value of the same groups is nothing new to that robot either.
        robot.declare(declared_settings(serde_json::json!({
            "fork": { "wait_ms": 40_000 },
        })));
        ticks(&mut robot.runtime).await;
        assert!(robot.syncs.lock().unwrap().is_empty());
        let told = robot.alarm(SETTINGS_UNSUPPORTED_CODE).expect("still");
        assert_eq!(told["path"], "fork");

        robot.announce("boot-2", &[SETTINGS_MODEL]);
        ticks(&mut robot.runtime).await;
        let init = robot.inits.lock().unwrap().last().cloned().unwrap();
        assert_eq!(init.boot_id, "boot-2");
        assert_eq!(init.robot_settings.unwrap().model.groups(), ["fork"]);
        robot.holds("boot-2", Some(init.robot_settings_hash));
        ticks(&mut robot.runtime).await;
        assert_eq!(robot.alarm(SETTINGS_UNSUPPORTED_CODE), None);
        assert_eq!(robot.alarm(SETTINGS_UNDELIVERED_CODE), None);

        robot.runtime.shutdown().await;
    }

    /// The faces of a model's slots go to a robot that works by slots. One that does not is
    /// handed what it was before, under the hash of that, and is sent nothing for them.
    #[tokio::test]
    async fn a_deck_goes_only_to_a_robot_that_works_by_slots() {
        use probe_fleet_interface::handover::features::{PAYLOAD_SLOTS, SETTINGS_MODEL};

        let fork = || declared_settings(serde_json::json!({ "fork": { "wait_ms": 30_000 } }));
        let slots = |faces: &[&[i32]]| -> Vec<crate::deck::DeclaredSlot> {
            faces
                .iter()
                .zip(1..)
                .map(|(faces, n)| crate::deck::DeclaredSlot {
                    id: format!("A{n}"),
                    enabled: true,
                    body_offset: None,
                    transfer_mrad: faces.to_vec(),
                    accepts: Vec::new(),
                })
                .collect()
        };
        let mut robot = SetRobot::declared(fork(), &[SETTINGS_MODEL]);
        ticks(&mut robot.runtime).await;
        let before = robot.sent_hash();
        robot.holds("boot-1", Some(before.clone()));
        for faces in [&[&[][..], &[]], &[&[1_571][..], &[]]] {
            robot.declare_with(fork(), slots(faces));
            for _ in 0..3 {
                ticks(&mut robot.runtime).await;
            }
            assert_eq!(robot.sent_hash(), before, "{faces:?}");
            assert!(robot.syncs.lock().unwrap().is_empty(), "nothing new to it");
        }
        assert_eq!(robot.alarm(SETTINGS_UNDELIVERED_CODE), None);
        assert_eq!(robot.alarm(SETTINGS_REFUSED_CODE), None);

        robot.announce("boot-2", &[SETTINGS_MODEL, PAYLOAD_SLOTS]);
        ticks(&mut robot.runtime).await;
        let init = robot.inits.lock().unwrap().last().cloned().unwrap();
        let settings = init.robot_settings.expect("said");
        let faces: Vec<_> = (settings.deck.iter())
            .map(|slot| (slot.slot.as_str(), slot.transfer_mrad.as_slice()))
            .collect();
        assert_eq!(faces, [("A1", &[1_571][..]), ("A2", &[])]);
        assert_eq!(init.robot_settings_hash, settings.hash());
        assert_ne!(settings.hash(), before);

        robot.runtime.shutdown().await;
    }

    /// What a robot's report says of each slot reaches the judgement of that slot, once the
    /// robot names the slots of its model; named otherwise, they are the robot's no more and
    /// an alarm says so.
    #[tokio::test]
    async fn what_each_slot_reads_comes_with_the_robots_report() {
        use crate::fleet_core::DECK_MISMATCH_CODE;
        use probe_fleet_interface::SlotLoad;
        use probe_fleet_interface::handover::features::PAYLOAD_SLOTS;

        let deck = ["A1", "A2"].map(|id| crate::deck::DeclaredSlot {
            id: id.to_owned(),
            enabled: id == "A1",
            body_offset: None,
            transfer_mrad: Vec::new(),
            accepts: Vec::new(),
        });
        let nothing = || declared_settings(serde_json::json!({}));
        let mut robot = SetRobot::declared(nothing(), &[]);
        robot.declare_with(nothing(), deck.to_vec());
        let reads = |robot: &SetRobot| {
            let mut frame = probe_fleet_interface::RobotStateUpdated::new(
                robot.id,
                0.0,
                0.0,
                0.0,
                probe_fleet_interface::RobotRunState::Idle,
            );
            frame.handover.boot_id = Some("boot-2".to_owned());
            frame.slot_loads = vec![
                SlotLoad::new("A1", Some(false)),
                SlotLoad::new("A2", Some(true)),
            ];
            robot.states.send(frame).unwrap();
        };
        robot.announce_slots("boot-2", &[PAYLOAD_SLOTS], &["A1", "A2"]);
        reads(&robot);
        ticks(&mut robot.runtime).await;
        let shown = robot.runtime.decks_shown();
        let read: Vec<_> = shown[&robot.id]
            .iter()
            .map(|s| (s.slot.as_str(), s.reads))
            .collect();
        assert_eq!(read, [("A1", Some(false)), ("A2", Some(true))]);
        let states = robot.runtime.robot_states();
        assert_eq!(states[0].reported_load, Some(true), "one of them is full");
        assert_eq!(robot.alarm(DECK_MISMATCH_CODE), None);

        robot.announce_slots("boot-2", &[PAYLOAD_SLOTS], &["A1"]);
        ticks(&mut robot.runtime).await;
        assert!(robot.runtime.decks_shown().is_empty());
        let params = robot.alarm(DECK_MISMATCH_CODE).expect("the slots differ");
        assert_eq!(params["model_only"], "A2");
        robot.runtime.shutdown().await;
    }

    /// A robot whose channel carries no settings reports no hash of any: it is sent
    /// none, and stands no alarm for them.
    #[tokio::test]
    async fn a_robot_that_takes_no_settings_at_all_stands_no_alarm() {
        let mut robot = SetRobot::declared(
            declared_settings(serde_json::json!({ "fork": { "wait_ms": 30_000 } })),
            &[],
        );
        robot.holds("boot-1", None);
        ticks(&mut robot.runtime).await;
        assert!(robot.syncs.lock().unwrap().is_empty());
        assert_eq!(robot.alarm(SETTINGS_UNSUPPORTED_CODE), None);
        assert_eq!(robot.alarm(SETTINGS_REFUSED_CODE), None);
        robot.runtime.shutdown().await;
    }

    /// What a robot refuses stands an alarm naming it, and falls once it refuses
    /// nothing of what the fleet sets now. A report on other settings than those, one
    /// still on its way or an old one, changes nothing.
    #[tokio::test]
    async fn settings_a_robot_refuses_are_shown_until_it_takes_them() {
        use probe_fleet_interface::handover::features::SETTINGS_MODEL;

        let mut robot = SetRobot::declared(
            declared_settings(serde_json::json!({
                "after_charge": { "contactor": true },
                "fork": { "wait_ms": 30_000 },
            })),
            &[SETTINGS_MODEL],
        );
        ticks(&mut robot.runtime).await;
        let first = robot.sent_hash();
        robot.holds("boot-1", Some(first.clone()));
        robot.refuses(
            "boot-1",
            &first,
            &[
                ("after_charge.contactor", "not_fitted"),
                ("fork", "not_fitted"),
            ],
        );
        ticks(&mut robot.runtime).await;
        let told = robot.alarm(SETTINGS_REFUSED_CODE).expect("told");
        assert_eq!(told["path"], "after_charge.contactor, fork");
        assert_eq!(told["reason"], "not_fitted");
        assert_eq!(robot.alarm(SETTINGS_UNDELIVERED_CODE), None);
        assert!(robot.syncs.lock().unwrap().is_empty(), "taken as it is");

        // The setting is corrected: until the robot answers the new ones, what it
        // refused stands.
        robot.declare(declared_settings(serde_json::json!({
            "after_charge": { "contactor": false },
        })));
        ticks(&mut robot.runtime).await;
        let second = robot.sent_hash();
        assert_ne!(first, second);
        robot.refuses("boot-1", &first, &[]);
        ticks(&mut robot.runtime).await;
        assert!(robot.alarm(SETTINGS_REFUSED_CODE).is_some());

        robot.holds("boot-1", Some(second.clone()));
        robot.refuses("boot-1", &second, &[]);
        ticks(&mut robot.runtime).await;
        assert_eq!(robot.alarm(SETTINGS_REFUSED_CODE), None);

        robot.runtime.shutdown().await;
    }

    /// A robot that booted again has taken its handover before it says what it makes of the
    /// settings: what it refused stands until it says.
    #[tokio::test]
    async fn settings_a_robot_refused_stand_past_its_boot_until_it_says_anew() {
        use probe_fleet_interface::handover::features::SETTINGS_MODEL;

        let contactor = serde_json::json!({ "after_charge": { "contactor": true } });
        let mut robot = SetRobot::declared(declared_settings(contactor), &[SETTINGS_MODEL]);
        ticks(&mut robot.runtime).await;
        let hash = robot.sent_hash();
        let refused = [("after_charge.contactor", "not_fitted")];
        robot.holds("boot-1", Some(hash.clone()));
        robot.refuses("boot-1", &hash, &refused);
        ticks(&mut robot.runtime).await;
        assert!(robot.alarm(SETTINGS_REFUSED_CODE).is_some());

        robot.announce("boot-2", &[SETTINGS_MODEL]);
        robot.holds("boot-2", Some(hash.clone()));
        ticks(&mut robot.runtime).await;
        assert!(robot.alarm(SETTINGS_REFUSED_CODE).is_some(), "unsaid yet");
        robot.refuses("boot-2", &hash, &[]);
        ticks(&mut robot.runtime).await;
        assert_eq!(robot.alarm(SETTINGS_REFUSED_CODE), None);

        robot.runtime.shutdown().await;
    }

    /// The console is told what the robot said of the settings it is handed now: what an
    /// earlier boot said, or what it said of others, is not shown against them.
    #[tokio::test]
    async fn a_robots_settings_are_read_with_what_it_said_of_these() {
        use probe_fleet_interface::handover::features::SETTINGS_MODEL;

        let fork = serde_json::json!({ "fork": { "wait_ms": 30_000 } });
        // Older than the settings: it says the hash of what it is handed, and is handed
        // none of its model's.
        let mut robot = SetRobot::declared(declared_settings(fork.clone()), &[]);
        ticks(&mut robot.runtime).await;
        robot.holds("boot-1", Some(robot.sent_hash()));
        ticks(&mut robot.runtime).await;
        let read = |robot: &SetRobot| {
            let live = robot.runtime.robot_settings_of(robot.id).expect("held");
            serde_json::to_value(live).unwrap()
        };
        let older = read(&robot);
        assert_eq!(older["sent"], serde_json::json!({}));
        assert_eq!(older["takes_settings"], false);
        assert_eq!(older["refused"], serde_json::json!([]));

        // Updated, it is handed them; until it says what it makes of them nothing of
        // its earlier boot stands in.
        robot.refuses("boot-1", &robot.sent_hash(), &[("panel", "unsupported")]);
        robot.announce("boot-2", &[SETTINGS_MODEL]);
        ticks(&mut robot.runtime).await;
        let updated = read(&robot);
        assert_eq!(updated["sent"], fork);
        assert_eq!(updated["takes_settings"], true);
        assert_eq!(updated["refused"], serde_json::json!([]));

        let hash = robot.sent_hash();
        robot.holds("boot-2", Some(hash.clone()));
        robot.refuses("boot-2", &hash, &[("fork", "not_fitted")]);
        ticks(&mut robot.runtime).await;
        assert_eq!(read(&robot)["refused"][0]["path"], "fork");

        assert_eq!(robot.runtime.robot_settings_of(Uuid::new_v4()), None);
        robot.runtime.shutdown().await;
    }

    /// What the fleet itself leaves out of a robot's settings stands the same alarm,
    /// beside what the robot refuses, and falls with a roster that puts it right.
    #[tokio::test]
    async fn settings_the_fleet_leaves_out_are_shown_until_the_roster_is_right() {
        use probe_fleet_interface::handover::features::SETTINGS_MODEL;

        let panel = serde_json::json!({ "panel": { "long_press_ms": 10_000 } });
        let mut robot = SetRobot::declared(
            crate::robot_settings::DeclaredSettings {
                refused: vec![probe_fleet_interface::SettingRefused::new(
                    "fork.wait_ms",
                    "out_of_range",
                )],
                ..declared_settings(panel.clone())
            },
            &[SETTINGS_MODEL],
        );
        ticks(&mut robot.runtime).await;
        let hash = robot.sent_hash();
        robot.holds("boot-1", Some(hash.clone()));
        robot.refuses("boot-1", &hash, &[("panel", "unsupported")]);
        ticks(&mut robot.runtime).await;
        let told = robot.alarm(SETTINGS_REFUSED_CODE).expect("told");
        assert_eq!(
            told["path"],
            "fork.wait_ms (out_of_range), panel (unsupported)"
        );
        assert_eq!(told["reason"], "several");

        robot.declare(declared_settings(panel));
        robot.refuses("boot-1", &hash, &[]);
        ticks(&mut robot.runtime).await;
        assert_eq!(robot.alarm(SETTINGS_REFUSED_CODE), None);

        robot.runtime.shutdown().await;
    }

    /// An announcing robot that also reports its lifetime counters.
    struct CountingPort {
        inner: AnnouncingPort,
        counters_rx: Mutex<Option<std::sync::mpsc::Receiver<probe_fleet_interface::RobotCounters>>>,
    }

    impl FleetInterfacePort for CountingPort {
        inner_port!();
        fn dispatch(
            &mut self,
            task: &TaskSpec,
        ) -> Result<probe_fleet_interface::AdapterAck, probe_fleet_interface::AdapterError>
        {
            self.inner.dispatch(task)
        }
        fn interrupt(
            &mut self,
            interrupt: &Interrupt,
        ) -> Result<probe_fleet_interface::AdapterAck, probe_fleet_interface::AdapterError>
        {
            self.inner.interrupt(interrupt)
        }
        fn subscribe_counters(
            &self,
        ) -> Option<std::sync::mpsc::Receiver<probe_fleet_interface::RobotCounters>> {
            self.counters_rx.lock().unwrap().take()
        }
    }

    /// The counter rows a robot reports reach whoever keeps the fleet's copy, in
    /// the order they came, without a tick (ADR-091).
    #[tokio::test]
    async fn a_robots_counter_rows_reach_the_keeper_without_a_tick() {
        let robot_id = Uuid::new_v4();
        let (counters_tx, counters_rx) = std::sync::mpsc::channel();
        let row = |seq| probe_fleet_interface::RobotCounters {
            robot_id,
            seq,
            kind: probe_fleet_interface::CounterRowKind::Report,
            body: vec![u8::try_from(seq).unwrap()],
            hash: vec![0; 32],
        };
        counters_tx.send(row(1)).unwrap();
        counters_tx.send(row(2)).unwrap();
        let port = CountingPort {
            inner: AnnouncingPort::new(robot_id, Arc::new(Mutex::new(Vec::new()))),
            counters_rx: Mutex::new(Some(counters_rx)),
        };
        let mut runtime = runtime();
        let mut keeper = runtime.take_counters_rx().expect("taken once");
        assert!(runtime.take_counters_rx().is_none(), "taken only once");
        runtime.register_robot(RobotSession::new(Box::new(port)));

        for seq in [1, 2] {
            let got = tokio::time::timeout(Duration::from_secs(5), keeper.recv())
                .await
                .expect("the row comes")
                .expect("the actor holds the channel");
            assert_eq!(got, row(seq));
        }
        runtime.shutdown().await;
    }

    /// The answers a [`ChainPort`] owes: one sender per counters command sent.
    type OwedAnswers = Arc<
        Mutex<
            Vec<
                std::sync::mpsc::Sender<
                    Result<
                        probe_fleet_interface::CountersAnswer,
                        probe_fleet_interface::AdapterError,
                    >,
                >,
            >,
        >,
    >;

    /// An announcing robot that keeps its counters chain and answers a counters
    /// command, or a dispatch, only when the test does.
    struct ChainPort {
        inner: AnnouncingPort,
        owed: OwedAnswers,
        held: HeldDispatches,
    }

    impl FleetInterfacePort for ChainPort {
        inner_port!();
        fn dispatch(
            &mut self,
            task: &TaskSpec,
        ) -> Result<probe_fleet_interface::AdapterAck, probe_fleet_interface::AdapterError>
        {
            self.inner.dispatch(task)
        }
        fn interrupt(
            &mut self,
            interrupt: &Interrupt,
        ) -> Result<probe_fleet_interface::AdapterAck, probe_fleet_interface::AdapterError>
        {
            self.inner.interrupt(interrupt)
        }
        fn subscribe_announce(
            &self,
        ) -> Option<std::sync::mpsc::Receiver<probe_fleet_interface::RobotAnnounce>> {
            self.inner.subscribe_announce()
        }
        fn send_dispatch(&mut self, task: &TaskSpec) -> probe_fleet_interface::DispatchReceipt {
            let (tx, rx) = std::sync::mpsc::channel();
            self.held.lock().unwrap().push((task.task_id, tx));
            probe_fleet_interface::DispatchReceipt::due(rx, Instant::now() + Duration::from_mins(1))
        }
        fn send_counters(
            &mut self,
            _command: &probe_fleet_interface::CountersCommand,
        ) -> probe_fleet_interface::CountersReceipt {
            let (tx, rx) = std::sync::mpsc::channel();
            self.owed.lock().unwrap().push(tx);
            probe_fleet_interface::CountersReceipt::due(
                rx,
                std::time::Instant::now() + Duration::from_secs(5),
            )
        }
    }

    /// A [`ChainPort`] whose state frames name `frame_boot` and whose latest
    /// announcement is `announced_boot` carrying the gap request, each frame
    /// reporting the handover of its boot taken. Returns the runtime holding it,
    /// the answers it owes, the dispatches it holds and the sender of its
    /// frames.
    async fn chain_robot(
        robot: Uuid,
        frame_boot: &str,
        announced_boot: &str,
    ) -> (FleetRuntime, OwedAnswers, ChainFeeds) {
        let inner = AnnouncingPort::new(robot, Arc::new(Mutex::new(Vec::new())));
        let (states, announces) = (inner.senders.0.clone(), inner.senders.2.clone());
        let owed = OwedAnswers::default();
        let held = HeldDispatches::default();
        let port = ChainPort {
            inner,
            owed: Arc::clone(&owed),
            held: Arc::clone(&held),
        };
        let mut runtime = runtime();
        runtime.register_robot(RobotSession::new(Box::new(port)));
        announces
            .send(probe_fleet_interface::RobotAnnounce {
                unsaid: Vec::new(),
                robot_id: robot,
                boot_id: announced_boot.to_owned(),
                software_version: "1.0.0".to_owned(),
                contract_version: probe_fleet_interface::CONTRACT_VERSION,
                model: "m".to_owned(),
                capabilities: vec![capability::NAVIGATION.to_owned()],
                load_types: None,
                announced_at_ms: 0,
                drive: None,
                hardware: None,
                software_features: vec![
                    probe_fleet_interface::handover::features::COUNTERS_CHAIN_AFTER.to_owned(),
                ],
                counters_chain_id: String::new(),
                host_id: String::new(),
                slots: Vec::new(),
            })
            .unwrap();
        for _ in 0..20 {
            let mut state = probe_fleet_interface::RobotStateUpdated::new(
                robot,
                0.0,
                0.0,
                0.0,
                probe_fleet_interface::RobotRunState::Idle,
            );
            state.handover.boot_id = Some(frame_boot.to_owned());
            state.handover.handover_boot_id = Some(frame_boot.to_owned());
            states.send(state).unwrap();
            tokio::time::sleep(Duration::from_millis(DEFAULT_POLL_DT_MS + 10)).await;
            runtime.tick().await;
            let snapshots = runtime.robot_snapshots();
            let settled = snapshots.iter().any(|s| {
                s.robot_id == robot
                    && s.reported
                    && s.handover.report.boot_id.as_deref() == Some(frame_boot)
                    && s.handover
                        .announce
                        .as_ref()
                        .is_some_and(|a| a.boot_id == announced_boot)
            });
            if settled {
                return (runtime, owed, ChainFeeds { held, states });
            }
        }
        panic!("the robot never settled on its frame and announcement");
    }

    /// What a test drives a [`chain_robot`] by besides its counters.
    struct ChainFeeds {
        held: HeldDispatches,
        states: std::sync::mpsc::Sender<probe_fleet_interface::RobotStateUpdated>,
    }

    fn ask_counters(runtime: &FleetRuntime, robot: Uuid) -> oneshot::Receiver<CountersReply> {
        let (reply, answer) = oneshot::channel();
        runtime.counters_command(
            robot,
            probe_fleet_interface::CountersCommand::ChainAfter { seq: 0, limit: 0 },
            reply,
        );
        answer
    }

    /// Until the robot announces the boot its frames name, what it carries is
    /// not known: the fleet neither sends the command nor calls it unsupported,
    /// it answers that the robot cannot be asked yet.
    #[tokio::test]
    async fn a_counters_command_waits_for_the_announcement_of_the_boot_the_robot_is_on() {
        let robot = Uuid::new_v4();
        let (runtime, owed, _) = chain_robot(robot, "boot-2", "boot-1").await;

        let answer = tokio::time::timeout(Duration::from_secs(1), ask_counters(&runtime, robot))
            .await
            .expect("answered at once")
            .expect("an answer");
        assert!(
            matches!(
                answer,
                Err(probe_fleet_interface::AdapterError::NotConnected(_))
            ),
            "{answer:?}"
        );
        assert!(owed.lock().unwrap().is_empty(), "nothing sent to the robot");
        runtime.shutdown().await;
    }

    /// A robot is asked one counters command at a time: one asked while the
    /// last is still unanswered is answered at once as failed, so commands do
    /// not pile up waiting on one robot, and the next after the answer goes out.
    #[tokio::test]
    async fn a_robot_is_asked_one_counters_command_at_a_time() {
        let robot = Uuid::new_v4();
        let (runtime, owed, _) = chain_robot(robot, "boot-1", "boot-1").await;

        let first = ask_counters(&runtime, robot);
        let second = tokio::time::timeout(Duration::from_secs(1), ask_counters(&runtime, robot))
            .await
            .expect("answered at once")
            .expect("an answer");
        assert!(
            matches!(second, Ok(probe_fleet_interface::CountersAnswer::Failed(_))),
            "{second:?}"
        );
        assert_eq!(owed.lock().unwrap().len(), 1, "one command sent");

        owed.lock().unwrap()[0]
            .send(Ok(probe_fleet_interface::CountersAnswer::Done {
                rows: Vec::new(),
                more: false,
            }))
            .unwrap();
        let first = tokio::time::timeout(Duration::from_secs(2), first)
            .await
            .expect("the answer comes")
            .expect("an answer");
        assert!(
            matches!(
                first,
                Ok(probe_fleet_interface::CountersAnswer::Done { .. })
            ),
            "{first:?}"
        );

        let mut sent_next = false;
        for _ in 0..20 {
            drop(ask_counters(&runtime, robot));
            tokio::time::sleep(Duration::from_millis(20)).await;
            if owed.lock().unwrap().len() == 2 {
                sent_next = true;
                break;
            }
        }
        assert!(sent_next, "the next command goes out once answered");
        runtime.shutdown().await;
    }

    /// A counters command taken while the robot was on an announced boot, and
    /// left waiting behind a dispatch while the robot booted again, is not
    /// sent to the new boot before it announces itself: the Actor judges it
    /// again as it sends it.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_counters_command_waiting_while_the_robot_boots_again_is_not_sent() {
        let robot = Uuid::new_v4();
        let (mut runtime, owed, feeds) = chain_robot(robot, "boot-1", "boot-1").await;
        runtime.submit_mission(nav_mission()).unwrap();
        tick_until(
            &mut runtime,
            "the dispatch never reached the port",
            |_, _| !feeds.held.lock().unwrap().is_empty(),
        )
        .await;

        let answer = ask_counters(&runtime, robot);
        let mut state = probe_fleet_interface::RobotStateUpdated::new(
            robot,
            0.0,
            0.0,
            0.0,
            probe_fleet_interface::RobotRunState::Idle,
        );
        state.handover.boot_id = Some("boot-2".to_owned());
        feeds.states.send(state).unwrap();
        tick_until(
            &mut runtime,
            "the new boot never reached the fleet",
            |rt, _| {
                rt.robot_snapshots().iter().any(|s| {
                    s.robot_id == robot && s.handover.report.boot_id.as_deref() == Some("boot-2")
                })
            },
        )
        .await;

        let (_, accepted) = feeds.held.lock().unwrap().remove(0);
        accepted
            .send(Ok(probe_fleet_interface::AdapterAck::Accepted))
            .unwrap();
        let answer = tokio::time::timeout(Duration::from_secs(2), answer)
            .await
            .expect("answered once the dispatch is")
            .expect("an answer");
        assert!(
            matches!(
                answer,
                Err(probe_fleet_interface::AdapterError::NotConnected(_))
            ),
            "{answer:?}"
        );
        assert!(owed.lock().unwrap().is_empty(), "nothing sent to the robot");
        runtime.shutdown().await;
    }

    /// The clock thresholds an administrator sets are the ones the next tick
    /// judges by.
    #[tokio::test]
    async fn the_clock_tolerance_set_while_running_is_what_the_tick_judges_by() {
        use crate::readiness::ClockLevel;

        let robot = Uuid::new_v4();
        let port = AnnouncingPort::new(robot, Arc::new(Mutex::new(Vec::new())));
        let states = port.senders.0.clone();
        let mut runtime = runtime();
        let tolerance = runtime.clock_tolerance_config();
        runtime.register_robot(RobotSession::new(Box::new(port)));

        for (warn_ms, error_ms, level) in [
            (10_000, 20_000, ClockLevel::Ok),
            (500, 2_000, ClockLevel::Error),
        ] {
            tolerance.apply(warn_ms, error_ms).unwrap();
            let mut judged = None;
            for _ in 0..10 {
                let mut state = probe_fleet_interface::RobotStateUpdated::new(
                    robot,
                    0.0,
                    0.0,
                    0.0,
                    probe_fleet_interface::RobotRunState::Idle,
                );
                let now = std::time::SystemTime::UNIX_EPOCH.elapsed().unwrap();
                state.handover.wall_clock_ms =
                    Some(i64::try_from(now.as_millis()).unwrap() + 3_000);
                states.send(state).unwrap();
                tokio::time::sleep(Duration::from_millis(DEFAULT_POLL_DT_MS + 10)).await;
                runtime.tick().await;
                judged = runtime
                    .readiness_of(robot)
                    .and_then(|r| r.clock)
                    .map(|c| c.level);
                if judged == Some(level) {
                    break;
                }
            }
            assert_eq!(
                judged,
                Some(level),
                "a clock 3 s ahead under {warn_ms} / {error_ms} ms"
            );
        }
        runtime.shutdown().await;
    }

    /// The fleet's findings on a robot reach its row of the console frame.
    #[cfg(feature = "serve")]
    #[tokio::test]
    async fn the_fleets_findings_on_a_robot_reach_the_console_frame() {
        let mut runtime = runtime();
        runtime.register_robot(RobotSession::new(Box::new(AnnouncingPort::new(
            Uuid::new_v4(),
            Arc::new(Mutex::new(Vec::new())),
        ))));

        let mut intake = None;
        for _ in 0..10 {
            tokio::time::sleep(Duration::from_millis(DEFAULT_POLL_DT_MS + 10)).await;
            runtime.tick().await;
            let frame = crate::serve::build_update(&runtime, 0, Vec::new());
            intake = frame.robots[0].intake.clone();
            if intake
                .as_ref()
                .is_some_and(|i| i.contract_version.is_some())
            {
                break;
            }
        }
        let intake = intake.expect("a live frame");
        assert!(
            intake
                .refused
                .iter()
                .any(|r| r == crate::readiness::CONTRACT_UNSUPPORTED),
            "the announced contract is one the fleet gives no work: {intake:?}"
        );
        // It reports no layout, no clock and no load sensor, and the fleet holds
        // no layout: nothing is held against it on those.
        assert_eq!(intake.not_judged, ["layout", "clock", "payload"]);
        runtime.shutdown().await;
    }

    /// A handover names the layout of the world the fleet runs on, the bytes
    /// the bundle listener serves for it, and where to fetch them.
    #[tokio::test]
    async fn a_handover_names_the_layout_and_where_to_fetch_it() {
        let inits = Arc::new(Mutex::new(Vec::new()));
        let mut runtime = runtime();
        assert_eq!(
            runtime.install_world(demo_world("w1")),
            WorldOutcome::Installed
        );
        let layout = runtime.layout().cloned().expect("a world on a map");
        let shelf = runtime.bundle_shelf();
        shelf.set_base_url("https://fleet-a:8443");
        runtime.register_robot(RobotSession::new(Box::new(AnnouncingPort::new(
            Uuid::new_v4(),
            Arc::clone(&inits),
        ))));

        for _ in 0..10 {
            tokio::time::sleep(Duration::from_millis(DEFAULT_POLL_DT_MS + 10)).await;
            runtime.tick().await;
            if !inits.lock().unwrap().is_empty() {
                break;
            }
        }
        let init = inits.lock().unwrap().first().cloned().expect("handed over");
        let current = init.layout_current.expect("the current layout");
        assert_eq!(
            (
                current.kind.as_str(),
                current.map.as_str(),
                current.hash.as_str()
            ),
            (
                layout.kind.as_str(),
                layout.map.as_str(),
                layout.hash.as_str()
            )
        );
        assert_eq!(
            current.url,
            format!("https://fleet-a:8443/files/v1/layout/{}", layout.hash)
        );
        let served = shelf.get(&layout.kind, &layout.hash).expect("served");
        assert_eq!(
            served.as_ref(),
            runtime.layout_bundle(&layout.hash).unwrap().to_bytes()
        );
        assert_eq!(current.size, served.len() as u64);
        assert_eq!(init.layout_next, None, "nothing reserved");

        runtime.shutdown().await;
    }

    /// A robot that announces one boot, records the handovers and updates it is
    /// sent, and reports what the test sends through `state`.
    struct SettingsPort {
        inner: AnnouncingPort,
        syncs: Arc<Mutex<Vec<probe_fleet_interface::SyncRobot>>>,
    }

    impl FleetInterfacePort for SettingsPort {
        inner_port!();
        fn dispatch(
            &mut self,
            task: &TaskSpec,
        ) -> Result<probe_fleet_interface::AdapterAck, probe_fleet_interface::AdapterError>
        {
            self.inner.dispatch(task)
        }
        fn interrupt(
            &mut self,
            interrupt: &Interrupt,
        ) -> Result<probe_fleet_interface::AdapterAck, probe_fleet_interface::AdapterError>
        {
            self.inner.interrupt(interrupt)
        }
        fn subscribe_announce(
            &self,
        ) -> Option<std::sync::mpsc::Receiver<probe_fleet_interface::RobotAnnounce>> {
            self.inner.subscribe_announce()
        }
        fn init(
            &mut self,
            init: &InitRobot,
        ) -> Result<probe_fleet_interface::AdapterAck, probe_fleet_interface::AdapterError>
        {
            self.inner.init(init)
        }
        fn sync(
            &mut self,
            sync: &probe_fleet_interface::SyncRobot,
        ) -> Result<probe_fleet_interface::AdapterAck, probe_fleet_interface::AdapterError>
        {
            self.syncs.lock().unwrap().push(sync.clone());
            Ok(probe_fleet_interface::AdapterAck::Accepted)
        }
    }

    /// A [`SettingsPort`] that also reports on the settings it was handed.
    struct ReportingPort {
        inner: SettingsPort,
        settings_rx:
            Mutex<Option<std::sync::mpsc::Receiver<probe_fleet_interface::RobotSettingsReport>>>,
    }

    impl FleetInterfacePort for ReportingPort {
        inner_port!();
        fn dispatch(
            &mut self,
            task: &TaskSpec,
        ) -> Result<probe_fleet_interface::AdapterAck, probe_fleet_interface::AdapterError>
        {
            self.inner.dispatch(task)
        }
        fn interrupt(
            &mut self,
            interrupt: &Interrupt,
        ) -> Result<probe_fleet_interface::AdapterAck, probe_fleet_interface::AdapterError>
        {
            self.inner.interrupt(interrupt)
        }
        fn subscribe_announce(
            &self,
        ) -> Option<std::sync::mpsc::Receiver<probe_fleet_interface::RobotAnnounce>> {
            self.inner.subscribe_announce()
        }
        fn subscribe_settings(
            &self,
        ) -> Option<std::sync::mpsc::Receiver<probe_fleet_interface::RobotSettingsReport>> {
            self.settings_rx.lock().unwrap().take()
        }
        fn init(
            &mut self,
            init: &InitRobot,
        ) -> Result<probe_fleet_interface::AdapterAck, probe_fleet_interface::AdapterError>
        {
            self.inner.init(init)
        }
        fn sync(
            &mut self,
            sync: &probe_fleet_interface::SyncRobot,
        ) -> Result<probe_fleet_interface::AdapterAck, probe_fleet_interface::AdapterError>
        {
            self.inner.sync(sync)
        }
    }

    /// A few ticks, each after the robot actors had time to poll.
    async fn ticks(runtime: &mut FleetRuntime) {
        for _ in 0..4 {
            tokio::time::sleep(Duration::from_millis(DEFAULT_POLL_DT_MS + 10)).await;
            runtime.tick().await;
        }
    }

    /// The demo site with its first route node moved: another layout.
    fn moved_demo_world(hash: &str) -> WorldInstall {
        let mut model = probe_world::WorldModel::from_json(include_str!(
            "../../../deploy/examples/demo-world.ir.json"
        ))
        .expect("demo world");
        model.navigation.route_nodes[0].position.y += 0.5;
        model.build_route_graph();
        crate::world_install::world_install(&model, Some(hash.to_owned()), "m1")
    }

    /// A reserved world with another layout waits for the connected robot to
    /// hold it: the robot is told to fetch it, the swap comes once it reports
    /// it ready, and it is then told the new layout as the one to switch on.
    /// See ADR-087 D4.
    #[tokio::test]
    async fn a_reserved_layout_is_fetched_before_the_swap_and_switched_on_at_it() {
        use probe_fleet_interface::{HandoverReport, LayoutRef, LayoutSlot, SyncScope};
        use probe_world::BundleRef;

        let inits = Arc::new(Mutex::new(Vec::new()));
        let syncs = Arc::new(Mutex::new(Vec::new()));
        let robot = Uuid::new_v4();
        let mut runtime = runtime();
        runtime.install_world(demo_world("h1"));
        let old = runtime.layout().cloned().expect("a layout");
        let inner = AnnouncingPort::new(robot, Arc::clone(&inits));
        let state = inner.senders.0.clone();
        runtime.register_robot(RobotSession::new(Box::new(SettingsPort {
            inner,
            syncs: Arc::clone(&syncs),
        })));
        let slot = |layout: Option<&BundleRef>| {
            Some(LayoutSlot {
                layout: layout.map(|l| LayoutRef {
                    map: l.map.clone(),
                    hash: l.hash.clone(),
                }),
            })
        };
        let report = |active: &BundleRef, ready: Option<&BundleRef>| {
            let mut frame = probe_fleet_interface::RobotStateUpdated::new(
                robot,
                0.0,
                0.0,
                0.0,
                probe_fleet_interface::RobotRunState::Idle,
            );
            frame.handover = HandoverReport {
                boot_id: Some("boot-1".to_owned()),
                handover_boot_id: Some("boot-1".to_owned()),
                layout_active: slot(Some(active)),
                layout_ready: slot(ready),
                ..HandoverReport::default()
            };
            state.send(frame).unwrap();
        };
        let last_told = || {
            let sync = syncs.lock().unwrap().last().cloned().expect("told");
            let SyncScope::Layout { current, next } = sync.scope else {
                panic!("a layout sync: {sync:?}");
            };
            (
                current.map(|n| n.hash),
                next.map(|n| n.hash),
                sync.generation,
            )
        };

        ticks(&mut runtime).await;
        report(&old, None);
        ticks(&mut runtime).await;
        assert!(syncs.lock().unwrap().is_empty(), "it holds the current one");

        let outcome = runtime.install_world(moved_demo_world("h2"));
        assert!(
            matches!(outcome, WorldOutcome::Reserved { .. }),
            "waits for the robot: {outcome:?}"
        );
        let new = runtime.reserved_layout().cloned().expect("reserved");
        assert_ne!(new.hash, old.hash);
        ticks(&mut runtime).await;
        let (current, next, fetch) = last_told();
        assert_eq!(current, Some(old.hash.clone()));
        assert_eq!(next, Some(new.hash.clone()), "told to fetch it");
        assert_eq!(runtime.layout(), Some(&old), "not swapped yet");

        report(&old, Some(&new));
        ticks(&mut runtime).await;
        assert_eq!(runtime.layout(), Some(&new), "swapped once it holds it");
        let (current, next, switch) = last_told();
        assert_eq!(current, Some(new.hash.clone()), "told to switch it on");
        assert_eq!(next, None);
        assert!(switch > fetch, "a later generation");

        runtime.shutdown().await;
    }

    /// A reserved world of another map goes in at a later tick. The robots' sessions judge the
    /// places they hear by that map from then on, and the place a robot said on the map before
    /// goes to the next run as no place on this one.
    #[tokio::test(start_paused = true)]
    async fn the_robots_hear_of_the_map_of_a_world_that_goes_in_later() {
        let robot = Uuid::new_v4();
        let mut runtime = runtime();
        runtime.install_world(demo_world("h1"));
        let on = |runtime: &FleetRuntime| runtime.layout().expect("a layout").map.clone();
        let before = on(&runtime);
        let port = AnnouncingPort::new(robot, Arc::default());
        let state = port.senders.0.clone();
        runtime.register_robot(RobotSession::new(Box::new(port)));
        let says = |map: &str| {
            let idle = probe_fleet_interface::RobotRunState::Idle;
            let mut frame =
                probe_fleet_interface::RobotStateUpdated::new(robot, 1.0, 0.0, 0.0, idle);
            frame.map_id = Some(map.to_owned());
            state.send(frame).unwrap();
        };
        let believed = |runtime: &FleetRuntime| runtime.robot_snapshots()[0].localized;
        let row = |runtime: &FleetRuntime| {
            let mut rows = runtime.core.fleet_state_rows().into_iter();
            rows.find(|row| row.kind == "last_place")
                .map(|row| row.body)
        };
        says(&before);
        ticks(&mut runtime).await;
        assert!(believed(&runtime));
        assert!(row(&runtime).expect("a place")["unsure"].is_null());

        let mut model = probe_world::WorldModel::from_json(include_str!(
            "../../../deploy/examples/demo-world.ir.json"
        ))
        .expect("demo world");
        model.build_route_graph();
        runtime
            .core
            .reserve_world(crate::world_install::world_install(&model, None, "another").parts);
        runtime.reserved_hash = Some("h2".to_owned());
        ticks(&mut runtime).await;
        assert_eq!(on(&runtime), "another", "it is in");
        ticks(&mut runtime).await;
        assert!(!believed(&runtime), "it is on the map before");
        assert_eq!(row(&runtime).expect("a place")["unsure"], true);
        for _ in 0..5 {
            says("another");
            tokio::time::sleep(Duration::from_secs(1)).await;
            ticks(&mut runtime).await;
        }
        assert!(believed(&runtime), "it is on the map in force");
        assert!(row(&runtime).expect("a place")["unsure"].is_null());
        runtime.shutdown().await;
    }

    /// The model's deviation limits reach the robot: the handover carries them,
    /// a roster that changes them raises the scope's generation and sends them,
    /// and a robot that reports holding them is sent nothing.
    #[tokio::test]
    async fn a_robot_is_handed_its_models_deviation_limits_and_their_changes() {
        use probe_fleet_interface::{DeviationLimits, HandoverReport, RobotSettings, SyncScope};

        let limits = |path_mm, heading_mrad| RobotSettings {
            deviation: Some(DeviationLimits {
                path_mm,
                heading_mrad,
            }),
            ..RobotSettings::default()
        };
        let robot = Uuid::new_v4();
        let declare = |settings: &RobotSettings| {
            vec![RobotDeclaration {
                serial_number: "SIM-07".to_owned(),
                robot_id: robot,
                capabilities: nav_caps(),
                longer_side_m: None,
                deviation: settings.deviation,
                drive: crate::drive_settings::ModelDrive::default(),
                settings: crate::robot_settings::DeclaredSettings::default(),
                slots: Vec::new(),
                model_id: None,
                footprint: None,
            }]
        };
        let inits = Arc::new(Mutex::new(Vec::new()));
        let syncs = Arc::new(Mutex::new(Vec::new()));
        let mut runtime = runtime();
        runtime.apply_robot_roster("sol-1", declare(&limits(500, 785)), None);
        let inner = AnnouncingPort::new(robot, Arc::clone(&inits));
        let state = inner.senders.0.clone();
        runtime.register_robot(
            RobotSession::new(Box::new(SettingsPort {
                inner,
                syncs: Arc::clone(&syncs),
            }))
            .with_serial_number("SIM-07"),
        );
        let report = |held: &RobotSettings| {
            let mut frame = probe_fleet_interface::RobotStateUpdated::new(
                robot,
                0.0,
                0.0,
                0.0,
                probe_fleet_interface::RobotRunState::Idle,
            );
            frame.handover = HandoverReport {
                boot_id: Some("boot-1".to_owned()),
                handover_boot_id: Some("boot-1".to_owned()),
                robot_settings_hash: Some(held.hash()),
                ..HandoverReport::default()
            };
            state.send(frame).unwrap();
        };

        ticks(&mut runtime).await;
        let init = inits.lock().unwrap().first().cloned().expect("handed over");
        assert_eq!(init.robot_settings, Some(limits(500, 785)));
        let first = init.robot_settings_generation;
        assert!(first > 0, "a roster with settings raises the generation");

        report(&limits(500, 785));
        ticks(&mut runtime).await;
        assert!(syncs.lock().unwrap().is_empty(), "the robot holds them");

        runtime.apply_robot_roster("sol-1", declare(&limits(300, 349)), None);
        ticks(&mut runtime).await;
        let sent = syncs.lock().unwrap().clone();
        assert_eq!(sent.len(), 1, "once, then not again before the resend pace");
        assert_eq!(
            sent[0].scope,
            SyncScope::RobotSettings {
                settings: limits(300, 349)
            }
        );
        assert_eq!(sent[0].hash, limits(300, 349).hash());
        assert!(sent[0].generation > first);

        report(&limits(300, 349));
        runtime.apply_robot_roster("sol-1", declare(&limits(300, 349)), None);
        ticks(&mut runtime).await;
        assert_eq!(
            syncs.lock().unwrap().len(),
            1,
            "the same roster changes nothing"
        );

        runtime.shutdown().await;
    }

    /// The core judges a transport's robots by what the rosters and the
    /// declarations say: each robot's slots and rated payload, each declared
    /// type's weight. Before any declaration nothing is judged.
    #[tokio::test]
    async fn the_core_judges_payloads_by_the_rosters_and_declarations() {
        use crate::drive_settings::{CatalogPayload, ModelDrive};
        let id = Uuid::new_v4();
        let mut runtime = runtime();
        runtime.apply_robot_roster(
            "sol-1",
            vec![RobotDeclaration {
                serial_number: "SIM-08".to_owned(),
                robot_id: id,
                capabilities: nav_caps(),
                longer_side_m: None,
                deviation: None,
                drive: ModelDrive {
                    max_payload_kg: Some(300.0),
                    accepts: Some(std::collections::BTreeSet::from(["tote".to_owned()])),
                    ..ModelDrive::default()
                },
                settings: crate::robot_settings::DeclaredSettings::default(),
                slots: Vec::new(),
                model_id: None,
                footprint: None,
            }],
            None,
        );
        assert!(runtime.core.payload_facts().declared.is_none());
        assert!(runtime.core.payload_facts().carries(id, "drum"));
        runtime.set_payload_catalog(
            "sol-1",
            crate::drive_settings::Catalog::from([(
                "tote".to_owned(),
                CatalogPayload {
                    weight_kg: Some(20.0),
                    ..CatalogPayload::default()
                },
            )]),
        );
        let facts = runtime.core.payload_facts();
        assert!(facts.carries(id, "tote"));
        assert!(facts.unknown("drum"));
    }

    /// A robot is handed the payloads its owner declares, with its model's
    /// drive facts; a catalog change reaches it as one settings update, an
    /// unchanged catalog as none, and another owner's catalog not at all.
    #[tokio::test]
    #[allow(clippy::too_many_lines)]
    async fn a_robot_is_handed_the_payloads_its_owner_declares_and_their_changes() {
        use crate::drive_settings::{Catalog, CatalogPayload, ModelDrive};
        use probe_fleet_interface::{HandoverReport, RobotSettings, SyncScope};
        use probe_motion::drive_limits::{Axes, Declared};

        let speed = |mps| Declared {
            limits: Axes {
                speed_mps: Some(mps),
                ..Axes::default()
            },
            bands: Vec::new(),
        };
        let catalog = |mps| {
            Catalog::from([(
                "tote".to_owned(),
                CatalogPayload {
                    weight_kg: Some(20.0),
                    pinned: speed(mps),
                    ..CatalogPayload::default()
                },
            )])
        };
        let model = ModelDrive {
            tuned: Axes {
                speed_mps: Some(1.4),
                ..Axes::default()
            },
            body_mass_kg: Some(150.0),
            ..ModelDrive::default()
        };
        let expected = |mps| RobotSettings {
            drive: crate::drive_settings::settings_for(&model, Some(&catalog(mps))).map(Box::new),
            ..RobotSettings::default()
        };
        let inits = Arc::new(Mutex::new(Vec::new()));
        let syncs = Arc::new(Mutex::new(Vec::new()));
        let robot = Uuid::new_v4();
        let mut runtime = runtime();
        runtime.apply_robot_roster(
            "sol-1",
            vec![RobotDeclaration {
                serial_number: "SIM-08".to_owned(),
                robot_id: robot,
                capabilities: nav_caps(),
                longer_side_m: None,
                deviation: None,
                drive: model.clone(),
                settings: crate::robot_settings::DeclaredSettings::default(),
                slots: Vec::new(),
                model_id: None,
                footprint: None,
            }],
            None,
        );
        assert!(runtime.set_payload_catalog("sol-1", catalog(1.0)));
        let inner = AnnouncingPort::new(robot, Arc::clone(&inits));
        let state = inner.senders.0.clone();
        runtime.register_robot(
            RobotSession::new(Box::new(SettingsPort {
                inner,
                syncs: Arc::clone(&syncs),
            }))
            .with_serial_number("SIM-08"),
        );
        let report = |held: &RobotSettings| {
            let mut frame = probe_fleet_interface::RobotStateUpdated::new(
                robot,
                0.0,
                0.0,
                0.0,
                probe_fleet_interface::RobotRunState::Idle,
            );
            frame.handover = HandoverReport {
                boot_id: Some("boot-1".to_owned()),
                handover_boot_id: Some("boot-1".to_owned()),
                robot_settings_hash: Some(held.hash()),
                ..HandoverReport::default()
            };
            state.send(frame).unwrap();
        };

        ticks(&mut runtime).await;
        let init = inits.lock().unwrap().first().cloned().expect("handed over");
        let held = init.robot_settings.expect("settings");
        assert_eq!(held, expected(1.0));
        let loads = &held.drive.as_ref().expect("drive settings").loads;
        assert_eq!(loads.len(), 1);
        assert_eq!(loads[0].payload, "tote");
        let first = init.robot_settings_generation;

        report(&expected(1.0));
        ticks(&mut runtime).await;
        assert!(syncs.lock().unwrap().is_empty(), "the robot holds them");

        assert!(
            runtime.set_payload_catalog("sol-2", catalog(0.5)),
            "another owner's catalog is its own"
        );
        ticks(&mut runtime).await;
        assert!(
            syncs.lock().unwrap().is_empty(),
            "another owner's catalog does not reach this robot"
        );

        assert!(runtime.set_payload_catalog("sol-1", catalog(0.8)));
        ticks(&mut runtime).await;
        let sent = syncs.lock().unwrap().clone();
        assert_eq!(sent.len(), 1);
        assert_eq!(
            sent[0].scope,
            SyncScope::RobotSettings {
                settings: expected(0.8)
            }
        );
        assert!(sent[0].generation > first);

        report(&expected(0.8));
        assert!(
            !runtime.set_payload_catalog("sol-1", catalog(0.8)),
            "the same catalog changes nothing"
        );
        ticks(&mut runtime).await;
        assert_eq!(syncs.lock().unwrap().len(), 1);

        runtime.shutdown().await;
    }

    /// A restarted fleet has no roster until the solution hands over. A robot
    /// that holds its settings keeps them meanwhile.
    #[tokio::test]
    async fn a_robot_keeps_its_settings_while_the_fleet_waits_for_the_handover() {
        use probe_fleet_interface::{DeviationLimits, HandoverReport, RobotSettings};

        let held = RobotSettings {
            deviation: Some(DeviationLimits {
                path_mm: 500,
                heading_mrad: 785,
            }),
            ..RobotSettings::default()
        };
        let robot = Uuid::new_v4();
        let syncs = Arc::new(Mutex::new(Vec::new()));
        let mut runtime = runtime();
        runtime.await_handover(Duration::from_secs(30), None);
        let inner = AnnouncingPort::new(robot, Arc::new(Mutex::new(Vec::new())));
        let state = inner.senders.0.clone();
        runtime.register_robot(RobotSession::new(Box::new(SettingsPort {
            inner,
            syncs: Arc::clone(&syncs),
        })));
        let mut frame = probe_fleet_interface::RobotStateUpdated::new(
            robot,
            0.0,
            0.0,
            0.0,
            probe_fleet_interface::RobotRunState::Idle,
        );
        frame.handover = HandoverReport {
            boot_id: Some("boot-1".to_owned()),
            handover_boot_id: Some("boot-1".to_owned()),
            robot_settings_hash: Some(held.hash()),
            ..HandoverReport::default()
        };
        state.send(frame).unwrap();

        ticks(&mut runtime).await;
        assert!(
            syncs.lock().unwrap().is_empty(),
            "{:?}",
            syncs.lock().unwrap()
        );

        runtime.apply_robot_roster(
            "sol-1",
            vec![RobotDeclaration {
                serial_number: "SIM-07".to_owned(),
                robot_id: robot,
                capabilities: nav_caps(),
                longer_side_m: None,
                deviation: held.deviation,
                drive: crate::drive_settings::ModelDrive::default(),
                settings: crate::robot_settings::DeclaredSettings::default(),
                slots: Vec::new(),
                model_id: None,
                footprint: None,
            }],
            None,
        );
        runtime.begin_service("sol-1").expect("sol-1 starts");
        ticks(&mut runtime).await;
        assert!(
            syncs.lock().unwrap().is_empty(),
            "the robot holds what the roster declares"
        );

        runtime.shutdown().await;
    }

    /// A robot that announces itself before the solution's handover is handed
    /// over with its settings left open, not set to nothing; one no roster
    /// declares is told so once the handover is in.
    #[tokio::test]
    async fn a_handover_before_the_solutions_says_nothing_of_the_settings() {
        use probe_fleet_interface::{HandoverReport, RobotSettings, SyncScope};

        let robot = Uuid::new_v4();
        let inits = Arc::new(Mutex::new(Vec::new()));
        let syncs = Arc::new(Mutex::new(Vec::new()));
        let mut runtime = runtime();
        runtime.await_handover(Duration::from_secs(30), None);
        let inner = AnnouncingPort::new(robot, Arc::clone(&inits));
        let state = inner.senders.0.clone();
        runtime.register_robot(RobotSession::new(Box::new(SettingsPort {
            inner,
            syncs: Arc::clone(&syncs),
        })));

        ticks(&mut runtime).await;
        let init = inits.lock().unwrap().first().cloned().expect("handed over");
        assert_eq!(init.robot_settings, None);

        let mut frame = probe_fleet_interface::RobotStateUpdated::new(
            robot,
            0.0,
            0.0,
            0.0,
            probe_fleet_interface::RobotRunState::Idle,
        );
        frame.handover = HandoverReport {
            boot_id: Some("boot-1".to_owned()),
            handover_boot_id: Some("boot-1".to_owned()),
            robot_settings_hash: Some("held".to_owned()),
            ..HandoverReport::default()
        };
        state.send(frame).unwrap();
        runtime.apply_robot_roster("sol-1", Vec::new(), None);
        runtime.begin_service("sol-1").expect("sol-1 starts");
        ticks(&mut runtime).await;

        let sent = syncs.lock().unwrap().clone();
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!(
            sent[0].scope,
            SyncScope::RobotSettings {
                settings: RobotSettings::default()
            }
        );
        assert!(
            sent[0].generation > init.robot_settings_generation,
            "or the robot would leave it as an old one"
        );

        let later = Uuid::new_v4();
        let inits = Arc::new(Mutex::new(Vec::new()));
        runtime.register_robot(RobotSession::new(Box::new(AnnouncingPort::new(
            later,
            Arc::clone(&inits),
        ))));
        ticks(&mut runtime).await;
        let init = inits.lock().unwrap().first().cloned().expect("handed over");
        assert_eq!(init.robot_settings, Some(RobotSettings::default()));
        runtime.shutdown().await;
    }

    /// A fleet that goes on with its boot world has heard no roster, whether the
    /// handover did not come or no solution runs: a robot that holds its
    /// settings keeps them until a roster is in.
    #[tokio::test]
    async fn a_fleet_on_its_boot_world_says_nothing_of_the_settings() {
        use probe_fleet_interface::{HandoverReport, RobotSettings, SyncScope};

        for overdue in [true, false] {
            let robot = Uuid::new_v4();
            let inits = Arc::new(Mutex::new(Vec::new()));
            let syncs = Arc::new(Mutex::new(Vec::new()));
            let mut runtime = runtime();
            if overdue {
                runtime.await_handover(Duration::ZERO, Some(demo_world("boot")));
                runtime.tick().await;
            } else {
                runtime.await_handover(Duration::from_secs(30), Some(demo_world("boot")));
                runtime.no_handover();
            }
            assert_eq!(runtime.world_hash(), Some("boot"));
            let inner = AnnouncingPort::new(robot, Arc::clone(&inits));
            let state = inner.senders.0.clone();
            runtime.register_robot(RobotSession::new(Box::new(SettingsPort {
                inner,
                syncs: Arc::clone(&syncs),
            })));

            ticks(&mut runtime).await;
            let init = inits.lock().unwrap().first().cloned().expect("handed over");
            assert_eq!(init.robot_settings, None, "overdue = {overdue}");

            let mut frame = probe_fleet_interface::RobotStateUpdated::new(
                robot,
                0.0,
                0.0,
                0.0,
                probe_fleet_interface::RobotRunState::Idle,
            );
            frame.handover = HandoverReport {
                boot_id: Some("boot-1".to_owned()),
                handover_boot_id: Some("boot-1".to_owned()),
                robot_settings_hash: Some("held".to_owned()),
                ..HandoverReport::default()
            };
            state.send(frame).unwrap();
            ticks(&mut runtime).await;
            assert!(
                syncs.lock().unwrap().is_empty(),
                "overdue = {overdue}: {:?}",
                syncs.lock().unwrap()
            );

            runtime.apply_robot_roster("sol-1", Vec::new(), None);
            runtime.begin_service("sol-1").expect("sol-1 starts");
            ticks(&mut runtime).await;
            let sent = syncs.lock().unwrap().clone();
            assert_eq!(
                sent.first().map(|s| s.scope.clone()),
                Some(SyncScope::RobotSettings {
                    settings: RobotSettings::default()
                }),
                "overdue = {overdue}"
            );
            assert!(sent[0].generation > init.robot_settings_generation);
            runtime.shutdown().await;
        }
    }

    /// Settings the robot does not report taking are sent again and stand an
    /// alarm until it does; a robot its roster drops is sent settings that set
    /// nothing, and once it reports holding those it is left like a robot never
    /// declared.
    #[tokio::test]
    async fn settings_not_taken_are_shown_and_a_dropped_robot_is_told_they_are_gone() {
        use probe_fleet_interface::{DeviationLimits, HandoverReport, RobotSettings, SyncScope};

        let limits = |path_mm, heading_mrad| RobotSettings {
            deviation: Some(DeviationLimits {
                path_mm,
                heading_mrad,
            }),
            ..RobotSettings::default()
        };
        let robot = Uuid::new_v4();
        let declare = |settings: &RobotSettings| {
            vec![RobotDeclaration {
                serial_number: "SIM-07".to_owned(),
                robot_id: robot,
                capabilities: nav_caps(),
                longer_side_m: None,
                deviation: settings.deviation,
                drive: crate::drive_settings::ModelDrive::default(),
                settings: crate::robot_settings::DeclaredSettings::default(),
                slots: Vec::new(),
                model_id: None,
                footprint: None,
            }]
        };
        let inits = Arc::new(Mutex::new(Vec::new()));
        let syncs = Arc::new(Mutex::new(Vec::new()));
        let mut runtime = runtime();
        runtime.settings_syncs =
            SettingsTracker::with_pace(Duration::from_millis(20), Duration::from_millis(100));
        runtime.apply_robot_roster("sol-1", declare(&limits(500, 785)), None);
        let inner = AnnouncingPort::new(robot, Arc::clone(&inits));
        let state = inner.senders.0.clone();
        runtime.register_robot(
            RobotSession::new(Box::new(SettingsPort {
                inner,
                syncs: Arc::clone(&syncs),
            }))
            .with_serial_number("SIM-07"),
        );
        let report = |held: &RobotSettings| {
            let mut frame = probe_fleet_interface::RobotStateUpdated::new(
                robot,
                0.0,
                0.0,
                0.0,
                probe_fleet_interface::RobotRunState::Idle,
            );
            frame.handover = HandoverReport {
                boot_id: Some("boot-1".to_owned()),
                handover_boot_id: Some("boot-1".to_owned()),
                robot_settings_hash: Some(held.hash()),
                ..HandoverReport::default()
            };
            state.send(frame).unwrap();
        };
        let undelivered = |runtime: &FleetRuntime| {
            runtime.core.active_alarms().any(|a| {
                a.code.as_str() == SETTINGS_UNDELIVERED_CODE && a.source == robot.to_string()
            })
        };

        ticks(&mut runtime).await;
        report(&limits(500, 785));
        ticks(&mut runtime).await;
        assert!(syncs.lock().unwrap().is_empty(), "the robot holds them");
        assert!(!undelivered(&runtime));

        runtime.apply_robot_roster("sol-1", declare(&limits(300, 349)), None);
        ticks(&mut runtime).await;
        ticks(&mut runtime).await;
        assert!(
            syncs.lock().unwrap().len() >= 2,
            "sent again while not taken"
        );
        assert!(undelivered(&runtime), "not taken past the limit");

        report(&limits(300, 349));
        ticks(&mut runtime).await;
        assert!(
            !undelivered(&runtime),
            "cleared once the robot reports them"
        );

        runtime.apply_robot_roster("sol-1", Vec::new(), None);
        ticks(&mut runtime).await;
        let last = syncs.lock().unwrap().last().cloned().expect("sent");
        assert_eq!(
            last.scope,
            SyncScope::RobotSettings {
                settings: RobotSettings::default()
            }
        );
        assert_eq!(last.hash, "", "settings that set nothing hash empty");

        report(&RobotSettings::default());
        ticks(&mut runtime).await;
        let count = syncs.lock().unwrap().len();
        ticks(&mut runtime).await;
        assert_eq!(syncs.lock().unwrap().len(), count, "nothing more to send");
        assert!(!undelivered(&runtime));

        runtime.shutdown().await;
    }

    /// A robot whose forward fields reach past the front margin the table reads
    /// it by stands an alarm naming both, which falls once they do not; a reach
    /// equal to the margin, or none reported, stands nothing.
    #[tokio::test]
    async fn fields_reaching_past_the_front_margin_are_shown() {
        let robot = Uuid::new_v4();
        let mut runtime = runtime();
        runtime.apply_robot_roster(
            "sol-1",
            vec![RobotDeclaration {
                serial_number: "SIM-07".to_owned(),
                robot_id: robot,
                capabilities: nav_caps(),
                longer_side_m: None,
                deviation: None,
                drive: crate::drive_settings::ModelDrive::default(),
                settings: crate::robot_settings::DeclaredSettings::default(),
                slots: Vec::new(),
                model_id: None,
                footprint: Some(crate::node_pairs::Footprint {
                    length_m: 1.0,
                    width_m: 0.8,
                    field_side_margin_m: 0.3,
                    field_front_margin_m: 0.81,
                }),
            }],
            None,
        );
        let inner = AnnouncingPort::new(robot, Arc::new(Mutex::new(Vec::new())));
        let state = inner.senders.0.clone();
        runtime.register_robot(RobotSession::new(Box::new(inner)).with_serial_number("SIM-07"));
        let held = runtime
            .declared_settings
            .get(&robot)
            .cloned()
            .unwrap_or_default()
            .hash();
        // A robot that took its handover, reporting the settings it holds.
        let frame_holding = |reach: Option<f64>, settings: &str| {
            let mut frame = probe_fleet_interface::RobotStateUpdated::new(
                robot,
                0.0,
                0.0,
                0.0,
                probe_fleet_interface::RobotRunState::Idle,
            );
            frame.field_stand_reach_m = reach;
            frame.handover = probe_fleet_interface::HandoverReport {
                boot_id: Some("boot-1".to_owned()),
                handover_boot_id: Some("boot-1".to_owned()),
                robot_settings_hash: Some(settings.to_owned()),
                ..probe_fleet_interface::HandoverReport::default()
            };
            state.send(frame).unwrap();
        };
        let report = |reach: Option<f64>| frame_holding(reach, &held);
        let standing = |runtime: &FleetRuntime| {
            runtime
                .core
                .active_alarms()
                .find(|a| {
                    a.code.as_str() == FIELD_REACH_BEYOND_MARGIN_CODE
                        && a.source == robot.to_string()
                })
                .map(|a| a.params.clone())
        };

        // Before the robot holds the fleet's settings it works the reach out by
        // its hardware's deceleration: judged then, every start would flash.
        frame_holding(Some(1.4), "not-yet");
        ticks(&mut runtime).await;
        assert_eq!(standing(&runtime), None, "settings not taken yet");

        report(Some(0.81));
        ticks(&mut runtime).await;
        assert_eq!(standing(&runtime), None, "equal to the margin");

        report(Some(1.4));
        ticks(&mut runtime).await;
        let params = standing(&runtime).expect("past the margin");
        assert_eq!(params["reach_mm"], "1400");
        assert_eq!(params["margin_mm"], "810");

        report(Some(0.8));
        ticks(&mut runtime).await;
        assert_eq!(standing(&runtime), None, "within it again");

        report(None);
        ticks(&mut runtime).await;
        assert_eq!(standing(&runtime), None, "a robot that does not say");

        runtime.shutdown().await;
    }

    /// A robot the fleet holds for a software update shows the hold on the
    /// frame as its task, though it is never sent it.
    #[cfg(feature = "serve")]
    #[tokio::test]
    async fn a_held_update_shows_as_the_robots_task() {
        use probe_host_interface::{HostOrder, OrderIntent};

        let park = probe_world::RouteNode {
            enabled: true,
            id: "SL".to_owned(),
            label: None,
            position: probe_world::Pose::new(0.0, 0.0, 0.0),
            constraints: Vec::new(),
            service_point: true,
            wait_models: Vec::new(),
            arrival_radius: None,
        };
        let mut away = park.clone();
        away.id = "A".to_owned();
        away.position = probe_world::Pose::new(10.0, 0.0, 0.0);
        away.service_point = false;
        let link = |id: &str, from: &str, to: &str| probe_world::RouteLink {
            trajectory: None,
            enabled: true,
            id: id.to_owned(),
            from: from.to_owned(),
            to: to.to_owned(),
            cost: Some(10.0),
            speed_limit: None,
            drive: None,
        };
        let graph = RouteGraph::from_nodes_and_links(
            vec![park, away],
            &[link("SLA", "SL", "A"), link("ASL", "A", "SL")],
        );
        let mut rt = FleetRuntime::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        );
        rt.core.set_world(graph, Vec::new());
        let robot = Uuid::new_v4();
        let adapter = StubAdapter::new(StubAdapterConfig::new(robot, nav_caps(), 1));
        rt.register_robot(RobotSession::new(Box::new(adapter)).with_serial_number("AMR-1"));
        let mut input = rt.robot_states().remove(0);
        input.available = true;
        input.localized = true;
        input.position = (0.0, 0.0);
        input.battery = 1.0;
        rt.core.submit_console_order(
            HostOrder::from_intent(
                "SW-1",
                OrderIntent::SoftwareUpdate {
                    release_id: "rel-9".to_owned(),
                    robots: vec!["AMR-1".to_owned()],
                },
            ),
            std::slice::from_ref(&input),
        );
        let drive = rt.core.begin_tick(std::slice::from_ref(&input)).dispatches[0].task_uuid;
        rt.core.confirm_dispatch(drive, robot);
        input.task_events = vec![
            RobotTaskEvent::TaskStarted {
                robot_id: robot,
                task_id: drive,
            },
            RobotTaskEvent::TaskCompleted {
                robot_id: robot,
                task_id: drive,
            },
        ];
        let hold = rt.core.begin_tick(&[input]).signals[0].hold_ticket;

        let frame = crate::serve::build_update(&rt, 0, Vec::new());

        assert_eq!(frame.robots[0].current_task, Some(hold));
    }

    /// A runtime whose `AMR-1` has ended its drive to the service point for
    /// release `rel-9` and is not held yet: the runtime, the robot and where its
    /// signals arrive.
    async fn runtime_at_its_service_point()
    -> (FleetRuntime, Uuid, mpsc::UnboundedReceiver<FleetSignal>) {
        use probe_host_interface::{HostOrder, OrderIntent};

        let node = |id: &str, x: f64| probe_world::RouteNode {
            enabled: true,
            id: id.to_owned(),
            label: None,
            position: probe_world::Pose::new(x, 0.0, 0.0),
            constraints: vec![],
            service_point: id == "SL",
            wait_models: Vec::new(),
            arrival_radius: None,
        };
        let link = |id: &str, from: &str, to: &str| probe_world::RouteLink {
            trajectory: None,
            enabled: true,
            id: id.to_owned(),
            from: from.to_owned(),
            to: to.to_owned(),
            speed_limit: None,
            cost: None,
            drive: None,
        };
        let graph = RouteGraph::from_nodes_and_links(
            vec![node("SL", 0.0), node("A", 10.0)],
            &[link("SLA", "SL", "A"), link("ASL", "A", "SL")],
        );
        let (tx, rx) = mpsc::unbounded_channel();
        let mut rt = FleetRuntime::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, Vec::new())
        .with_signal_sink(tx);
        let robot = Uuid::new_v4();
        let config = StubAdapterConfig::new(robot, nav_caps(), 7).with_position(0.0, 0.0, 0.0);
        rt.register_robot(
            RobotSession::new(Box::new(StubAdapter::new(config))).with_serial_number("AMR-1"),
        );
        first_reports(&rt).await;
        let mut input = rt.robot_states().remove(0);
        rt.core.submit_console_order(
            HostOrder::from_intent(
                "SW-1",
                OrderIntent::SoftwareUpdate {
                    release_id: "rel-9".to_owned(),
                    robots: vec!["AMR-1".to_owned()],
                },
            ),
            std::slice::from_ref(&input),
        );
        let drive = rt.core.begin_tick(std::slice::from_ref(&input)).dispatches[0].task_uuid;
        rt.core.confirm_dispatch(drive, robot);
        input.available = false;
        input.task_events = vec![
            RobotTaskEvent::TaskStarted {
                robot_id: robot,
                task_id: drive,
            },
            RobotTaskEvent::TaskCompleted {
                robot_id: robot,
                task_id: drive,
            },
        ];
        rt.core.begin_tick(&[input]);
        rt.core.finish_tick();
        (rt, robot, rx)
    }

    /// Readiness goes to Solution only once the ledger holds the hold, then once
    /// under the hold's ticket.
    #[tokio::test]
    async fn readiness_waits_for_the_ledger_to_hold_the_hold() {
        let (mut rt, robot, mut signals) = runtime_at_its_service_point().await;
        let mut ledger = BehindGate::default();
        for _ in 0..3 {
            rt.tick_gated(Some(&mut ledger)).await;
        }
        let hold = rt.core.update_hold_of(robot).expect("the robot is held");
        assert!(signals.try_recv().is_err(), "the ledger holds no hold yet");

        ledger.ledger.lag = Duration::ZERO;
        rt.tick_gated(Some(&mut ledger)).await;
        rt.tick_gated(Some(&mut ledger)).await;

        assert!(
            matches!(signals.try_recv(), Ok(FleetSignal::UpdateReady(s)) if s.hold_ticket == hold)
        );
        assert!(signals.try_recv().is_err(), "once");
        rt.shutdown().await;
    }

    /// An immediate stop with a robot held for its update lets no next solution
    /// start until the install's outcome.
    #[tokio::test]
    async fn an_immediate_stop_holds_off_the_next_solution_while_an_update_is_held() {
        let (mut rt, robot, _signals) = runtime_at_its_service_point().await;
        rt.tick().await;
        let hold = rt.core.update_hold_of(robot).expect("the robot is held");

        assert!(!rt.stop_for_solution("sol-1", true, None).await.released);
        rt.tick().await;
        assert!(rt.ready_for_service().is_err());

        assert_eq!(rt.complete_software_update(robot, "rel-9", hold), Ok(true));
        rt.tick().await;
        rt.tick().await;
        assert!(rt.ready_for_service().is_ok());
        rt.shutdown().await;
    }
}
