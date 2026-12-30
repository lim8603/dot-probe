//! External edges of the Fleet Server (ADR-015 §10), behind the `serve` feature.
//!
//! A single tick task owns the [`FleetRuntime`]; gRPC, WebSocket and REST
//! handlers never touch it directly. Instead:
//!
//! - **Control** (`FleetService` RPCs, `POST /orders`) arrives as a
//!   [`ServerCommand`] over an mpsc channel; the tick task applies it
//!   (submit → next tick allocation, cancel → immediately) and replies via a
//!   oneshot. No shared lock, matching the Actor/channel architecture.
//! - **Order intake** (`OrderService`, `POST /orders`) writes the order to the
//!   ledger, then pushes it into a queue the tick drains on its own clock, so
//!   the arrival instant is the fleet's. The tick's status reports reach that
//!   queue only after the ledger committed them (ADR-077).
//! - **Fanout** is a [`FleetUpdate`] the tick task `broadcast`s each tick; every
//!   WebSocket client owns a receiver (lagging clients skip, ADR-015 §10).
//! - **Replay and history** (`/rewind/*`, `/timeline/*`, `/config/retention`) read
//!   the recording, the ops-history index and the retention settings, never the
//!   runtime.
//!
//! `GetRunBundle`, `ListRunBundles` and `FetchWorkInstructionPack` are not
//! implemented and answer `UNIMPLEMENTED`.

// Every gRPC handler returns `Result<_, tonic::Status>` by tonic's contract, and
// `Status` is 176 bytes. Clippy flags our helper functions that share that error
// type, but boxing it would make them disagree with the trait methods they feed.
// The lint is answering a question this file does not get to decide.
#![allow(clippy::result_large_err)]

mod estop_api;
mod signal_api;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::{broadcast, mpsc, oneshot, watch};
use uuid::Uuid;

use probe_event::ProbeEvent;
use probe_event_stream::{EventStream, StreamEvent};

use crate::fleet_core::HistorySink;
use crate::ledger::Admission;
use crate::mission::Mission;
use crate::runtime::{FleetRuntime, HeldAct};
use crate::snapshot::RobotSnapshot;
use crate::tick_times::{Lap, Phase};

/// Counters rows one `ListRobotCounters` answer carries at most; the asker
/// names what it kept and asks again for the rest.
pub const COUNTERS_PAGE: usize = 1_000;

const COMMAND_BUFFER: usize = 64;
const UPDATE_BUFFER: usize = 256;
/// Backpressure bound on the event-stream publisher channel. The tick loop
/// `try_send`s here and drops the batch on a full channel (the fanout is
/// best-effort; the SSOT file stays authoritative), so the control cadence never
/// blocks on Redis latency (ADR-003: bounded mpsc → XADD).
const EVENT_BUFFER: usize = 256;
/// Floor on the tick loop's wall sleep per wake-up. At high rates the per-tick
/// sleep collapses to 1 ms and the loop would wake 1000×/s; instead, acceleration
/// past this floor runs *more sim ticks per wake-up* rather than sleeping less.
const MIN_WALL_SLEEP_MS: u64 = 10;

/// A control command into the runtime-owning tick task.
pub enum ServerCommand {
    /// Run the loop's part of the shutdown sequence: stop taking
    /// orders, hand the ledger the last snapshot, stop the robot actors and wait
    /// until the ledger writer has committed what it held. Replies when done;
    /// the loop has ended by then.
    Close {
        /// Reply channel.
        reply: oneshot::Sender<()>,
    },
    /// Note the boot's crash-loop quarantine decision, made once the ledger
    /// answered after boot.
    BootQuarantine(crate::wire::BootQuarantineBody),
    /// Hold apart the orders the runs before kept dying with, found once the
    /// ledger answered after boot.
    Quarantine {
        /// The orders.
        orders: Vec<Uuid>,
        /// Their ledger rows once held, for the caller to write before intake opens.
        reply: oneshot::Sender<Vec<crate::fleet_core::OrderLedgerRow>>,
    },
    /// Note a one-off fact about the fleet itself on the timeline.
    FleetEvent {
        /// Code, message and parameters.
        event: crate::fleet_core::FleetAlarmText,
        /// Answered once the loop has noted it, for a caller that records that
        /// it did; a closed channel means the loop ended first.
        noted: Option<oneshot::Sender<()>>,
    },
    /// Raise a standing fleet alarm under `code`, or clear it with no text.
    FleetCondition {
        code: &'static str,
        /// Message and parameters while the condition lasts.
        text: Option<(String, std::collections::BTreeMap<String, String>)>,
    },
    /// As [`Self::FleetCondition`], for one a person has to end at once: of grade `Danger`.
    FleetDanger {
        code: &'static str,
        /// Message and parameters while the condition lasts.
        text: Option<(String, std::collections::BTreeMap<String, String>)>,
    },
    /// The unfinished orders a restore could not read.
    UnreadableOrders(Vec<Uuid>),
    /// Submit a mission; replies the new mission id or an error string.
    SubmitMission {
        /// The parsed mission.
        mission: Box<Mission>,
        /// Reply channel.
        reply: oneshot::Sender<Result<Uuid, String>>,
    },
    /// Submit an order the console operator entered (`POST /orders`). Runs the
    /// same admission as an upstream order but stamped `Console`; replies the verdict
    /// so the dialog shows a rejection in place instead of a tick later.
    SubmitOrder {
        /// The order the operator built.
        order: Box<probe_host_interface::HostOrder>,
        /// Reply channel — the outcome the console reads to its operator.
        reply: oneshot::Sender<crate::fleet_core::ProcessOutcome>,
    },
    /// Ask a robot a command on its lifetime counters; the robot's answer, or
    /// why none came, goes to `reply`. See ADR-091.
    CountersCommand {
        robot: Uuid,
        command: probe_fleet_interface::CountersCommand,
        reply: oneshot::Sender<crate::runtime::CountersReply>,
    },
    /// The controller each robot asked for is connected with now. See ADR-091.
    CountersLinks {
        robots: Vec<Uuid>,
        reply: oneshot::Sender<Vec<crate::runtime::CountersLink>>,
    },
    /// Cancel a mission by id; replies `Ok` or an error string.
    CancelMission {
        /// The mission to cancel.
        mission_id: Uuid,
        /// Reply channel.
        reply: oneshot::Sender<Result<(), String>>,
    },
    /// Reconcile the fleet with the robots master data says this solution owns
    /// (ADR-038 for what a declaration means, ADR-039 for the whole-roster
    /// semantics). `InitFleet` and `SyncFleet` both land here — one wire event
    /// each, one apply path between them.
    SyncRobots {
        /// The solution this roster belongs to — a snapshot replaces its
        /// owner's roster and no one else's.
        owner: String,
        /// The whole roster, not a delta.
        roster: Vec<crate::runtime::RobotDeclaration>,
        /// Caller's content hash; `None` (from `InitFleet`) always applies.
        hash: Option<String>,
        /// Reply channel.
        reply: oneshot::Sender<crate::runtime::RosterOutcome>,
    },
    /// Install the job templates a `JobTemplate` order expands into. Lands from
    /// `InitFleet` alongside the roster and from `SyncFleet`; a whole-snapshot swap.
    SetTemplates {
        /// The whole set of templates, not a delta.
        templates: crate::template::TemplateRegistry,
        /// Whether the set changed.
        reply: oneshot::Sender<bool>,
    },
    /// Install the payload types one owner declares, which its robots drive by.
    /// Lands from `InitFleet` alongside the roster and from `SyncFleet`; a
    /// whole-snapshot swap.
    SetPayloadCatalog {
        /// The solution the catalog belongs to, as its roster does.
        owner: String,
        /// The whole catalog, not a delta.
        catalog: crate::drive_settings::Catalog,
        /// Whether it changed.
        reply: oneshot::Sender<bool>,
    },
    /// Install the live `enabled` layer (ADR-068). Lands from `InitFleet`
    /// alongside the roster and from `SyncFleet` whenever the site switches
    /// something off; a whole-snapshot swap, the same discipline the roster
    /// follows.
    SetOverrides {
        /// The whole live layer, not a delta.
        overrides: crate::overrides::Overrides,
        /// The sender's change count of it; 0 = not counted.
        generation: u64,
        /// From `InitFleet`: installed whatever came before. In a session, only
        /// the session's first layer is; see [`admitted`].
        handover: bool,
        /// What the snapshot changed, so the reply can say; `None` = an older
        /// send than the layer in force, not installed.
        reply: oneshot::Sender<Option<crate::overrides::OverrideDiff>>,
    },
    /// Bring back what the order ledger holds unfinished, for a ledger reached
    /// after the tick loop started (ADR-077 ⑧). Intake opens after the reply.
    Restore {
        /// The unfinished orders, missions and pins read from the ledger.
        snapshot: Box<crate::persist::FleetPersistSnapshot>,
        /// Answered once the runtime holds them.
        reply: oneshot::Sender<()>,
    },
    /// Release the hold on a robot whose software update Solution installed.
    /// Lands from `SoftwareUpdateInstalled`, the reverse of the readiness signal.
    SoftwareUpdateInstalled {
        /// The robot's instance id, as the readiness signal named it.
        robot_id: Uuid,
        /// The release that was installed.
        release_id: String,
        /// The hold it ends.
        ticket: Uuid,
        /// Replies whether a held update was found and released, or an error.
        reply: oneshot::Sender<Result<bool, String>>,
    },
    /// Take in how a held software update ended short of an install. Lands from
    /// `SoftwareUpdateSettled`.
    SoftwareUpdateSettled {
        /// The robot's instance id.
        robot_id: Uuid,
        /// The release the update was for.
        release_id: String,
        /// The hold it ends.
        ticket: Uuid,
        /// Failed (with its reason) or cancelled.
        outcome: crate::fleet_core::UpdateOutcome,
        /// Replies whether a held update was found for the pair.
        reply: oneshot::Sender<bool>,
    },
    /// Install a world delivered by `InitFleet` (ADR-039 Amendment 4).
    InstallWorld {
        /// The verified world, built off the tick.
        world: Box<crate::runtime::WorldInstall>,
        /// What the runtime did with it.
        reply: oneshot::Sender<crate::runtime::WorldOutcome>,
    },
    /// The world the fleet runs on and the one reserved to replace it.
    WorldStatus {
        /// Reply channel.
        reply: oneshot::Sender<crate::runtime::WorldStatus>,
    },
    /// The limits a robot reports it drives by.
    DriveLimits {
        robot_id: Uuid,
        /// `None` for a robot this fleet does not hold.
        reply: oneshot::Sender<Option<crate::runtime::DriveLimitsRead>>,
    },
    /// What the fleet hands a robot of its model's settings and what it makes of them.
    RobotSettings {
        robot_id: Uuid,
        /// `None` for a robot this fleet does not hold.
        reply: oneshot::Sender<Option<crate::robot_settings::RobotSettingsLive>>,
    },
    /// The site's policy as the fleet acts on it now (`GET /policy/applied`).
    PolicyApplied {
        /// Reply channel.
        reply: oneshot::Sender<crate::wire::AppliedPolicyBody>,
    },
    /// The missions held because their robot may carry the payload.
    HeldMissions {
        /// Reply channel.
        reply: oneshot::Sender<Vec<crate::wire::HeldMission>>,
    },
    /// Hold a mission whose robot carries, or may carry, the payload, for a person who asks.
    HoldMission {
        /// The mission.
        mission_id: Uuid,
        /// Who acts, when this fleet keeps a ledger.
        record: Option<ActRecord>,
        /// The robot and the mission's order, or why it is not held.
        reply: oneshot::Sender<Result<HeldAct<Uuid>, crate::payload_hold::HoldRefusal>>,
    },
    /// Resume a held mission on the same robot.
    ResumeHeld {
        /// Held mission id.
        mission_id: Uuid,
        /// Where the person found the payload, if they say.
        found: Option<crate::payload_hold::PayloadFound>,
        /// Who acts, when this fleet keeps a ledger.
        record: Option<ActRecord>,
        /// The robot carrying on and the mission's order, or why not.
        reply: oneshot::Sender<Result<HeldAct<Uuid>, crate::payload_hold::HoldError>>,
    },
    /// A person says which payload the robot of a held mission has.
    EnterPayloadId {
        /// Held mission id.
        mission_id: Uuid,
        /// The identifier on the payload.
        payload_id: String,
        /// Who acts, when this fleet keeps a ledger.
        record: Option<ActRecord>,
        /// Who entered it: the access token's subject.
        by: String,
        /// What it did and the mission's order, or why not.
        reply: oneshot::Sender<
            Result<HeldAct<crate::fleet_core::IdEntered>, crate::payload_hold::HoldError>,
        >,
    },
    /// Send a held mission on to another place with the same robot.
    RedirectHeld {
        /// Held mission id.
        mission_id: Uuid,
        /// Where it goes: a port or a node.
        place: String,
        /// Who acts, when this fleet keeps a ledger.
        record: Option<ActRecord>,
        /// Who sends it on: the access token's subject, shown on the robot.
        by: String,
        /// The robot carrying on and the mission's order, or why not.
        reply: oneshot::Sender<Result<HeldAct<Uuid>, crate::payload_hold::HoldError>>,
    },
    /// Apply the site's policy from `InitFleet.policy_json`.
    SetSitePolicy {
        /// The policy as read.
        policy: crate::site_policy::AppliedPolicy,
        /// Done.
        reply: oneshot::Sender<()>,
    },
    /// Settle a held mission the way a person found it.
    SettleHeld {
        /// Held mission id.
        mission_id: Uuid,
        /// How it was found.
        settlement: crate::payload_hold::Settlement,
        /// Who acts, when this fleet keeps a ledger.
        record: Option<ActRecord>,
        /// Where the payload is now and the mission's order, or why not.
        reply: oneshot::Sender<
            Result<HeldAct<crate::payload_hold::PayloadPlace>, crate::payload_hold::HoldError>,
        >,
    },
    /// A person says whether a robot carries a payload (ADR-035 Amendment 2).
    SettlePayload {
        /// The robot.
        robot_id: Uuid,
        /// The slot it is said of; `None` = the whole robot.
        slot: Option<String>,
        /// Whether a payload is aboard.
        aboard: bool,
        /// Who acts, when this fleet keeps a ledger.
        record: Option<ActRecord>,
        /// Whether the fleet remembers one aboard the robot now, or why it was not done.
        reply: oneshot::Sender<Result<bool, crate::runtime::SettlePayloadError>>,
    },
    /// Change how urgent a waiting order is.
    ChangePriority {
        /// Which order.
        order: crate::fleet_core::OrderKey,
        /// The priority it is to have.
        to: crate::order::OrderPriority,
        /// Who asks.
        by: crate::order::PrioritySetBy,
        /// What names the request, so one sent again is told from a new one.
        request: Option<String>,
        /// For the ledger, when this fleet keeps one.
        record: Option<ActRecord>,
        /// What changed, or why not.
        reply: oneshot::Sender<
            Result<crate::fleet_core::PriorityChange, crate::fleet_core::PriorityRefusal>,
        >,
    },
    /// Change where an order takes its payload, for the upstream.
    ChangeDestination {
        /// Which order.
        order: crate::fleet_core::OrderKey,
        /// Where it is to go, named as in an order.
        to: String,
        /// What names the request, so one sent again is told from a new one.
        request: Option<String>,
        /// For the ledger, when this fleet keeps one.
        record: Option<ActRecord>,
        /// What changed, or why not.
        reply: oneshot::Sender<
            Result<crate::fleet_core::DestinationChange, crate::fleet_core::DestinationRefusal>,
        >,
    },
    /// A person releases a robot's tripped circuit breaker.
    ReleaseBreaker {
        /// The robot.
        robot_id: Uuid,
        /// What held it, or why it is not released.
        reply:
            oneshot::Sender<Result<crate::runtime::Released, crate::runtime::ReleaseBreakerError>>,
    },
    /// A person says where a robot stands. See ADR-011.
    SendPose {
        /// The robot.
        robot_id: Uuid,
        /// x and y (m) and heading (rad), on the map of the layout in force.
        place: (f64, f64, f64),
        /// Who says so.
        by: crate::fleet_core::PoseSender,
        /// The request's id, or why there is none.
        reply: oneshot::Sender<Result<Uuid, crate::runtime::SendPoseError>>,
    },
    /// A person saw a door closed on site (ADR-102).
    ConfirmDoorClosed {
        /// The door's placement id.
        door: String,
        /// Done, or why not.
        reply: oneshot::Sender<Result<(), crate::fleet_core::DoorNotLeftOpen>>,
    },
    /// Settle by hand an order the ledger kept but this fleet cannot read.
    SettleUnreadable {
        /// Its order id.
        order_id: Uuid,
        /// The upstream's id, from the ledger.
        external_id: String,
        /// How it was found.
        settlement: crate::payload_hold::Settlement,
        /// Who acts.
        record: Option<ActRecord>,
        /// Where the payload is now, or why not.
        reply: oneshot::Sender<
            Result<crate::payload_hold::PayloadPlace, crate::payload_hold::HoldError>,
        >,
    },
    /// Drop a reserved world swap; replies the hash that was reserved, if any.
    WithdrawWorld {
        /// Reply channel.
        reply: oneshot::Sender<Option<Option<String>>>,
    },
    /// Declared channels no registered robot answers for yet.
    UnconnectedChannels {
        /// Reply channel.
        reply: oneshot::Sender<Vec<crate::runtime::ChannelRequest>>,
    },
    /// Register the robot sessions the serve layer connected from declared
    /// channels, all in one tick.
    RegisterRobots {
        /// The connected sessions, each already carrying its serial.
        sessions: Vec<crate::session::RobotSession>,
        /// Acknowledged once registered.
        reply: oneshot::Sender<()>,
    },
    /// Query a snapshot of fleet status.
    Status {
        /// Reply channel.
        reply: oneshot::Sender<FleetStatusSnapshot>,
    },
    /// Stop for a solution: the loop keeps running and the fleet
    /// waits for the next solution.
    Shutdown {
        /// The solution stopping.
        owner: String,
        /// Stop at once in the fastest safe state instead of draining.
        immediate: bool,
        /// The person who asked, where the solution says who.
        by: Option<crate::estop_latch::Person>,
        /// Where the stop stands.
        reply: oneshot::Sender<crate::runtime::StopOutcome>,
    },
    /// A solution is starting: may it, or is the previous one still stopping?
    ReadyForService {
        /// `Err` names the solution still stopping.
        reply: oneshot::Sender<Result<(), String>>,
    },
    /// Solution has no solution running for this fleet.
    NoHandover,
    /// Solution's last answer leaves the handover waiting, for this reason
    /// (`None` when it did not say).
    HandoverWaiting(Option<crate::runtime::HandoverWaitReason>),
    /// The starting solution is in place: serve it.
    BeginService {
        /// The solution starting.
        owner: String,
        /// The session whose `InitFleet` this ends; its syncs are taken from here.
        session: Uuid,
        /// `Err` names the solution still stopping.
        reply: oneshot::Sender<Result<(), String>>,
    },
    /// Open a service session (ADR-084), on the same terms as a start.
    OpenSession {
        /// The solution the session serves.
        owner: String,
        /// The new session's id, or why none opens.
        reply: oneshot::Sender<Result<Uuid, String>>,
    },
    /// `command`, applied only if the session it names admits it; judged and
    /// applied in one step of the loop, so no other send lands in between.
    InSession {
        /// The session the request names.
        session: Uuid,
        /// The solution the request is for.
        owner: String,
        /// What it needs of the session.
        gate: crate::service_session::Gate,
        /// The command to apply.
        command: Box<ServerCommand>,
        /// Answered with the refusal when the session does not admit it; the
        /// command, and its reply channel with it, is then dropped.
        refused: oneshot::Sender<String>,
    },
}

// The fanout payload shapes live in `crate::wire` so the OpenAPI export and
// its drift guard build without the `serve` feature (ADR-025). Re-exported for
// `serve::FleetUpdate` paths.
use crate::wire::{ConsoleOrderKind, SubmitOrderBody, SubmitOrderReceipt};
pub use crate::wire::{FleetEvent, FleetUpdate, MissionLive, RobotLive};

/// A status snapshot of the fleet: robots and active missions.
#[derive(Clone, Debug)]
pub struct FleetStatusSnapshot {
    /// Latest robot snapshots.
    pub robots: Vec<RobotSnapshot>,
    /// Active (non-terminal) missions.
    pub missions: Vec<MissionSummaryData>,
}

/// One active mission's summary.
#[derive(Clone, Copy, Debug)]
pub struct MissionSummaryData {
    /// Mission id.
    pub id: Uuid,
    /// Lifecycle state.
    pub state: crate::mission::MissionState,
    /// Total tasks.
    pub total_tasks: usize,
    /// Completed tasks.
    pub completed_tasks: usize,
}

/// Handle to a running fleet loop: send commands, subscribe to updates.
#[derive(Clone)]
pub struct FleetServerHandle {
    /// Command intake (control plane).
    pub commands: mpsc::Sender<ServerCommand>,
    /// Fanout source (subscribe per client).
    pub updates: broadcast::Sender<FleetUpdate>,
    /// The same fanout as the console reads it: each tick's update serialized
    /// once and shared by every socket.
    pub frames: broadcast::Sender<Arc<str>>,
    /// Connects a robot over the channel it declares; `None` when this fleet runs no
    /// robot broker.
    pub connector: Option<RobotConnector>,
    /// Where the run stands in its boot sequence, as of the last tick.
    pub status: watch::Receiver<crate::runtime::RunState>,
    /// The run's offline threshold, which the REST surface reads and writes.
    pub comms: Arc<crate::comms_config::CommsConfig>,
    /// The run's software-update time limit, which the REST surface reads and
    /// writes.
    pub sw_update: Arc<crate::sw_update_config::SwUpdateConfig>,
    /// The run's drive-stall limit, which the REST surface reads and writes.
    pub drive_stall: Arc<crate::drive_stall_config::DriveStallConfig>,
    /// How the run's robots fetch a reserved layout, which the REST surface
    /// reads and writes.
    pub layout_rollout: Arc<crate::layout_rollout_config::LayoutRolloutConfig>,
    /// The robot clock thresholds, which the REST surface reads and writes.
    pub clock_tolerance: Arc<crate::clock_tolerance_config::ClockToleranceConfig>,
    /// The run's live-order guard, which the REST surface reads and writes.
    pub intake_config: Arc<crate::intake_config::IntakeConfig>,
    /// The run's network limits, which the REST surface reads and writes.
    pub network_config: Arc<crate::network_config::NetworkConfig>,
    /// The run's order retention, which the REST surface reads and
    /// writes.
    pub order_retention: Arc<crate::order_retention_config::OrderRetentionConfig>,
    /// The run's emergency stops, which people set, release and resume from over REST.
    pub estop_latch: Arc<crate::estop_latch::EstopLatch>,
    /// The furthest sim time (ms) the loop has ticked to. Raised only: the sim
    /// clock never steps back within a run.
    pub reached_ms: Arc<std::sync::atomic::AtomicU64>,
    /// The run's wall-to-sim clock, noted from every frame: where a rewind
    /// window's wall time falls in this run before its segments are sealed.
    pub clock: Arc<crate::replay::RunClock>,
    /// How far the order-event stream is behind the ledger, when the run
    /// copies one: `/status` shows it. See [`Self::with_stream_lag`].
    pub stream_lag: Option<Arc<crate::ledger_stream::StreamLag>>,
    /// The signal map of the map the loop runs on, which the REST surface reads: by the
    /// default settings unless another is put here before it serves.
    pub signal_map: Arc<crate::signal_map::store::SignalMap>,
}

/// Opens the channel a robot declares, addressed by its master-data id. Blocking:
/// the gRPC layer calls it off the async runtime.
pub type RobotConnector = Arc<
    dyn Fn(
            &crate::runtime::ChannelRequest,
        ) -> Result<Box<dyn probe_fleet_interface::FleetInterfacePort>, String>
        + Send
        + Sync,
>;

impl FleetServerHandle {
    /// Run the loop's part of the shutdown sequence and wait for it; false when
    /// the loop is already gone.
    pub async fn close(&self) -> bool {
        let (reply, done) = oneshot::channel();
        if self
            .commands
            .send(ServerCommand::Close { reply })
            .await
            .is_err()
        {
            return false;
        }
        done.await.is_ok()
    }

    /// Let the channels a roster declares connect through `connector`.
    #[must_use]
    pub fn with_connector(mut self, connector: RobotConnector) -> Self {
        self.connector = Some(connector);
        self
    }

    /// Show on `/status` how far the order-event stream `lag` measures is behind
    /// the ledger; `None` when the run copies no stream.
    #[must_use]
    pub fn with_stream_lag(mut self, lag: Option<Arc<crate::ledger_stream::StreamLag>>) -> Self {
        self.stream_lag = lag;
        self
    }
}

/// The deadline the tick loop sleeps to next: one `period` after the `last`, so
/// the work between passes does not stretch the period and the sim clock keeps
/// pace with the wall; or `now`, when the loop has fallen more than a period
/// behind, so it does not run passes back to back to catch up.
fn next_deadline(
    last: tokio::time::Instant,
    period: Duration,
    now: tokio::time::Instant,
) -> tokio::time::Instant {
    (last + period).max(now)
}

/// How long a stalled history sink must take every write before its alarm
/// clears, so a sink at the edge of backpressure does not raise and clear it
/// every tick.
#[cfg(not(test))]
const SINK_CLEAR_AFTER: Duration = Duration::from_secs(10);
#[cfg(test)]
const SINK_CLEAR_AFTER: Duration = Duration::from_millis(200);

/// Debounced health of one history sink, on the monotonic clock: one missed
/// write stalls it at once, and it is whole again only after
/// [`SINK_CLEAR_AFTER`] without a miss.
#[derive(Debug, Default)]
struct SinkWatch {
    stalled: bool,
    clean_since: Option<Instant>,
}

impl SinkWatch {
    /// Note whether the sink took this pass's writes; `Some(stalled)` when the
    /// sink changed state.
    fn observe(&mut self, took: bool, now: Instant) -> Option<bool> {
        if !took {
            self.clean_since = None;
            if self.stalled {
                return None;
            }
            self.stalled = true;
            return Some(true);
        }
        if !self.stalled {
            return None;
        }
        let since = *self.clean_since.get_or_insert(now);
        if now.saturating_duration_since(since) < SINK_CLEAR_AFTER {
            return None;
        }
        self.stalled = false;
        self.clean_since = None;
        Some(false)
    }
}

/// How a history sink's writer, off the tick, tells the tick its writes went:
/// whether the last one failed, and how many have failed so far.
///
/// The count is what makes a miss visible: a write that fails and the next one
/// that goes through can both finish between two ticks, and the last write's
/// state alone would then show nothing missed.
#[derive(Debug, Default)]
pub struct WriteHealth {
    failing: std::sync::atomic::AtomicBool,
    failures: std::sync::atomic::AtomicU64,
}

impl WriteHealth {
    /// Note how a write went; returns whether the write before it had failed.
    pub fn record(&self, ok: bool) -> bool {
        use std::sync::atomic::Ordering::Relaxed;
        if !ok {
            self.failures.fetch_add(1, Relaxed);
        }
        self.failing.swap(!ok, Relaxed)
    }

    /// Whether no write has failed since the count in `seen` and the last one
    /// went through; moves `seen` on to the count now.
    pub fn whole_since(&self, seen: &mut u64) -> bool {
        use std::sync::atomic::Ordering::Relaxed;
        let failures = self.failures.load(Relaxed);
        let missed = failures != *seen;
        *seen = failures;
        !missed && !self.failing.load(Relaxed)
    }
}

/// Spawn the tick task that owns `runtime`, applying queued commands before each
/// tick and broadcasting a [`FleetUpdate`] after it. Returns the control handle.
///
/// When `event_stream` is `Some`, each tick's fresh `ProbeEvent`s and a frame
/// are also published to it (ADR-003 layer 2 — the Live Rewind tail), except
/// order events: those reach the stream only as copies of committed ledger
/// rows ([`crate::ledger_stream`], ADR-077 ④). Publishing is decoupled through
/// a bounded channel and a dedicated publisher task, so a slow or unreachable
/// backend never stalls the control loop; on backpressure the batch is dropped
/// (the recording and the ledger remain authoritative).
///
/// A history sink that drops a batch or fails a write raises its
/// [`HistorySink`](crate::fleet_core::HistorySink) alarm at once; the alarm
/// clears once the sink has taken every write for [`SINK_CLEAR_AFTER`].
///
/// When `recorder` is `Some`, the same batch also goes to the MCAP segment
/// recorder (ADR-042) — one batch built once, two non-blocking sinks: Redis is
/// the live tail, the segment files are the seekable history. When `index` is
/// `Some`, the tick's events also go to the ops-history index (ADR-056). When
/// `outbox` is `Some`, every order that changed is offered to the ledger writer
/// after the commands and after the ticks (ADR-077).
#[must_use]
#[allow(clippy::too_many_lines)] // RATIONALE: the tick loop is one linear body
// with a fork per fanout sink (broadcast, recorder, event stream, ops index);
// splitting a sink out would hide the shared `update`/backpressure flow.
pub fn spawn_fleet_loop(
    mut runtime: FleetRuntime,
    tick_dt: Duration,
    event_stream: Option<Arc<dyn EventStream>>,
    recorder: Option<crate::recorder::RecorderHandle>,
    index: Option<crate::timeline_index::IndexHandle>,
    mut outbox: Option<crate::ledger_outbox::OutboxHandle>,
) -> FleetServerHandle {
    let (cmd_tx, mut cmd_rx) = mpsc::channel::<ServerCommand>(COMMAND_BUFFER);
    let (upd_tx, _) = broadcast::channel::<FleetUpdate>(UPDATE_BUFFER);
    let updates = upd_tx.clone();
    let (frames_tx, _) = broadcast::channel::<Arc<str>>(UPDATE_BUFFER);
    let frames = frames_tx.clone();
    let (status_tx, status) = watch::channel(runtime.run_state());
    let comms = runtime.comms();
    let sw_update = runtime.sw_update_config();
    let drive_stall = runtime.drive_stall_config();
    let layout_rollout = runtime.layout_rollout_config();
    let clock_tolerance = runtime.clock_tolerance_config();
    let intake_config = runtime.intake_config();
    let network_config = runtime.network_config();
    let order_retention = runtime.order_retention_config();
    let signal_map = Arc::new(crate::signal_map::store::SignalMap::new(
        crate::signal_map::store::SignalSettings::default(),
        runtime.map_told(),
    ));
    let estop_latch = runtime.estop_latch();
    let publish_status = move |runtime: &FleetRuntime| {
        status_tx.send_if_modified(|current| {
            let now = runtime.run_state();
            let changed = *current != now;
            *current = now;
            changed
        });
    };
    if outbox.is_some() {
        runtime.retire_on_commit();
    }
    let beat = runtime.take_loop_beat();
    let tick_times = runtime.tick_times();
    let reached_ms = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let loop_reached = Arc::clone(&reached_ms);
    let clock = Arc::new(crate::replay::RunClock::default());
    let loop_clock = Arc::clone(&clock);

    // Decoupled publisher: own the stream in a separate task fed by a bounded
    // mpsc, so the tick loop only does a non-blocking `try_send`.
    // The channel takes batches while the backend refuses them, so the
    // publisher reports how its writes went for the tick to read.
    let stream_health = Arc::new(WriteHealth::default());
    let event_tx = event_stream.map(|stream| {
        let (tx, mut rx) = mpsc::channel::<Vec<StreamEvent>>(EVENT_BUFFER);
        let health = Arc::clone(&stream_health);
        tokio::spawn(async move {
            while let Some(batch) = rx.recv().await {
                let failed = stream.publish(&batch).await.err();
                let was = health.record(failed.is_none());
                match (failed, was) {
                    (Some(e), false) => tracing::warn!("event stream publish failed: {e}"),
                    (None, true) => tracing::info!("event stream takes writes again"),
                    _ => {}
                }
            }
        });
        tx
    });

    tokio::spawn(async move {
        let base_ms = u64::try_from(tick_dt.as_millis()).unwrap_or(u64::MAX);
        let mut rewind_tail = SinkWatch::default();
        let mut recording = SinkWatch::default();
        let mut ops_index = SinkWatch::default();
        // The failure counts each sink's writer had reached when the tick last
        // read it.
        let (mut stream_seen, mut index_seen) = (0_u64, 0_u64);

        let mut closed_reply: Option<oneshot::Sender<()>> = None;
        let mut deadline = tokio::time::Instant::now();
        'run: loop {
            // Pace wall-time by the sim-clock rate (rate > 1 = accelerated).
            // `base_ms` is a tick period (~hundreds of ms) and the result is a positive
            // wall sleep, so the casts lose no meaningful precision.
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                clippy::cast_precision_loss
            )]
            let wall_ms = ((base_ms as f64) / runtime.rate().max(0.01)) as u64;
            let per_tick_ms = wall_ms.max(1);
            let ticks = if wall_ms >= MIN_WALL_SLEEP_MS {
                1
            } else {
                MIN_WALL_SLEEP_MS.div_ceil(per_tick_ms)
            };
            let quiet = Duration::from_millis(per_tick_ms * ticks);
            if let Some(beat) = &beat {
                beat.beat(quiet);
            }
            deadline = next_deadline(deadline, quiet, tokio::time::Instant::now());
            tokio::time::sleep_until(deadline).await;
            // How late the sleep ended, and when the pass's work began.
            let awake = tick_times.is_some().then(|| {
                let late = tokio::time::Instant::now().saturating_duration_since(deadline);
                (late, Instant::now())
            });
            #[cfg(feature = "test-support")]
            hang_if_asked().await;

            let lap = Lap::start(tick_times.as_ref());
            loop {
                match cmd_rx.try_recv() {
                    // Between ticks, so the last tick is whole.
                    Ok(ServerCommand::Close { reply }) => {
                        runtime.begin_closing();
                        publish_status(&runtime);
                        if let Some(outbox) = &mut outbox {
                            offer_tick(outbox, &mut runtime);
                        }
                        closed_reply = Some(reply);
                        break 'run;
                    }
                    Ok(command) => apply_command(&mut runtime, command, outbox.as_mut()).await,
                    Err(mpsc::error::TryRecvError::Empty) => break,
                    // Every sender is gone: nothing can reach this fleet any more.
                    Err(mpsc::error::TryRecvError::Disconnected) => break 'run,
                }
            }
            lap.end(Phase::Commands);
            publish_status(&runtime);

            // Before the ticks: the last iteration has described its events.
            let committed = outbox
                .as_mut()
                .map(crate::ledger_outbox::OutboxHandle::take_committed)
                .unwrap_or_default();
            runtime.retire_finished(&committed);

            // Paused: keep serving commands/fanout but freeze sim ticking.
            if runtime.is_paused() {
                if let Some(outbox) = &mut outbox {
                    offer_tick(outbox, &mut runtime);
                }
                continue;
            }

            let mut report = runtime.tick_gated(outbox.as_mut()).await;
            for _ in 1..ticks {
                report = runtime.tick_gated(outbox.as_mut()).await;
            }
            loop_reached.fetch_max(report.sim_time_ms, std::sync::atomic::Ordering::Relaxed);
            let lap = Lap::start(tick_times.as_ref());
            if let Some(outbox) = &mut outbox {
                offer_tick(outbox, &mut runtime);
            } else {
                // No ledger: what these would record lives in the core alone.
                drop(runtime.take_payload_marks());
                drop(runtime.take_priority_raises());
                drop(runtime.take_put_aways());
            }
            lap.end(Phase::LedgerOffer);
            publish_status(&runtime);

            let lap = Lap::start(tick_times.as_ref());
            let part = Lap::start(tick_times.as_ref());
            // Taken, not read: the fan-out is the log's only reader here, and a
            // log kept whole would grow for the life of the process.
            let fresh_events = runtime.take_events();
            let mut fresh: Vec<FleetEvent> =
                fresh_events.iter().map(FleetEvent::from_event).collect();
            enrich_events(&runtime, &mut fresh);

            let update = build_update(&runtime, report.sim_time_ms, fresh);
            loop_clock.note(update.sim_time_ms, update.wall_time_ms);
            part.end(Phase::FanoutBuild);
            let part = Lap::start(tick_times.as_ref());
            // Serialized once for every reader of the frame: the rewind batch
            // and each console socket share this text.
            let json: Option<Arc<str>> =
                (event_tx.is_some() || recorder.is_some() || frames.receiver_count() > 0)
                    .then(|| serde_json::to_string(&update))
                    .and_then(|encoded| {
                        encoded
                            .map_err(|e| tracing::warn!("frame encode failed: {e}"))
                            .ok()
                    })
                    .map(Arc::from);
            part.end(Phase::FanoutEncode);
            let part = Lap::start(tick_times.as_ref());

            // Layer 2 (ADR-003): publish this tick's fresh events plus one
            // full-frame snapshot of the same instant — Live Rewind replays the
            // exact frames the fanout broadcast, so the replayed map cannot
            // disagree with what the operator saw live. Best-effort,
            // non-blocking — drop on backpressure.
            if event_tx.is_some() || recorder.is_some() {
                let mut batch = Vec::with_capacity(fresh_events.len() + 1);
                // Parallel to `batch`: whether the entry is an order event, which
                // reaches the event stream only from the ledger (ADR-077 ④).
                let mut ledger_owned = Vec::with_capacity(fresh_events.len() + 1);
                for event in &fresh_events {
                    if let Some(entry) = to_stream_event(event) {
                        batch.push(entry);
                        ledger_owned.push(event.is_order());
                    }
                }
                // Appended last: the frame carries the end-of-tick time, which
                // is ≥ every event recorded during the tick, so the batch stays
                // non-decreasing in sim time (the stream's read invariant).
                if let Some(payload) = &json {
                    batch.push(StreamEvent::new(
                        update.sim_time_ms,
                        crate::wire::REWIND_FRAME_KIND,
                        payload.to_string(),
                    ));
                    ledger_owned.push(false);
                }
                if !batch.is_empty() {
                    if let Some(rec) = &recorder {
                        // Clone only when Redis also wants the batch.
                        let own = if event_tx.is_some() {
                            batch.clone()
                        } else {
                            std::mem::take(&mut batch)
                        };
                        let accepted = rec.try_record(own, update.wall_time_ms);
                        if let Some(stalled) = recording.observe(accepted, Instant::now()) {
                            if stalled {
                                tracing::warn!(
                                    "rewind recorder not accepting frames (backed up or stopped) — ticks are missing from the recording"
                                );
                            } else {
                                tracing::info!("rewind recorder caught up");
                            }
                            runtime.judge_history_sink(HistorySink::Recording, stalled);
                        }
                    }
                    let live: Vec<StreamEvent> = batch
                        .into_iter()
                        .zip(ledger_owned)
                        .filter_map(|(entry, owned)| (!owned).then_some(entry))
                        .collect();
                    if let Some(tx) = &event_tx {
                        let queued = live.is_empty() || tx.try_send(live).is_ok();
                        let took = queued && stream_health.whole_since(&mut stream_seen);
                        if let Some(stalled) = rewind_tail.observe(took, Instant::now()) {
                            if stalled && !queued {
                                tracing::warn!(
                                    "event stream backpressure — dropping ticks' entries"
                                );
                            }
                            runtime.judge_history_sink(HistorySink::RewindTail, stalled);
                        }
                    }
                }
            }

            part.end(Phase::FanoutRecord);
            let part = Lap::start(tick_times.as_ref());

            // Third sink (ADR-056): fork this tick's domain events into the ops
            // history index for daily counts/list. Non-blocking like the others;
            // a dropped batch is a gap in the index, never a stalled tick. Built
            // from the enriched `update.events` (names filled in) + the frame's
            // wall time — the calendar-day key the events themselves lack.
            if let Some(idx) = &index
                && !update.events.is_empty()
            {
                let wall_ms = update.wall_time_ms;
                let rows: Vec<crate::timeline_index::IndexRow> = update
                    .events
                    .iter()
                    .map(|e| index_row_of(e, wall_ms))
                    .collect();
                let accepted = idx.try_record(rows);
                if let Some(stalled) =
                    ops_index.observe(accepted && idx.whole_since(&mut index_seen), Instant::now())
                {
                    if stalled && !accepted {
                        tracing::warn!(
                            "ops-timeline index not accepting rows (backed up or stopped) — events are missing from the daily history"
                        );
                    }
                    runtime.judge_history_sink(HistorySink::OpsIndex, stalled);
                }
            }

            // Err only means no subscribers — fine.
            let _ = updates.send(update);
            if let Some(json) = json {
                let _ = frames.send(json);
            }
            part.end(Phase::FanoutSend);
            lap.end(Phase::Fanout);
            if let (Some(times), Some((late, at))) = (&tick_times, awake) {
                times.pass(late, at.elapsed(), quiet);
            }
        }

        if let Some(beat) = &beat {
            beat.retire();
        }
        // Graceful: stop every Actor before the task ends. The runtime goes with
        // it, and so does the ledger host inside it — the writer's last sender
        // but the outbox's own.
        runtime.shutdown().await;
        if let Some(outbox) = outbox {
            outbox.closed().await;
        }
        if let Some(recorder) = recorder {
            recorder.closed().await;
        }
        if let Some(reply) = closed_reply {
            let _ = reply.send(());
        }
    });

    FleetServerHandle {
        commands: cmd_tx,
        updates: upd_tx,
        frames: frames_tx,
        connector: None,
        status,
        comms,
        sw_update,
        drive_stall,
        layout_rollout,
        clock_tolerance,
        intake_config,
        network_config,
        order_retention,
        estop_latch,
        reached_ms,
        clock,
        stream_lag: None,
        signal_map,
    }
}

/// Drill hook: hang the fleet loop for good while the file `FLEET_TEST_STALL_FILE`
/// names exists — a fleet whose loop stopped while the process lives on.
#[cfg(feature = "test-support")]
async fn hang_if_asked() {
    let Some(path) = std::env::var_os("FLEET_TEST_STALL_FILE") else {
        return;
    };
    if std::path::Path::new(&path).exists() {
        tracing::warn!("fleet loop hangs on request ({})", path.to_string_lossy());
        std::future::pending::<()>().await;
    }
}

/// Put operator-facing substance where bare ids stood.
///
/// The wire flattening ([`FleetEvent::from_event`]) is a pure per-event map with
/// no registry in reach, so mission rows would carry only a UUID, which the
/// console refuses to print. This pass runs where the registry *is* in reach:
/// mission events get the mission's name and the robot working it, task events
/// swap the task id for "what work, where to".
/// Puts the mission's name on a mission event: the name is the subject, and `MissionFailed`
/// appends the cause so it is not lost. A name with a code rides with it and its values (the
/// cause as `error`), so the console words it in the viewer's language.
fn name_mission_event(spec: &crate::mission::MissionSpec, event: &mut FleetEvent) {
    let cause = event.detail.take();
    event.detail = Some(match &cause {
        Some(error) => format!("{} — {error}", spec.name),
        None => spec.name.clone(),
    });
    if let Some(code) = &spec.name_code {
        let mut params = spec.name_params.clone();
        if let Some(error) = cause {
            params.insert("error".to_owned(), error);
        }
        event.code = Some(code.clone());
        event.params = Some(params);
    }
}

fn enrich_events(runtime: &FleetRuntime, events: &mut [FleetEvent]) {
    // Task → robot as this tick's task events state it. By the time a mission
    // completes, the core's pin (`task_robot`) is already cleared, so for
    // `MissionCompleted` this batch is the only source of the robot. Collected
    // before the details are rewritten, while they still hold task UUIDs.
    let batch_task_robot: std::collections::HashMap<String, String> = events
        .iter()
        .filter(|e| e.kind.starts_with("Task"))
        .filter_map(|e| Some((e.detail.clone()?, e.robot_id.clone()?)))
        .collect();

    for event in events.iter_mut() {
        match event.kind.as_str() {
            "MissionStarted" | "MissionCompleted" | "MissionFailed" => {
                let Some(mission) = event
                    .mission_id
                    .as_ref()
                    .and_then(|id| Uuid::parse_str(id).ok())
                    .and_then(|id| runtime.missions().iter().find(|m| m.id().as_uuid() == id))
                else {
                    continue;
                };
                name_mission_event(mission.spec(), event);
                if event.robot_id.is_none() {
                    event.robot_id = mission.dag().tasks().iter().find_map(|task| {
                        let task_id = task.id().as_uuid();
                        runtime
                            .robot_of_task(task_id)
                            .map(|robot| robot.to_string())
                            .or_else(|| batch_task_robot.get(&task_id.to_string()).cloned())
                    });
                }
            }
            "TaskStarted" | "TaskCompleted" => {
                let Some(task) = event
                    .detail
                    .as_ref()
                    .and_then(|id| Uuid::parse_str(id).ok())
                    .and_then(|id| {
                        runtime
                            .missions()
                            .iter()
                            .find_map(|m| m.dag().task(crate::ids::TaskId::from_uuid(id)))
                    })
                else {
                    continue;
                };
                event.detail = Some(match task.target() {
                    Some(target) => format!("{} → {target}", task.task_type()),
                    None => task.task_type().to_string(),
                });
            }
            _ => {}
        }
    }
}

/// Assemble one tick's fanout frame from the runtime's current state.
///
/// One function so every lane reads the **same instant**: robot poses, the
/// zone occupancy computed from those same poses (a second read could show a
/// robot outside the zone its marker stands in), the charge-cycle join, and
/// each robot's planned route.
pub(crate) fn build_update(
    runtime: &FleetRuntime,
    sim_time_ms: u64,
    events: Vec<FleetEvent>,
) -> FleetUpdate {
    // The charge cycle lives in the core, not in a robot's reported state, so
    // the roster status has to be joined here.
    let charging: std::collections::HashSet<Uuid> = runtime.charging_robots().into_iter().collect();
    let mut decks = runtime.decks_shown();
    let carrying = runtime.payloads_shown(&decks);
    let snapshots = runtime.robot_snapshots_with_serial();
    let positions: Vec<(Uuid, f64, f64)> = snapshots
        .iter()
        .filter_map(|(s, _)| runtime.place_of(s).map(|(x, y)| (s.robot_id, x, y)))
        .collect();
    let robots = snapshots
        .into_iter()
        .map(|(snapshot, serial)| {
            let is_charging = charging.contains(&snapshot.robot_id);
            let route = runtime
                .route_of(snapshot.robot_id)
                .map(<[String]>::to_vec)
                .unwrap_or_default();
            let alarm_grade = runtime
                .robot_alarm_grade(snapshot.robot_id)
                .map(|g| g.to_string());
            // A robot has no design layer, so without an override it is in service
            // (ADR-068).
            let in_service = runtime.overrides().robot_available(snapshot.robot_id);
            RobotLive::from_snapshot(&snapshot, serial, is_charging)
                .with_held_task(runtime.update_hold_of(snapshot.robot_id))
                .with_route(route)
                .with_alarm_grade(alarm_grade)
                .with_enabled(in_service)
                .with_readiness(runtime.readiness_of(snapshot.robot_id))
                .with_fleet_holds(
                    runtime.breaker_tripped(snapshot.robot_id),
                    runtime.is_stopped_uncommanded(snapshot.robot_id),
                    runtime.own_move_of(snapshot.robot_id),
                )
                .with_payload_aboard(runtime.remembers_payload(snapshot.robot_id))
                .with_carrying(
                    carrying
                        .get(&snapshot.robot_id)
                        .copied()
                        .map_or(crate::wire::CarryingLive::Absent, Into::into),
                )
                .with_deck(
                    decks.remove(&snapshot.robot_id).unwrap_or_default(),
                    runtime.remembers_in_no_slot(snapshot.robot_id),
                )
                .with_redirect(runtime.redirect_of(snapshot.robot_id).map(|r| {
                    crate::wire::RedirectLive {
                        place: r.place.clone(),
                        by: r.by.clone(),
                        put_away: r.put_away,
                    }
                }))
                .with_pose_request(runtime.pose_request_of(snapshot.robot_id))
        })
        .collect();

    let missions = runtime
        .missions()
        .iter()
        .filter(|m| !m.state().is_terminal())
        .map(|m| mission_live(m, runtime.awaits_robot(m), runtime.can_hold(m.id())))
        .collect();

    // Terminal orders ride along (the core caps how many): the order lane must
    // show an order resolving, not drop the row at the moment it does.
    let orders = runtime
        .recent_orders()
        .chain(runtime.orders())
        .map(|record| {
            let identity = runtime.payload_identity(record);
            let mut live = order_live(record, runtime.cancel_waits_for(record), identity);
            live.given_again = runtime.given_again(record);
            live
        })
        .collect();

    let occupants = runtime.charger_occupants();
    let chargers = runtime
        .charger_readouts()
        .into_iter()
        .map(|(id, readout)| crate::wire::ChargerLive {
            robot_id: occupants.get(id.as_str()).copied(),
            charger_id: id.0,
            status: format!("{:?}", readout.status),
        })
        .collect();

    FleetUpdate {
        sim_time_ms,
        wall_time_ms: wall_now_ms(),
        robots,
        events,
        missions,
        orders,
        zones: zones_live(runtime, &positions),
        chargers,
        alarms: runtime
            .active_alarms()
            .map(crate::wire::AlarmLive::from_alarm)
            .collect(),
        estop: runtime.estop_live().cloned(),
    }
}

/// The zones, with who is in each by `positions`.
fn zones_live(
    runtime: &FleetRuntime,
    positions: &[(Uuid, f64, f64)],
) -> Vec<crate::wire::ZoneLive> {
    let zones = runtime.zone_states(positions).into_iter();
    let live = |z: crate::fleet_core::ZoneState| crate::wire::ZoneLive {
        zone_id: z.zone_id,
        occupants: z.occupants,
        reserved: z.reserved,
        polygon: z.polygon,
    };
    zones.map(live).collect()
}

/// Flatten an order for the fanout's order lane.
fn order_live(
    record: &crate::order_manager::OrderRecord,
    cancel_waits_for: Option<crate::wire::CancelWaitsFor>,
    identity: Option<probe_host_interface::HostPayloadIdentity>,
) -> crate::wire::OrderLive {
    let order = record.order();
    let spec = order.spec();
    crate::wire::OrderLive {
        order_id: order.id().as_uuid(),
        external_id: record.external_id().to_string(),
        source: order.source().as_wire().to_owned(),
        state: order.state().name().to_string(),
        // `origin` is transport vocabulary (`destination` also serves a move and any order
        // that puts one payload down, `payload_type` a job template that says one). Other
        // kinds have nothing to fill them with; empty is correct.
        origin: spec
            .intent
            .transport_parts()
            .map(|(o, _, _)| o.to_owned())
            .unwrap_or_default(),
        destination: match (spec.destination(), &spec.intent) {
            (Some(destination), _) => destination.to_owned(),
            (
                None,
                OrderIntent::Transport { destination, .. } | OrderIntent::Move { destination, .. },
            ) => destination.clone(),
            _ => String::new(),
        },
        payload_type: spec.payload_type().unwrap_or_default().to_owned(),
        payload_id: spec.payload_id.clone(),
        payload_identity: identity.map(Into::into),
        priority: spec.priority.into(),
        priority_by: record.priority_by(),
        mission_ids: record
            .missions()
            .iter()
            .map(crate::ids::MissionId::as_uuid)
            .collect(),
        rejection_reason: order
            .rejection()
            .map(|r| crate::order::RejectionReason::name(r).to_string()),
        cancel_kind: order
            .cancellation()
            .map(|k| crate::order::CancelKind::name(k).to_string()),
        cancel_refusal: record.cancel_refused(),
        cancel_waits_for,
        destination_changed_from: record.destination_changed_from().map(str::to_owned),
        given_again: None,
    }
}

/// Flatten an active mission for the fanout's mission lane. `waiting_for_robot` and
/// `can_hold` as the core says.
fn mission_live(mission: &Mission, waiting_for_robot: bool, can_hold: bool) -> MissionLive {
    let summary = mission_summary(mission);
    MissionLive {
        mission_id: summary.id,
        state: format!("{:?}", summary.state),
        total_tasks: u32::try_from(summary.total_tasks).unwrap_or(u32::MAX),
        completed_tasks: u32::try_from(summary.completed_tasks).unwrap_or(u32::MAX),
        waiting_for_robot,
        can_hold,
    }
}

/// An act on an order or a robot, for the ledger: who acts, and who hears once
/// it is committed.
pub struct ActRecord {
    /// The person who acts; `None` for the upstream.
    pub actor: Option<crate::ledger::Actor>,
    /// Hears once the act and the tick that carried it out are committed.
    pub done: oneshot::Sender<()>,
}

/// Hand an act the core carried out to the ledger writer, to commit with this
/// tick's snapshots.
fn hand_over_act(
    outbox: Option<&mut crate::ledger_outbox::OutboxHandle>,
    record: Option<ActRecord>,
    order_id: Uuid,
    kind: &'static str,
    body: serde_json::Value,
) {
    if let (Some(outbox), Some(ActRecord { actor, done })) = (outbox, record) {
        outbox.act(crate::ledger_outbox::Act {
            order_id,
            event: Some(crate::ledger_outbox::ActEvent { kind, body, actor }),
            done: Some(done),
        });
    }
}

/// Change an order's priority and hand the change to the ledger writer, to
/// commit with the order's row.
fn apply_priority_command(
    runtime: &mut FleetRuntime,
    command: ServerCommand,
    outbox: Option<&mut crate::ledger_outbox::OutboxHandle>,
) {
    let ServerCommand::ChangePriority {
        order,
        to,
        by,
        request,
        record,
        reply,
    } = command
    else {
        return;
    };
    let done = runtime.change_priority(&order, to, by, request.as_deref());
    if let (Ok(change), Some(outbox), Some(ActRecord { actor, done })) = (&done, outbox, record) {
        // An asker told of a priority already in effect hears it only once the
        // ledger holds it: the change that made it may still be on its way there.
        outbox.act(crate::ledger_outbox::Act {
            order_id: change.order,
            event: change
                .changed
                .then(|| crate::ledger_outbox::ActEvent::priority(change, by, actor)),
            done: Some(done),
        });
    }
    let _ = reply.send(done);
}

/// Change where an order takes its payload and hand the change to the ledger writer, to
/// commit with the order's row.
fn apply_destination_command(
    runtime: &mut FleetRuntime,
    command: ServerCommand,
    outbox: Option<&mut crate::ledger_outbox::OutboxHandle>,
) {
    let ServerCommand::ChangeDestination {
        order,
        to,
        request,
        record,
        reply,
    } = command
    else {
        return;
    };
    let done = runtime.change_destination(&order, &to, request.as_deref());
    if let (Ok(change), Some(outbox), Some(ActRecord { done, .. })) = (&done, outbox, record) {
        // As for a priority already in effect: heard only once the ledger holds it.
        let did = change.changed || change.went_on.is_some();
        outbox.act(crate::ledger_outbox::Act {
            order_id: change.order,
            event: did.then(|| crate::ledger_outbox::ActEvent::destination(change)),
            done: Some(done),
        });
    }
    let _ = reply.send(done);
}

/// `body` of an act on record, with the `slot` of the payload where that is known.
fn of_slot(slot: Option<String>, mut body: serde_json::Value) -> serde_json::Value {
    if let Some(slot) = slot {
        body["slot"] = slot.into();
    }
    body
}

/// The held-mission commands and the site's payload-hold options.
async fn apply_hold_command(
    runtime: &mut FleetRuntime,
    command: ServerCommand,
    outbox: Option<&mut crate::ledger_outbox::OutboxHandle>,
) {
    match command {
        ServerCommand::SetSitePolicy { policy, reply } => {
            runtime.apply_policy(policy);
            let _ = reply.send(());
        }
        ServerCommand::PolicyApplied { reply } => {
            let _ = reply.send(runtime.policy_applied());
        }
        ServerCommand::HeldMissions { reply } => {
            let _ = reply.send(runtime.held_missions());
        }
        command @ ServerCommand::HoldMission { .. } => {
            apply_hold_request(runtime, command, outbox).await;
        }
        ServerCommand::ResumeHeld {
            mission_id,
            found,
            record,
            reply,
        } => {
            let slot = runtime.slot_of_mission(mission_id);
            let done = runtime.resume_held(mission_id, found).await;
            if let Ok(held) = &done {
                hand_over_act(
                    outbox,
                    record,
                    held.order,
                    crate::ledger::EVENT_PAYLOAD_RESUMED,
                    of_slot(
                        slot,
                        serde_json::json!({
                            "mission_id": mission_id, "robot_id": held.result, "cause": held.cause,
                            "payload": found
                        }),
                    ),
                );
            }
            let _ = reply.send(done);
        }
        ServerCommand::EnterPayloadId {
            mission_id,
            payload_id,
            record,
            by,
            reply,
        } => {
            let slot = runtime.slot_of_mission(mission_id);
            let done = runtime
                .confirm_payload_id(mission_id, &payload_id, Some(&by))
                .await;
            // Entered twice, it is on record once.
            if let Ok(held) = &done
                && !held.result.repeated
            {
                hand_over_act(
                    outbox,
                    record,
                    held.order,
                    crate::ledger::EVENT_PAYLOAD_ID_ENTERED,
                    of_slot(
                        slot,
                        serde_json::json!({
                            "mission_id": mission_id, "robot_id": held.result.robot,
                            "cause": held.cause, "payload_id": payload_id
                        }),
                    ),
                );
            }
            let _ = reply.send(done);
        }
        ServerCommand::RedirectHeld {
            mission_id,
            place,
            record,
            by,
            reply,
        } => {
            let slot = runtime.slot_of_mission(mission_id);
            let done = runtime.redirect_held(mission_id, &place, Some(&by)).await;
            if let Ok(held) = &done {
                hand_over_act(
                    outbox,
                    record,
                    held.order,
                    crate::ledger::EVENT_PAYLOAD_REDIRECTED,
                    of_slot(
                        slot,
                        serde_json::json!({
                            "mission_id": mission_id, "robot_id": held.result, "place": place,
                            "cause": held.cause
                        }),
                    ),
                );
            }
            let _ = reply.send(done);
        }
        _ => {}
    }
}

/// A person has a mission held.
async fn apply_hold_request(
    runtime: &mut FleetRuntime,
    command: ServerCommand,
    outbox: Option<&mut crate::ledger_outbox::OutboxHandle>,
) {
    let ServerCommand::HoldMission {
        mission_id,
        record,
        reply,
    } = command
    else {
        return;
    };
    let slot = runtime.slot_of_mission(mission_id);
    let done = runtime.hold_by_person(mission_id).await;
    if let Ok(held) = &done {
        hand_over_act(
            outbox,
            record,
            held.order,
            crate::ledger::EVENT_PAYLOAD_HELD,
            of_slot(
                slot,
                serde_json::json!({
                    "mission_id": mission_id, "robot_id": held.result, "cause": held.cause
                }),
            ),
        );
    }
    let _ = reply.send(done);
}

/// A person settling what they found on site: where a payload is, on a held
/// mission, on an order this fleet cannot read, or aboard a robot between
/// orders, and that a door a robot left open is closed.
fn apply_settle_command(
    runtime: &mut FleetRuntime,
    command: ServerCommand,
    outbox: Option<&mut crate::ledger_outbox::OutboxHandle>,
) {
    match command {
        ServerCommand::SettleHeld {
            mission_id,
            settlement,
            record,
            reply,
        } => {
            let slot = runtime.slot_of_mission(mission_id);
            let done = runtime.settle_held(mission_id, &settlement);
            if let Ok(held) = &done {
                hand_over_act(
                    outbox,
                    record,
                    held.order,
                    crate::ledger::EVENT_PAYLOAD_SETTLED,
                    of_slot(
                        slot,
                        serde_json::json!({
                            "mission_id": mission_id, "settlement": settlement, "place": held.result,
                            "cause": held.cause
                        }),
                    ),
                );
            }
            let _ = reply.send(done);
        }
        ServerCommand::SettleUnreadable {
            order_id,
            external_id,
            settlement,
            record,
            reply,
        } => {
            let done = runtime.settle_unreadable(order_id, &external_id, &settlement);
            if let Ok(place) = &done {
                hand_over_act(
                    outbox,
                    record,
                    order_id,
                    crate::ledger::EVENT_PAYLOAD_SETTLED,
                    serde_json::json!({
                        "order_id": order_id, "settlement": settlement, "place": place,
                        "cause": "unreadable_record"
                    }),
                );
            }
            let _ = reply.send(done);
        }
        ServerCommand::SettlePayload {
            robot_id,
            slot,
            aboard,
            record,
            reply,
        } => {
            let done = runtime.settle_payload(robot_id, slot.as_deref(), aboard);
            if let Ok(settled) = &done
                && let (Some(outbox), Some(ActRecord { actor, done })) = (outbox, record)
            {
                // Behind what the core marked before it, so the robot's last
                // row is the memory the core now holds.
                hand_over_payload_marks(outbox, runtime);
                outbox.payload(crate::ledger_outbox::PayloadRow {
                    robot_id,
                    aboard: settled.aboard,
                    slots: settled.slots.clone(),
                    order_id: None,
                    actor,
                    of_slots: slot.is_some(),
                    done: Some(done),
                });
            }
            let _ = reply.send(done.map(|settled| settled.aboard));
        }
        ServerCommand::ConfirmDoorClosed { door, reply } => {
            let _ = reply.send(runtime.confirm_door_closed(&door));
        }
        command @ ServerCommand::ChangePriority { .. } => {
            apply_priority_command(runtime, command, outbox);
        }
        _ => {}
    }
}

/// How Solution says a held software update ended.
fn apply_software_update_command(runtime: &mut FleetRuntime, command: ServerCommand) {
    match command {
        ServerCommand::SoftwareUpdateInstalled {
            robot_id,
            release_id,
            ticket,
            reply,
        } => {
            let _ = reply.send(runtime.complete_software_update(robot_id, &release_id, ticket));
        }
        ServerCommand::SoftwareUpdateSettled {
            robot_id,
            release_id,
            ticket,
            outcome,
            reply,
        } => {
            let _ =
                reply.send(runtime.settle_software_update(robot_id, &release_id, ticket, outcome));
        }
        _ => {}
    }
}

/// The reads of what robots report: the channels no robot came in on, the limits one
/// drives by, and what one makes of its settings.
fn answer_robot_read(runtime: &FleetRuntime, command: ServerCommand) {
    match command {
        ServerCommand::UnconnectedChannels { reply } => {
            let _ = reply.send(runtime.unconnected_channels());
        }
        ServerCommand::DriveLimits { robot_id, reply } => {
            let _ = reply.send(runtime.drive_limits_of(robot_id));
        }
        ServerCommand::RobotSettings { robot_id, reply } => {
            let _ = reply.send(runtime.robot_settings_of(robot_id));
        }
        _ => {}
    }
}

/// What a person does to one robot: releases it, or says where it stands.
async fn apply_robot_act(runtime: &mut FleetRuntime, command: ServerCommand) {
    match command {
        ServerCommand::ReleaseBreaker { robot_id, reply } => {
            let _ = reply.send(runtime.release_breaker(robot_id).await);
        }
        ServerCommand::SendPose {
            robot_id,
            place,
            by,
            reply,
        } => {
            let _ = reply.send(runtime.send_pose(robot_id, place, by));
        }
        _ => {}
    }
}

/// Register the sessions a roster connected, all in this tick.
fn register_robots(
    runtime: &mut FleetRuntime,
    sessions: Vec<crate::session::RobotSession>,
    reply: oneshot::Sender<()>,
) {
    for session in sessions {
        runtime.register_robot(session);
    }
    let _ = reply.send(());
}

/// The world commands (ADR-039 Amendment 4).
fn apply_world_command(runtime: &mut FleetRuntime, command: ServerCommand) {
    match command {
        ServerCommand::InstallWorld { world, reply } => {
            let _ = reply.send(runtime.install_world(*world));
        }
        ServerCommand::WorldStatus { reply } => {
            let _ = reply.send(runtime.world_status());
        }
        ServerCommand::WithdrawWorld { reply } => {
            let _ = reply.send(runtime.withdraw_world());
        }
        _ => {}
    }
}

fn note_fleet_event(
    runtime: &mut FleetRuntime,
    event: crate::fleet_core::FleetAlarmText,
    noted: Option<oneshot::Sender<()>>,
) {
    runtime.note_fleet_event(event);
    if let Some(noted) = noted {
        let _ = noted.send(());
    }
}

/// The commands on robots' lifetime counters. See ADR-091.
fn apply_counters_command(runtime: &FleetRuntime, command: ServerCommand) {
    match command {
        ServerCommand::CountersCommand {
            robot,
            command,
            reply,
        } => runtime.counters_command(robot, command, reply),
        ServerCommand::CountersLinks { robots, reply } => {
            let _ = reply.send(runtime.counters_links(&robots));
        }
        _ => {}
    }
}

/// Install the payload catalog the tick task was handed, in send order.
fn apply_payloads_command(runtime: &mut FleetRuntime, command: ServerCommand) {
    if let ServerCommand::SetPayloadCatalog {
        owner,
        catalog,
        reply,
    } = command
    {
        let _ = reply.send(runtime.set_payload_catalog(&owner, catalog));
    }
}

fn apply_overrides_command(runtime: &mut FleetRuntime, command: ServerCommand) {
    if let ServerCommand::SetOverrides {
        overrides,
        generation,
        handover,
        reply,
    } = command
    {
        let _ = reply.send(runtime.set_overrides_in_order(overrides, generation, handover));
    }
}

/// The command to apply: `command` itself, or the one an
/// [`InSession`](ServerCommand::InSession) carries once its session admits it.
/// `None` when refused.
///
/// The session's first live layer from `InitFleet` is installed whatever came
/// before; a later `InitFleet` in the same session is ordered by generation.
fn admitted(runtime: &mut FleetRuntime, command: ServerCommand) -> Option<ServerCommand> {
    let ServerCommand::InSession {
        session,
        owner,
        gate,
        command,
        refused,
    } = command
    else {
        return Some(command);
    };
    if let Err(why) = runtime.admit_session(session, &owner, gate) {
        // Another solution's late stop changes nothing of the current session:
        // it lets that solution go, as a stop from a solution not served does.
        if gate == crate::service_session::Gate::Stop
            && runtime
                .session_owner()
                .is_some_and(|current| current != owner)
            && let ServerCommand::Shutdown { owner, reply, .. } = *command
        {
            let _ = reply.send(runtime.let_go_previous(&owner));
            return None;
        }
        let _ = refused.send(why);
        return None;
    }
    let mut command = *command;
    if let ServerCommand::SetOverrides { handover, .. } = &mut command
        && *handover
    {
        *handover = runtime.claim_first_layer(session);
    }
    Some(command)
}

#[allow(clippy::too_many_lines, reason = "one arm a command")]
async fn apply_command(
    runtime: &mut FleetRuntime,
    command: ServerCommand,
    outbox: Option<&mut crate::ledger_outbox::OutboxHandle>,
) {
    let Some(command) = admitted(runtime, command) else {
        return;
    };
    match command {
        // The loop takes it before it gets here: closing ends the loop.
        ServerCommand::Close { reply } => drop(reply),
        ServerCommand::SubmitMission { mission, reply } => {
            let id = mission.id().as_uuid();
            let result = runtime
                .submit_mission(*mission)
                .map(|()| id)
                .map_err(|e| e.to_string());
            let _ = reply.send(result);
        }
        ServerCommand::SubmitOrder { order, reply } => {
            // Runs synchronously against the current robot states, so the reply
            // carries the admission verdict (rejection reason included) and the console
            // can show it in the dialog.
            let _ = reply.send(runtime.submit_console_order(*order));
        }
        command @ (ServerCommand::CountersCommand { .. } | ServerCommand::CountersLinks { .. }) => {
            apply_counters_command(runtime, command);
        }
        ServerCommand::CancelMission { mission_id, reply } => {
            let result = runtime
                .cancel_mission(mission_id)
                .await
                .map_err(|e| e.to_string());
            let _ = reply.send(result);
        }
        ServerCommand::SyncRobots {
            owner,
            roster,
            hash,
            reply,
        } => {
            let _ = reply.send(runtime.apply_robot_roster(&owner, roster, hash.as_deref()));
        }
        ServerCommand::SetTemplates { templates, reply } => {
            let _ = reply.send(runtime.set_templates(templates));
        }
        command @ ServerCommand::SetPayloadCatalog { .. } => {
            apply_payloads_command(runtime, command);
        }
        command @ ServerCommand::SetOverrides { .. } => apply_overrides_command(runtime, command),
        ServerCommand::Restore { snapshot, reply } => {
            runtime.restore(*snapshot);
            let _ = reply.send(());
        }
        ServerCommand::FleetEvent { event, noted } => note_fleet_event(runtime, event, noted),
        ServerCommand::FleetCondition { code, text } => runtime.stand_fleet_alarm(code, text),
        ServerCommand::FleetDanger { code, text } => runtime.stand_fleet_danger(code, text),
        ServerCommand::UnreadableOrders(orders) => runtime.note_unreadable_orders(orders),
        ServerCommand::BootQuarantine(decision) => runtime.note_boot_quarantine(decision),
        ServerCommand::Quarantine { orders, reply } => {
            let _ = reply.send(runtime.quarantine_for_ledger(&orders).await);
        }
        command @ (ServerCommand::SoftwareUpdateInstalled { .. }
        | ServerCommand::SoftwareUpdateSettled { .. }) => {
            apply_software_update_command(runtime, command);
        }
        command @ (ServerCommand::InstallWorld { .. }
        | ServerCommand::WorldStatus { .. }
        | ServerCommand::WithdrawWorld { .. }) => apply_world_command(runtime, command),
        command @ (ServerCommand::HeldMissions { .. }
        | ServerCommand::HoldMission { .. }
        | ServerCommand::ResumeHeld { .. }
        | ServerCommand::EnterPayloadId { .. }
        | ServerCommand::RedirectHeld { .. }
        | ServerCommand::SetSitePolicy { .. }
        | ServerCommand::PolicyApplied { .. }) => {
            apply_hold_command(runtime, command, outbox).await;
        }
        command @ (ServerCommand::SettleHeld { .. }
        | ServerCommand::SettleUnreadable { .. }
        | ServerCommand::SettlePayload { .. }
        | ServerCommand::ChangePriority { .. }
        | ServerCommand::ConfirmDoorClosed { .. }) => {
            apply_settle_command(runtime, command, outbox);
        }
        command @ ServerCommand::ChangeDestination { .. } => {
            apply_destination_command(runtime, command, outbox);
        }
        command @ (ServerCommand::ReleaseBreaker { .. } | ServerCommand::SendPose { .. }) => {
            apply_robot_act(runtime, command).await;
        }
        command @ (ServerCommand::UnconnectedChannels { .. }
        | ServerCommand::DriveLimits { .. }
        | ServerCommand::RobotSettings { .. }) => answer_robot_read(runtime, command),
        ServerCommand::RegisterRobots { sessions, reply } => {
            register_robots(runtime, sessions, reply);
        }
        ServerCommand::Status { reply } => {
            let _ = reply.send(status_snapshot(runtime));
        }
        ServerCommand::Shutdown {
            owner,
            immediate,
            by,
            reply,
        } => {
            let _ = reply.send(runtime.stop_for_solution(&owner, immediate, by).await);
        }
        command @ (ServerCommand::ReadyForService { .. }
        | ServerCommand::BeginService { .. }
        | ServerCommand::OpenSession { .. }
        | ServerCommand::InSession { .. }) => apply_service_command(runtime, command),
        ServerCommand::NoHandover => runtime.no_handover(),
        ServerCommand::HandoverWaiting(reason) => runtime.handover_waiting(reason),
    }
}

/// The robots and the missions not yet over, as a `Status` command reads them.
fn status_snapshot(runtime: &FleetRuntime) -> FleetStatusSnapshot {
    let missions = runtime
        .missions()
        .iter()
        .filter(|m| !m.state().is_terminal())
        .map(mission_summary)
        .collect();
    FleetStatusSnapshot {
        robots: runtime.robot_snapshots(),
        missions,
    }
}

/// Start a solution's service and its session (ADR-084).
fn apply_service_command(runtime: &mut FleetRuntime, command: ServerCommand) {
    match command {
        ServerCommand::ReadyForService { reply } => {
            let _ = reply.send(runtime.ready_for_service());
        }
        ServerCommand::BeginService {
            owner,
            session,
            reply,
        } => {
            let begun = runtime.begin_service(&owner);
            if begun.is_ok() {
                runtime.mark_session_ready(session);
            }
            let _ = reply.send(begun);
        }
        ServerCommand::OpenSession { owner, reply } => {
            let _ = reply.send(runtime.open_session(&owner));
        }
        // `admitted` has unwrapped it.
        _ => {}
    }
}

/// Map a `ProbeEvent` onto a transport-neutral [`StreamEvent`] (sim-time key,
/// discriminant tag, JSON body). Returns `None` only if serialization fails —
/// the event is then dropped (rather than failing the tick) but logged, so a
/// new event type with a non-serializable field surfaces instead of silently
/// vanishing from the stream.
fn to_stream_event(e: &ProbeEvent) -> Option<StreamEvent> {
    match serde_json::to_string(e) {
        Ok(payload) => Some(StreamEvent::new(
            e.sim_time().as_ms(),
            ProbeEvent::type_name(e),
            payload,
        )),
        Err(err) => {
            tracing::warn!(
                "dropping event `{}` from the stream — serialize failed: {err}",
                ProbeEvent::type_name(e)
            );
            None
        }
    }
}

/// Flatten one enriched [`FleetEvent`] into an [`IndexRow`](crate::timeline_index::IndexRow)
/// for the ops-history index (ADR-056). The event already carries the console
/// projection (`category`/`severity`/`robot_id`/`detail`); `wall_ms` comes from the
/// frame — the calendar-day key the per-event shape lacks.
fn index_row_of(e: &FleetEvent, wall_ms: u64) -> crate::timeline_index::IndexRow {
    crate::timeline_index::IndexRow {
        wall_ms,
        sim_ms: e.sim_time_ms,
        kind: e.kind.clone(),
        category: format!("{:?}", e.category),
        grade: e.severity.clone(),
        robot_id: e.robot_id.clone(),
        detail: e.detail.clone(),
        code: e.code.clone(),
        params: e.params.clone(),
        end_reason: e.end_reason.clone(),
    }
}

fn mission_summary(m: &Mission) -> MissionSummaryData {
    let tasks = m.dag().tasks();
    MissionSummaryData {
        id: m.id().as_uuid(),
        state: m.state(),
        total_tasks: tasks.len(),
        completed_tasks: tasks
            .iter()
            .filter(|t| t.state() == crate::task::TaskState::Completed)
            .count(),
    }
}

// ── gRPC FleetService ───────────────────────────────────────────────────

use probe_proto::fleet::fleet_service_server::{FleetService, FleetServiceServer};
use probe_proto::fleet::sync_fleet_request::Snapshot as ProtoSnapshot;
use probe_proto::fleet::{
    ApplyMode as ProtoApplyMode,
    FetchPackRequest,
    FetchPackResponse,
    GetRunBundleRequest,
    InitFleetRequest,
    InitFleetResponse,
    JobTemplateConfig,
    ListPayloadMovesRequest,
    ListPayloadMovesResponse,
    ListRobotCountersRequest,
    ListRobotCountersResponse,
    ListRunBundlesRequest,
    ListRunBundlesResponse,
    OpenSessionRequest,
    OpenSessionResponse,
    ReplaceRobotPartRequest,
    RestoreRobotCountersRequest,
    RobotConfig,
    RobotCountersAfterRequest,
    RobotCountersAfterResponse,
    RobotCountersLink,
    RobotCountersOutcome,
    RobotCountersRow,
    RobotCountersWriteResponse,
    RunBundleResponse,
    SetRobotBaselineRequest,
    ShutdownFleetRequest,
    // `RobotRoster` is only used by the tests; importing it here warns as unused.
    ShutdownFleetResponse,
    SoftwareUpdateInstalledRequest,
    SoftwareUpdateInstalledResponse,
    SoftwareUpdateOutcome,
    SoftwareUpdateSettledRequest,
    SoftwareUpdateSettledResponse,
    SyncFleetRequest,
    SyncFleetResponse,
};
use probe_proto::order::order_service_server::{OrderService, OrderServiceServer};
use probe_proto::order::{
    CancelKind as ProtoCancelKind, CancelOrderRequest, CancelOrderResponse,
    ChangeOrderDestinationRequest, ChangeOrderDestinationResponse, ChangeOrderPriorityRequest,
    ChangeOrderPriorityResponse, DestinationRefusal, EndReason as ProtoEndReason,
    GetOrderStatusRequest, OrderKind as ProtoOrderKind, OrderState as ProtoOrderState,
    OrderStatus as ProtoOrderStatus, PriorityRefusal, RejectionReason as ProtoRejectionReason,
    StreamOrderStatusRequest, SubmitOrderRequest, SubmitOrderResponse,
};
use tonic::service::interceptor::InterceptedService;
use tonic::{Request, Response, Status};

use crate::order::OrderIntent;

/// gRPC `OrderService` (`proto/order.proto`) — the door the Order Simulation
/// server and any real MES/WMS knock on.
///
/// It writes the order to the ledger, then pushes it into the `QueuedHost`; the
/// Fleet takes the orders in on its own tick. That keeps the arrival instant on
/// the Fleet's clock and keeps the decision core free of the transport.
pub struct OrderGrpc {
    host: crate::host_queue::QueuedHost,
    intake: crate::ledger::Intake,
    /// This fleet process's identity, minted once at startup. Sent as a
    /// `fleet-epoch` response header on [`stream_order_status`]; a value that
    /// changes across an upstream's reconnect means the fleet process restarted.
    /// It does not mean the orders are gone: with a ledger they are restored and
    /// their status announced again (ADR-077 ⑧). An upstream that sees it change
    /// asks `GetOrderStatus` about the orders it still has open, and only an order
    /// answered `NOT_FOUND` was lost (a volatile intake).
    ///
    /// [`stream_order_status`]: OrderService::stream_order_status
    fleet_epoch: String,
    /// The boot phase; orders are refused `UNAVAILABLE` before the handover.
    /// `None` takes orders from the start.
    status: Option<watch::Receiver<crate::runtime::RunState>>,
    /// The tick loop, which judges what is answered with a verdict. `None`
    /// leaves those calls `UNAVAILABLE`.
    commands: Option<mpsc::Sender<ServerCommand>>,
}

impl OrderGrpc {
    /// The service over an intake buffer, writing through `intake`.
    #[must_use]
    pub fn new(host: crate::host_queue::QueuedHost, intake: crate::ledger::Intake) -> Self {
        Self {
            host,
            intake,
            fleet_epoch: Uuid::new_v4().to_string(),
            status: None,
            commands: None,
        }
    }

    /// The same, asking the tick loop behind `commands` for verdicts.
    #[must_use]
    pub fn with_commands(mut self, commands: mpsc::Sender<ServerCommand>) -> Self {
        self.commands = Some(commands);
        self
    }

    /// The same, taking orders only once the boot phase does.
    #[must_use]
    pub fn with_status(mut self, status: watch::Receiver<crate::runtime::RunState>) -> Self {
        self.status = Some(status);
        self
    }

    fn refusal(&self) -> Option<&'static str> {
        self.status
            .as_ref()
            .and_then(|s| refusal_of(s.borrow().phase))
    }

    /// The same, answering under `epoch` — the one the run record holds.
    #[must_use]
    pub fn with_epoch(mut self, epoch: Uuid) -> Self {
        self.fleet_epoch = epoch.to_string();
        self
    }

    /// Wrap an intake buffer as a tonic service.
    #[allow(
        clippy::must_use_candidate,
        reason = "OrderServiceServer is already #[must_use]; adding it here triggers double_must_use"
    )]
    pub fn server(
        host: crate::host_queue::QueuedHost,
        intake: crate::ledger::Intake,
    ) -> OrderServiceServer<Self> {
        OrderServiceServer::new(Self::new(host, intake))
    }
}

/// `SubmitOrderResponse.error_message` when the external id already names an
/// order this fleet took, with different content (`rejection_reason` =
/// `EXTERNAL_ID_CONFLICT`). Stable: upstreams match on the prefix.
pub const EXTERNAL_ID_CONFLICT_MESSAGE: &str =
    "EXTERNAL_ID_CONFLICT: the external id already names an order with different content";

/// The `UNAVAILABLE` message for an order that arrives before the handover.
pub const STARTING_MESSAGE: &str = "fleet is starting: waiting for its solution's handover";

/// The `UNAVAILABLE` message for an order that arrives during the shutdown sequence.
pub const STOPPING_MESSAGE: &str = "fleet is stopping: send it again to the next run";

/// The `UNAVAILABLE` message for an order that reaches the standby of a redundant pair.
pub const STANDBY_MESSAGE: &str = "fleet is on standby: send it to the active fleet";

/// Why an order is refused in `phase`; `None` while orders are taken.
#[must_use]
pub fn refusal_of(phase: crate::wire::BootPhase) -> Option<&'static str> {
    match phase {
        crate::wire::BootPhase::Standby
        | crate::wire::BootPhase::StandbyIncompatible
        | crate::wire::BootPhase::StandbyManual => Some(STANDBY_MESSAGE),
        crate::wire::BootPhase::AwaitingHandover => Some(STARTING_MESSAGE),
        crate::wire::BootPhase::Stopping => Some(STOPPING_MESSAGE),
        crate::wire::BootPhase::Reclaiming | crate::wire::BootPhase::Serving => None,
    }
}

/// The message code of [`refusal_of`]'s sentence in a `phase` that refuses.
fn refusal_code(phase: crate::wire::BootPhase) -> &'static str {
    match phase {
        crate::wire::BootPhase::Standby
        | crate::wire::BootPhase::StandbyIncompatible
        | crate::wire::BootPhase::StandbyManual => codes::STANDBY,
        crate::wire::BootPhase::Stopping => codes::STOPPING,
        crate::wire::BootPhase::AwaitingHandover
        | crate::wire::BootPhase::Reclaiming
        | crate::wire::BootPhase::Serving => codes::STARTING,
    }
}

/// The message when the ledger cannot take an order, a cancel or a status read:
/// beside `FleetNotReady` on intake, an `UNAVAILABLE` status on the others.
pub const LEDGER_UNAVAILABLE_MESSAGE: &str = "order ledger unavailable";

/// The refusal of an order the ledger cannot take now (ADR-077 ⑦): a reason
/// the upstream acts on rather than a transport error. It keeps the order and
/// sends it again once the fleet is ready.
fn ledger_not_ready() -> SubmitOrderResponse {
    SubmitOrderResponse {
        envelope: None,
        success: false,
        order_id: String::new(),
        error_message: LEDGER_UNAVAILABLE_MESSAGE.to_owned(),
        rejection_reason: ProtoRejectionReason::RejectionFleetNotReady as i32,
    }
}

/// The refusal of an order whose external id the ledger already holds for an
/// order with other content. The held order is untouched.
fn external_id_conflict() -> SubmitOrderResponse {
    SubmitOrderResponse {
        envelope: None,
        success: false,
        order_id: String::new(),
        error_message: EXTERNAL_ID_CONFLICT_MESSAGE.to_owned(),
        rejection_reason: ProtoRejectionReason::RejectionExternalIdConflict as i32,
    }
}

/// The longest `message_id` a request about an order may carry: the ledger keeps
/// them with the order, and a UUID takes 36.
const MAX_MESSAGE_ID: usize = 64;

/// Refuses a `message_id` longer than [`MAX_MESSAGE_ID`], or with a NUL.
fn message_id_fits(message_id: &str) -> Result<(), Status> {
    if message_id.len() > MAX_MESSAGE_ID {
        return Err(Status::invalid_argument("message_id is too long"));
    }
    no_nul("message_id", message_id)
}

/// Why an order with a NUL in it is not taken.
const ORDER_HOLDS_NUL: &str = "the order holds a NUL character, which is no text";

/// Whether a NUL stands anywhere in `order`. The ledger keeps none and would refuse the order
/// each time, and its upstream, told that the ledger is not ready, would send it for good.
fn order_holds_nul(order: &probe_host_interface::HostOrder) -> bool {
    serde_json::to_value(order).is_ok_and(|order| crate::ledger::holds_nul(&order))
}

/// Refuses a `field` with a NUL in it: no order is kept under such a name.
fn no_nul(field: &str, value: &str) -> Result<(), Status> {
    if value.contains('\0') {
        return Err(Status::invalid_argument(format!(
            "{field} holds a NUL character"
        )));
    }
    Ok(())
}

/// The priority an order asks for, normal when it names none.
///
/// A number that names no level is refused: read as the nearest one, a mistaken
/// value would go ahead of every order that meant its own.
fn order_priority(raw: Option<i32>) -> Result<crate::order::OrderPriority, Status> {
    use crate::order::OrderPriority;
    use probe_proto::order::OrderPriority as Wire;

    let Some(raw) = raw else {
        return Ok(OrderPriority::Normal);
    };
    match Wire::try_from(raw) {
        Ok(Wire::Low) => Ok(OrderPriority::Low),
        Ok(Wire::Normal) => Ok(OrderPriority::Normal),
        Ok(Wire::High) => Ok(OrderPriority::High),
        Ok(Wire::Urgent) => Ok(OrderPriority::Urgent),
        Err(_) => Err(Status::invalid_argument(format!(
            "priority {raw} is not one of the four levels"
        ))),
    }
}

/// Map the proto job sequence onto the port's (ADR-037).
///
/// An unspecified kind is refused rather than defaulted: a step whose verb we
/// guessed would move a payload the upstream did not ask us to move.
fn order_steps(
    raw: Vec<probe_proto::order::OrderStep>,
) -> Result<Vec<probe_host_interface::HostOrderStep>, Status> {
    use probe_host_interface::{HostOrderStep, HostStepKind};
    use probe_proto::order::StepKind;

    raw.into_iter()
        .map(|step| {
            if step.target.is_empty() {
                return Err(Status::invalid_argument("steps[].target is required"));
            }
            let kind = match StepKind::try_from(step.kind) {
                Ok(StepKind::StepMove) => HostStepKind::Move,
                Ok(StepKind::StepPick) => HostStepKind::Pick,
                Ok(StepKind::StepDrop) => HostStepKind::Drop,
                Ok(StepKind::StepWorkInstruction) => HostStepKind::WorkInstruction,
                _ => {
                    return Err(Status::invalid_argument(format!(
                        "steps[].kind is unspecified for target {}",
                        step.target
                    )));
                }
            };
            Ok(HostOrderStep::new(kind, step.target))
        })
        .collect()
}

/// Parse the upstream's opaque extra data (ADR-036) — the only place the Fleet
/// touches it, and only far enough to know it is a well-formed object.
///
/// Malformed is `INVALID_ARGUMENT`, not a `RejectionReason`: those judge the
/// world (ADR-034), and this request never became an order.
fn order_extra_json(raw: &str) -> Result<Option<serde_json::Value>, Status> {
    if raw.is_empty() {
        return Ok(None);
    }
    let value: serde_json::Value = serde_json::from_str(raw)
        .map_err(|e| Status::invalid_argument(format!("extra_json is not valid JSON: {e}")))?;
    if !value.is_object() {
        return Err(Status::invalid_argument("extra_json must be a JSON object"));
    }
    Ok(Some(value))
}

/// How many reports may sit between the fan-out task and one gRPC client.
///
/// Small on purpose: filling it stalls that client's sender, which lets the
/// broadcast lag, which the stream already knows how to recover from. Buffering
/// more would only postpone the same recovery while holding older answers.
const STATUS_STREAM_BUFFER: usize = 64;

/// One report on the wire. Shared by `GetOrderStatus` and `StreamOrderStatus`
/// so the two cannot answer the same question differently.
fn proto_status(published: &crate::host_queue::Published) -> ProtoOrderStatus {
    let report = &published.report;
    ProtoOrderStatus {
        seq: published
            .seq
            .and_then(|seq| u64::try_from(seq).ok())
            .unwrap_or(0),
        envelope: None,
        order_id: report.order_id.to_string(),
        external_id: report.external_id.clone(),
        state: proto_order_state(report.state),
        linked_mission_ids: report.mission_ids.iter().map(ToString::to_string).collect(),
        error_message: report.detail.clone().unwrap_or_default(),
        rejection_reason: proto_rejection_reason(report.reason),
        cancel_kind: proto_cancel_kind(report.cancel_kind),
        end_reason: proto_end_reason(report.end_reason),
        payload_location: report
            .payload_location
            .as_ref()
            .map(|at| proto_payload_location(at, report.payload_grounds.as_ref())),
        equipment_failure: report
            .equipment_failure
            .as_ref()
            .map(proto_equipment_failure),
        cancel_refusal: report.cancel_refusal.as_ref().map(proto_cancel_refusal),
        payload_identity: report.payload_identity.as_ref().map(proto_payload_identity),
    }
}

/// Refuses an order whose `field` is empty.
fn require(field: &str, value: &str) -> Result<(), Status> {
    if value.is_empty() {
        return Err(Status::invalid_argument(format!("{field} is required")));
    }
    Ok(())
}

/// How many statuses one ledger read takes while a stream catches up.
const STATUS_REPLAY_PAGE: i64 = 500;

/// One `StreamOrderStatus` subscriber: what it wants and how far it has been sent.
struct StatusFeed {
    tx: tokio::sync::mpsc::Sender<Result<ProtoOrderStatus, Status>>,
    host: crate::host_queue::QueuedHost,
    ledger: Option<crate::ledger::Ledger>,
    system: String,
    /// The upstream id asked about; empty = every order.
    wanted: String,
    /// The highest ledger `seq` this subscriber holds; statuses at or below it
    /// are not sent again.
    sent: i64,
}

impl StatusFeed {
    fn matches(&self, report: &probe_host_interface::OrderStatusReport) -> bool {
        self.wanted.is_empty() || report.external_id == self.wanted
    }

    /// Send one status in `seq` order. `false` once the client hung up, which
    /// ends the stream.
    async fn send(&mut self, published: &crate::host_queue::Published) -> bool {
        if let Some(seq) = published.seq {
            self.sent = self.sent.max(seq);
        }
        self.push(published).await
    }

    /// Send a status without moving [`sent`](Self::sent): a snapshot is the
    /// latest per order, not everything up to its highest `seq` — an order that
    /// left the queue's memory is not in it.
    async fn push(&self, published: &crate::host_queue::Published) -> bool {
        self.tx.send(Ok(proto_status(published))).await.is_ok()
    }

    /// A live status, unless the subscriber already holds it.
    async fn live(&mut self, published: &crate::host_queue::Published) -> bool {
        if !self.matches(&published.report) || published.seq.is_some_and(|seq| seq <= self.sent) {
            return true;
        }
        self.send(published).await
    }

    /// The current status of every matching order. The queue keeps only the
    /// newest finished orders; one asked for by id that finished earlier is
    /// answered from the ledger (ADR-077 ⑧).
    async fn snapshot(&mut self) -> bool {
        let mut found = false;
        for published in self.host.status_snapshot() {
            if self.matches(&published.report) {
                if !self.push(&published).await {
                    return false;
                }
                found = true;
            }
        }
        if let (false, false, Some(ledger)) = (found, self.wanted.is_empty(), &self.ledger) {
            match crate::ledger_restore::status_of(ledger, &self.system, &self.wanted).await {
                Ok(Some(published)) => return self.push(&published).await,
                Ok(None) => {}
                Err(e) => tracing::warn!(
                    "order {} status not read from the ledger for a stream: {e}",
                    self.wanted
                ),
            }
        }
        true
    }

    /// Ends the stream as unavailable: the ledger could not be read, so the
    /// upstream comes back with the cursor it holds.
    async fn unread(&self) {
        let _ = self
            .tx
            .send(Err(Status::unavailable(LEDGER_UNAVAILABLE_MESSAGE)))
            .await;
    }

    /// Every matching status the ledger committed after `after`, in order. A
    /// ledger that cannot be read ends the stream ([`Self::unread`]) rather
    /// than falling back to the snapshot, which would skip what it holds.
    async fn replay(&mut self, after: i64) -> bool {
        let Some(ledger) = self.ledger.clone() else {
            return self.snapshot().await;
        };
        self.sent = self.sent.max(after);
        let wanted = (!self.wanted.is_empty()).then(|| self.wanted.clone());
        loop {
            let page = match crate::ledger_restore::statuses_after(
                &ledger,
                &self.system,
                self.sent,
                wanted.as_deref(),
                STATUS_REPLAY_PAGE,
            )
            .await
            {
                Ok(page) => page,
                Err(e) => {
                    tracing::warn!(
                        "order statuses after {} not read from the ledger: {e}",
                        self.sent
                    );
                    self.unread().await;
                    return false;
                }
            };
            let full = i64::try_from(page.len()).unwrap_or(i64::MAX) >= STATUS_REPLAY_PAGE;
            for published in &page {
                if !self.send(published).await {
                    return false;
                }
            }
            if !full {
                return true;
            }
        }
    }
}

#[tonic::async_trait]
impl OrderService for OrderGrpc {
    async fn submit_order(
        &self,
        request: Request<SubmitOrderRequest>,
    ) -> Result<Response<SubmitOrderResponse>, Status> {
        if let Some(refusal) = self.refusal() {
            return Err(Status::unavailable(refusal));
        }
        let req = request.into_inner();
        // The upstream's own id rides in the envelope's correlation id when it
        // sets one; otherwise we mint one so status can still be looked up.
        let external_id = req
            .envelope
            .as_ref()
            .map(|e| e.correlation_id.clone())
            .filter(|id| !id.is_empty())
            .unwrap_or_else(|| Uuid::new_v4().to_string());

        // **The kind decides which fields are required.** A move-only order (an
        // upstream pre-positioning move) has no source or payload type, so requiring
        // all three for every kind would refuse it.
        let intent = match req.kind() {
            ProtoOrderKind::Move => {
                require("dest_zone_id", &req.dest_zone_id)?;
                probe_host_interface::OrderIntent::Move {
                    destination: req.dest_zone_id,
                    // Set below with every other kind's pin.
                    robot: None,
                }
            }
            // proto3 delivers an unknown value as the default (transport). Transport
            // requires the most fields, so falling back to it is the safe direction.
            ProtoOrderKind::Transport => {
                require("source_zone_id", &req.source_zone_id)?;
                require("dest_zone_id", &req.dest_zone_id)?;
                require("payload_type", &req.payload_type)?;
                probe_host_interface::OrderIntent::Transport {
                    origin: req.source_zone_id,
                    destination: req.dest_zone_id,
                    payload_type: req.payload_type,
                }
            }
            // Job template: no steps here. At intake (`intake_orders`) the fleet expands
            // the template it received through `InitFleet` with `template_bindings`, which
            // may be empty for a slotless one.
            ProtoOrderKind::JobTemplate => {
                require("template_id", &req.template_id)?;
                probe_host_interface::OrderIntent::JobTemplate {
                    template_id: req.template_id,
                    bindings: req.template_bindings.into_iter().collect(),
                }
            }
            // A software update is a person's decision (ADR-048): it enters through the
            // console's `POST /orders`, which checks the Administrator rung. A service
            // certificate proves which system called, not that anyone decided.
            ProtoOrderKind::SoftwareUpdate => {
                return Err(Status::permission_denied(
                    "a software update order is placed from the console by an Administrator, \
                     not through the order service",
                ));
            }
        };

        // Usually empty: the fleet decides who goes. A pin is for work only one robot
        // can do, such as unloading the payload it carries (ADR-035 Amendment 2).
        let robot = Some(req.robot).filter(|serial| !serial.is_empty());
        let payload_id = probe_fleet_interface::payload_identifier(&req.payload_id)
            .map_err(Status::invalid_argument)?;
        let mut order = probe_host_interface::HostOrder::from_intent(external_id.clone(), intent)
            .with_priority(order_priority(req.priority)?)
            .pinned_to(robot)
            .with_payload_id(payload_id.map(str::to_owned));
        order.extra_json = order_extra_json(&req.extra_json)?;
        order.steps = order_steps(req.steps)?;
        if order_holds_nul(&order) {
            return Err(Status::invalid_argument(ORDER_HOLDS_NUL));
        }

        // Written before accepted (ADR-077): an order the fleet said yes to is in
        // the ledger, and one it could not write is the upstream's to resend.
        match self.intake.current() {
            crate::ledger::Intake::Unavailable | crate::ledger::Intake::Connecting(_) => {
                return Ok(Response::new(ledger_not_ready()));
            }
            crate::ledger::Intake::Volatile => self.host.submit(order),
            // Refused at once rather than after the acquire timeout on every order.
            crate::ledger::Intake::Ledger(ledger) if ledger.health().is_down() => {
                return Ok(Response::new(ledger_not_ready()));
            }
            crate::ledger::Intake::Ledger(ledger) => {
                let system = probe_host_interface::HostInterfacePort::system(&self.host);
                let order = order.with_order_id(Uuid::new_v4());
                let admission = match ledger
                    .record_order(
                        &order,
                        &crate::ledger::snake_name(&system),
                        &crate::ledger::snake_name(&crate::order::OrderSource::from(system)),
                        None,
                    )
                    .await
                {
                    Ok(admission) => admission,
                    Err(e) => {
                        tracing::warn!("order {external_id} not written to the ledger: {e}");
                        return Ok(Response::new(ledger_not_ready()));
                    }
                };
                match admission {
                    Admission::Recorded(_) => self.host.submit(order),
                    Admission::Resubmitted {
                        order_id,
                        open: true,
                    } => self.host.submit_again(order, order_id),
                    Admission::Resubmitted { open: false, .. } => {}
                    Admission::Conflict => return Ok(Response::new(external_id_conflict())),
                }
            }
        }

        Ok(Response::new(SubmitOrderResponse {
            envelope: None,
            success: true,
            // The upstream's own id: status reports and `GetOrderStatus` are keyed
            // on it, and the upstream journals its orders under it.
            order_id: external_id,
            error_message: String::new(),
            rejection_reason: ProtoRejectionReason::RejectionUnspecified as i32,
        }))
    }

    /// The latest status reported since this process started, else what the
    /// ledger holds, so an order finished before a restart still answers.
    /// `UNAVAILABLE` while a configured ledger is not reached yet: the answer
    /// may be there.
    async fn get_order_status(
        &self,
        request: Request<GetOrderStatusRequest>,
    ) -> Result<Response<ProtoOrderStatus>, Status> {
        let req = request.into_inner();
        if let Some(published) = self.host.published_of(&req.order_id) {
            return Ok(Response::new(proto_status(&published)));
        }
        let not_found = || Status::not_found(format!("no status for order {}", req.order_id));
        let ledger = match self.intake.current() {
            crate::ledger::Intake::Ledger(ledger) => ledger,
            crate::ledger::Intake::Unavailable
                if matches!(self.intake, crate::ledger::Intake::Connecting(_)) =>
            {
                return Err(Status::unavailable(LEDGER_UNAVAILABLE_MESSAGE));
            }
            _ => return Err(not_found()),
        };
        let system = probe_host_interface::HostInterfacePort::system(&self.host);
        let published = crate::ledger_restore::status_of(
            &ledger,
            &crate::ledger::snake_name(&system),
            &req.order_id,
        )
        .await
        .map_err(|e| {
            tracing::warn!(
                "order {} status not read from the ledger: {e}",
                req.order_id
            );
            Status::unavailable(LEDGER_UNAVAILABLE_MESSAGE)
        })?
        .ok_or_else(not_found)?;
        Ok(Response::new(proto_status(&published)))
    }

    type StreamOrderStatusStream = std::pin::Pin<
        Box<dyn futures_util::Stream<Item = Result<ProtoOrderStatus, Status>> + Send>,
    >;

    /// Push status instead of making the upstream poll `GetOrderStatus`.
    ///
    /// An empty `order_id` means every order. Without a cursor the stream opens
    /// with the current status of each matching order and then stays live —
    /// without that opening snapshot, a client subscribing to an order that
    /// already finished would wait forever for a change that will never come.
    /// With a cursor (`after_seq`) the ledger replays every status committed
    /// after it instead, so nothing reported between two subscriptions is
    /// missed (ADR-077).
    async fn stream_order_status(
        &self,
        request: Request<StreamOrderStatusRequest>,
    ) -> Result<Response<Self::StreamOrderStatusStream>, Status> {
        let req = request.into_inner();
        let after = i64::try_from(req.after_seq).unwrap_or(i64::MAX);
        let host = self.host.clone();
        // Subscribe *before* reading the snapshot or the ledger. A report landing
        // between the two is then seen twice and sent once (its `seq`), or twice
        // without a ledger, which costs nothing — the latest state is the whole
        // answer for an order. The other order would drop it outright.
        let mut updates = host.subscribe_status();
        let (tx, rx) = tokio::sync::mpsc::channel(STATUS_STREAM_BUFFER);
        // A cursor is resumed from the ledger or not at all: a snapshot in its
        // place would skip what the ledger holds after it, and the upstream,
        // keeping the higher `seq` it then gets, would never ask for it again.
        let ledger = match self.intake.current() {
            crate::ledger::Intake::Ledger(ledger) => Some(ledger),
            crate::ledger::Intake::Unavailable if after > 0 => {
                return Err(Status::unavailable(LEDGER_UNAVAILABLE_MESSAGE));
            }
            _ => None,
        };
        let intake = self.intake.clone();

        tokio::spawn(async move {
            let system =
                crate::ledger::snake_name(&probe_host_interface::HostInterfacePort::system(&host));
            let mut feed = StatusFeed {
                tx,
                host,
                ledger,
                system,
                wanted: req.order_id,
                sent: 0,
            };
            let resume = match (&feed.ledger, after) {
                (Some(ledger), after) if after > 0 => {
                    match crate::ledger_restore::resumable(ledger, after).await {
                        Ok(resumable) => resumable,
                        Err(e) => {
                            tracing::warn!("order status cursor {after} not checked: {e}");
                            feed.unread().await;
                            return;
                        }
                    }
                }
                _ => false,
            };
            let opened = if resume {
                let opened = feed.replay(after).await;
                tracing::info!(
                    after,
                    up_to = feed.sent,
                    "order status stream resumed from the ledger"
                );
                opened
            } else {
                if after > 0 {
                    tracing::info!(
                        after,
                        "order status cursor not resumable: opening with the snapshot"
                    );
                }
                feed.snapshot().await
            };
            if !opened {
                return;
            }
            loop {
                match updates.recv().await {
                    Ok(published) => {
                        if !feed.live(&published).await {
                            return;
                        }
                    }
                    // Recoverable, so recover rather than admit a gap: the ledger
                    // replays what was missed, and without one the latest report
                    // per order is the whole truth about it. Skipping quietly
                    // would make the upstream's reconciliation view undercount.
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(missed)) => {
                        tracing::warn!("order status subscriber lagged by {missed}; catching up");
                        // A stream opened while the ledger was still being
                        // reached replays from it once it is.
                        if feed.ledger.is_none()
                            && let crate::ledger::Intake::Ledger(ledger) = intake.current()
                        {
                            feed.ledger = Some(ledger);
                        }
                        let caught_up = if feed.ledger.is_some() && feed.sent > 0 {
                            feed.replay(feed.sent).await
                        } else {
                            feed.snapshot().await
                        };
                        if !caught_up {
                            return;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                }
            }
        });

        let mut response: Response<Self::StreamOrderStatusStream> = Response::new(Box::pin(
            futures_util::stream::unfold(rx, |mut rx| async move {
                rx.recv().await.map(|item| (item, rx))
            }),
        ));
        // Stamp this process's identity so a reconnecting upstream can tell a
        // restart from a mere stream drop. A header rather than a message: it must
        // reach the upstream even when the opening snapshot is empty.
        if let Ok(value) = self.fleet_epoch.parse() {
            response.metadata_mut().insert("fleet-epoch", value);
        }
        Ok(response)
    }

    async fn cancel_order(
        &self,
        request: Request<CancelOrderRequest>,
    ) -> Result<Response<CancelOrderResponse>, Status> {
        let req = request.into_inner();
        if req.external_id.is_empty() {
            return Err(Status::invalid_argument("external_id is required"));
        }
        no_nul("external_id", &req.external_id)?;
        // Queued, not judged: whether that order is still cancellable is
        // decided by the tick that acts on it, and answered through the status
        // report. Judging here would read a world one tick stale (ADR-034).
        // Written before acknowledged, like an order (ADR-077). An order is
        // written before it is acknowledged too, so one the ledger has no
        // unfinished row for is not on its way into the core either: queuing
        // its withdrawal would only leave it waiting there for nothing.
        // A resend after a lost answer carries the first request's message id:
        // it is handed in again only while no tick has carried the first out,
        // and once per run, as a second withdrawal ends a hold the first one
        // put on the order.
        let message_id = req.envelope.as_ref().map_or("", |e| e.message_id.as_str());
        message_id_fits(message_id)?;
        let open = match self.intake.current() {
            crate::ledger::Intake::Unavailable | crate::ledger::Intake::Connecting(_) => {
                return Err(Status::unavailable(LEDGER_UNAVAILABLE_MESSAGE));
            }
            crate::ledger::Intake::Volatile => true,
            crate::ledger::Intake::Ledger(ledger) => {
                let system = probe_host_interface::HostInterfacePort::system(&self.host);
                let withdrawal = ledger
                    .record_withdrawal(
                        &crate::ledger::snake_name(&system),
                        &req.external_id,
                        message_id,
                    )
                    .await
                    .map_err(|e| {
                        tracing::warn!(
                            "withdrawal of {} not written to the ledger: {e}",
                            req.external_id
                        );
                        Status::unavailable(LEDGER_UNAVAILABLE_MESSAGE)
                    })?;
                matches!(
                    withdrawal,
                    crate::ledger::Withdrawal::Recorded
                        | crate::ledger::Withdrawal::Repeated { pending: true }
                )
            }
        };
        if open {
            self.host.cancel_request(&req.external_id, message_id);
        }
        Ok(Response::new(CancelOrderResponse {
            envelope: None,
            accepted: true,
        }))
    }

    async fn change_order_priority(
        &self,
        request: Request<ChangeOrderPriorityRequest>,
    ) -> Result<Response<ChangeOrderPriorityResponse>, Status> {
        use crate::fleet_core::PriorityRefusal as Refusal;

        let req = request.into_inner();
        if req.external_id.is_empty() {
            return Err(Status::invalid_argument("external_id is required"));
        }
        if req.priority.is_none() {
            return Err(Status::invalid_argument("priority is required"));
        }
        let to = order_priority(req.priority)?;
        let (mut asked, record) = self.ask_change(&req.external_id, req.envelope)?;
        let (reply, verdict) = oneshot::channel();
        let command = ServerCommand::ChangePriority {
            order: asked.key.clone(),
            to,
            by: crate::order::PrioritySetBy::Upstream,
            request: asked.request.take(),
            record,
            reply,
        };
        let refusal = match self.verdict_of(command, verdict).await? {
            Ok(change) => {
                asked.written(change.order).await?;
                None
            }
            Err(Refusal::Unknown) => Some(asked.not_under_way(true).await?.into()),
            Err(Refusal::Ended) => Some(asked.not_under_way(false).await?.into()),
            Err(Refusal::NotTakenIn) => Some(PriorityRefusal::NotTakenIn),
            Err(Refusal::Assigned) => Some(PriorityRefusal::Assigned),
        };
        Ok(Response::new(ChangeOrderPriorityResponse {
            envelope: None,
            accepted: refusal.is_none(),
            refusal: refusal.unwrap_or_default() as i32,
        }))
    }

    async fn change_order_destination(
        &self,
        request: Request<ChangeOrderDestinationRequest>,
    ) -> Result<Response<ChangeOrderDestinationResponse>, Status> {
        use crate::fleet_core::DestinationRefusal as Refusal;

        let req = request.into_inner();
        require("external_id", &req.external_id)?;
        require("destination", &req.destination)?;
        let (mut asked, record) = self.ask_change(&req.external_id, req.envelope)?;
        let (reply, verdict) = oneshot::channel();
        let command = ServerCommand::ChangeDestination {
            order: asked.key.clone(),
            to: req.destination,
            request: asked.request.take(),
            record,
            reply,
        };
        let refusal = match self.verdict_of(command, verdict).await? {
            Ok(change) => {
                asked.written(change.order).await?;
                None
            }
            Err(Refusal::Unknown) => Some(asked.not_under_way(true).await?.into()),
            Err(Refusal::Ended) => Some(asked.not_under_way(false).await?.into()),
            Err(Refusal::Ending) => Some(DestinationRefusal::Ended),
            Err(Refusal::NotTakenIn) => Some(DestinationRefusal::NotTakenIn),
            Err(Refusal::Unavailable) => Some(DestinationRefusal::Unavailable),
            Err(Refusal::NoRoute) => Some(DestinationRefusal::NoRoute),
            Err(Refusal::HandoverStarted) => Some(DestinationRefusal::HandoverStarted),
            Err(Refusal::NotConfirmedAboard) => Some(DestinationRefusal::NotConfirmedAboard),
            Err(Refusal::NotOneDrop) => Some(DestinationRefusal::NotOneDrop),
        };
        Ok(Response::new(ChangeOrderDestinationResponse {
            envelope: None,
            accepted: refusal.is_none(),
            refusal: refusal.unwrap_or_default() as i32,
        }))
    }
}

/// A change of one of its orders the upstream asked for, on its way to a verdict.
struct AskedChange {
    key: crate::fleet_core::OrderKey,
    external_id: String,
    /// The request's message id, if it has one.
    request: Option<String>,
    /// The upstream as the ledger names it.
    system: String,
    ledger: Option<crate::ledger::Ledger>,
    /// The order waits for a tick to take it in.
    on_its_way: bool,
    /// Hears once the change is written.
    recorded: Option<oneshot::Receiver<()>>,
}

/// Why an order the upstream names is not under way.
enum NotUnderWay {
    Unknown,
    NotTakenIn,
    Ended,
}

impl From<NotUnderWay> for PriorityRefusal {
    fn from(why: NotUnderWay) -> Self {
        match why {
            NotUnderWay::Unknown => Self::UnknownOrder,
            NotUnderWay::NotTakenIn => Self::NotTakenIn,
            NotUnderWay::Ended => Self::Ended,
        }
    }
}

impl From<NotUnderWay> for DestinationRefusal {
    fn from(why: NotUnderWay) -> Self {
        match why {
            NotUnderWay::Unknown => Self::UnknownOrder,
            NotUnderWay::NotTakenIn => Self::NotTakenIn,
            NotUnderWay::Ended => Self::Ended,
        }
    }
}

impl AskedChange {
    /// Waits until the change of `order` is written: like an order, it is acknowledged only
    /// then. The core has it all the same, though no robot turns or is sent by it before, and
    /// the same request again waits for it.
    async fn written(self, order: Uuid) -> Result<(), Status> {
        if recorded_status(self.recorded, order).await == StatusCode::OK {
            Ok(())
        } else {
            Err(Status::unavailable(LEDGER_UNAVAILABLE_MESSAGE))
        }
    }

    /// Why the core has no such order under way, which it never held where `unknown` says so.
    /// The core forgets an order that ended, the ledger does not; and a refused order's id may
    /// name a newer one still on its way in.
    async fn not_under_way(&self, unknown: bool) -> Result<NotUnderWay, Status> {
        let open = match &self.ledger {
            Some(ledger) => ledger
                .order_is_open(&self.system, &self.key)
                .await
                .map_err(|e| {
                    tracing::warn!("order {} not looked up: {e}", self.external_id);
                    Status::unavailable(LEDGER_UNAVAILABLE_MESSAGE)
                })?,
            None => self.on_its_way.then_some(true),
        };
        Ok(match open {
            Some(true) => NotUnderWay::NotTakenIn,
            None if unknown => NotUnderWay::Unknown,
            Some(false) | None => NotUnderWay::Ended,
        })
    }
}

impl OrderGrpc {
    /// Reads what the upstream asks to change its order `external_id` with, and what records
    /// the change where this fleet keeps a ledger.
    fn ask_change(
        &self,
        external_id: &str,
        envelope: Option<probe_proto::common::MessageEnvelope>,
    ) -> Result<(AskedChange, Option<ActRecord>), Status> {
        let request = envelope
            .map(|envelope| envelope.message_id)
            .filter(|id| !id.is_empty());
        message_id_fits(request.as_deref().unwrap_or_default())?;
        no_nul("external_id", external_id)?;
        let ledger = match self.intake.current() {
            crate::ledger::Intake::Unavailable | crate::ledger::Intake::Connecting(_) => {
                return Err(Status::unavailable(LEDGER_UNAVAILABLE_MESSAGE));
            }
            crate::ledger::Intake::Volatile => None,
            // Refused at once, as an order is: the core would take a change that nothing keeps.
            crate::ledger::Intake::Ledger(ledger) if ledger.health().is_down() => {
                return Err(Status::unavailable(LEDGER_UNAVAILABLE_MESSAGE));
            }
            crate::ledger::Intake::Ledger(ledger) => Some(ledger),
        };
        let system = probe_host_interface::HostInterfacePort::system(&self.host);
        let (record, recorded) = if ledger.is_some() {
            let (done, recorded) = oneshot::channel();
            (Some(ActRecord { actor: None, done }), Some(recorded))
        } else {
            (None, None)
        };
        let asked = AskedChange {
            key: crate::fleet_core::OrderKey::External {
                source: crate::order::OrderSource::from(system),
                external_id: external_id.to_owned(),
            },
            external_id: external_id.to_owned(),
            request,
            system: crate::ledger::snake_name(&system),
            ledger,
            on_its_way: self.host.is_pending(external_id),
            recorded,
        };
        Ok((asked, record))
    }

    /// Hands `command` to the tick loop and waits for its `verdict`.
    async fn verdict_of<T>(
        &self,
        command: ServerCommand,
        verdict: oneshot::Receiver<T>,
    ) -> Result<T, Status> {
        let not_answering = || Status::unavailable("the fleet loop is not answering");
        let commands = self.commands.as_ref().ok_or_else(not_answering)?;
        commands.send(command).await.map_err(|_| not_answering())?;
        verdict.await.map_err(|_| not_answering())
    }
}

/// Map a reported order state onto the proto enum.
fn proto_order_state(state: probe_host_interface::HostOrderState) -> i32 {
    use probe_host_interface::HostOrderState as S;
    let s = match state {
        S::Received => ProtoOrderState::OrderReceived,
        S::Processing => ProtoOrderState::OrderProcessing,
        S::Completed => ProtoOrderState::OrderCompleted,
        S::PartiallyCompleted => ProtoOrderState::OrderPartiallyCompleted,
        S::Rejected => ProtoOrderState::OrderRejected,
        S::Cancelled => ProtoOrderState::OrderCancelled,
        // Explicit rather than folded into the catch-all below: the upstream
        // counts deadline-exceeded apart from failed, so it must not read as
        // `OrderFailed`.
        S::DeadlineExceeded => ProtoOrderState::OrderDeadlineExceeded,
        S::Exception => ProtoOrderState::OrderException,
        // `HostOrderState` is `#[non_exhaustive]`: a state this build does not
        // know must not silently read as success.
        _ => ProtoOrderState::OrderFailed,
    };
    s as i32
}

/// Map a refusal reason onto the proto enum. `None` becomes `UNSPECIFIED`,
/// which is what a non-refusal carries.
fn proto_rejection_reason(reason: Option<probe_host_interface::HostRejectionReason>) -> i32 {
    use probe_host_interface::HostRejectionReason as R;
    let r = match reason {
        Some(R::FleetNotReady) => ProtoRejectionReason::RejectionFleetNotReady,
        Some(R::ExternalIdConflict) => ProtoRejectionReason::RejectionExternalIdConflict,
        Some(R::QueueOverflow) => ProtoRejectionReason::RejectionQueueOverflow,
        Some(R::DestinationUnavailable) => ProtoRejectionReason::RejectionDestinationUnavailable,
        Some(R::NoRoute) => ProtoRejectionReason::RejectionNoRoute,
        Some(R::NoCapableRobot) => ProtoRejectionReason::RejectionNoCapableRobot,
        Some(R::PositionUnknown) => ProtoRejectionReason::RejectionPositionUnknown,
        Some(R::UnknownJobTemplate) => ProtoRejectionReason::RejectionUnknownJobTemplate,
        Some(R::UnboundTemplateBinding) => ProtoRejectionReason::RejectionUnboundTemplateBinding,
        Some(R::UnknownRobot) => ProtoRejectionReason::RejectionUnknownRobot,
        Some(R::NoServicePoint) => ProtoRejectionReason::RejectionNoServicePoint,
        Some(R::PortDirectionMismatch) => ProtoRejectionReason::RejectionPortDirectionMismatch,
        Some(R::DropWithoutRobot) => ProtoRejectionReason::RejectionDropWithoutRobot,
        Some(R::MoveIntoDock) => ProtoRejectionReason::RejectionMoveIntoDock,
        Some(R::UnknownPayloadType) => ProtoRejectionReason::RejectionUnknownPayloadType,
        _ => ProtoRejectionReason::RejectionUnspecified,
    };
    r as i32
}

/// Map a cancellation kind onto the proto enum.
fn proto_cancel_kind(kind: Option<probe_host_interface::HostCancelKind>) -> i32 {
    use probe_host_interface::HostCancelKind as K;
    let k = match kind {
        Some(K::BeforeStart) => ProtoCancelKind::CancelBeforeStart,
        Some(K::InFlight) => ProtoCancelKind::CancelInFlight,
        _ => ProtoCancelKind::Unspecified,
    };
    k as i32
}

/// Map the refusal of a withdrawal onto the proto message.
fn proto_cancel_refusal(
    refusal: &probe_host_interface::HostCancelRefusal,
) -> probe_proto::order::CancelRefusal {
    use probe_host_interface::HostCancelRefusalReason as R;
    use probe_proto::order::CancelRefusalReason as P;
    let reason = match refusal.reason {
        R::PayloadAboard => P::CancelRefusalPayloadAboard,
        R::PayloadMayBeAboard => P::CancelRefusalPayloadMayBeAboard,
        _ => P::CancelRefusalUnspecified,
    };
    probe_proto::order::CancelRefusal {
        message_id: refusal.message_id.clone().unwrap_or_default(),
        reason: reason as i32,
    }
}

/// Map why an order ended onto the proto enum.
fn proto_end_reason(reason: Option<probe_host_interface::HostEndReason>) -> i32 {
    use probe_host_interface::HostEndReason as R;
    let r = match reason {
        Some(R::UpstreamCancel) => ProtoEndReason::UpstreamCancel,
        Some(R::DeadlineExceeded) => ProtoEndReason::DeadlineExceeded,
        Some(R::OperatorCancel) => ProtoEndReason::OperatorCancel,
        Some(R::TaskFailed) => ProtoEndReason::TaskFailed,
        Some(R::EmergencyStop) => ProtoEndReason::EmergencyStop,
        Some(R::CircuitBreaker) => ProtoEndReason::CircuitBreaker,
        Some(R::RestoredUnclaimed) => ProtoEndReason::RestoredUnclaimed,
        Some(R::SolutionStop) => ProtoEndReason::SolutionStop,
        Some(R::WorldSwap) => ProtoEndReason::WorldSwap,
        Some(R::SettledByPerson) => ProtoEndReason::SettledByPerson,
        Some(R::RestartSuspect) => ProtoEndReason::RestartSuspect,
        Some(R::UnreadableRecord) => ProtoEndReason::UnreadableRecord,
        Some(R::PayloadMismatch) => ProtoEndReason::PayloadMismatch,
        _ => ProtoEndReason::Unspecified,
    };
    r as i32
}

/// Map which payload an order names and which was read onto the proto message.
fn proto_payload_identity(
    identity: &probe_host_interface::HostPayloadIdentity,
) -> probe_proto::order::PayloadIdentity {
    use probe_host_interface::HostIdentityState as S;
    use probe_proto::order::PayloadIdentityState as P;
    let state = match identity.state {
        Some(S::NotScanned) => P::PayloadIdentityNotScanned,
        Some(S::Match) => P::PayloadIdentityMatch,
        Some(S::Mismatch) => P::PayloadIdentityMismatch,
        Some(S::Unreadable) => P::PayloadIdentityUnreadable,
        Some(S::PersonConfirmed) => P::PayloadIdentityPersonConfirmed,
        _ => P::PayloadIdentityUnspecified,
    };
    probe_proto::order::PayloadIdentity {
        expected: identity.expected.clone().unwrap_or_default(),
        scanned: identity.scanned.clone().unwrap_or_default(),
        state: state as i32,
    }
}

/// Map where a payload is onto the proto message.
fn proto_payload_location(
    location: &probe_host_interface::HostPayloadLocation,
    grounds: Option<&probe_host_interface::HostPayloadGrounds>,
) -> probe_proto::order::PayloadLocation {
    use probe_host_interface::HostPayloadEvidence as E;
    use probe_host_interface::HostPayloadLocation as L;
    use probe_proto::order::PayloadEvidence as PE;
    use probe_proto::order::PayloadPlace as P;
    let evidence = match grounds.and_then(|g| g.evidence) {
        Some(E::RobotSensor) => PE::RobotSensor,
        Some(E::EquipmentSensor) => PE::EquipmentSensor,
        Some(E::Handshake) => PE::Handshake,
        Some(E::Person) => PE::Person,
        Some(E::Progress) => PE::Progress,
        Some(E::PortSensor) => PE::PortSensor,
        _ => PE::Unspecified,
    };
    let (kind, target, robot_id, place) = match location {
        L::Origin { target } => (P::Origin, target.clone(), None, None),
        L::OnRobot { robot_id } => (P::OnRobot, None, Some(robot_id.to_string()), None),
        L::Destination { target } => (P::Destination, target.clone(), None, None),
        L::Named { place } => (P::Named, None, None, Some(place.clone())),
        _ => (P::Unknown, None, None, None),
    };
    probe_proto::order::PayloadLocation {
        kind: kind as i32,
        target: target.unwrap_or_default(),
        robot_id: robot_id.unwrap_or_default(),
        place: place.unwrap_or_default(),
        node_id: grounds.and_then(|g| g.node_id.clone()).unwrap_or_default(),
        evidence: evidence as i32,
        known_at_ms: grounds
            .and_then(|g| g.known_at_ms)
            .and_then(|ms| i64::try_from(ms).ok())
            .unwrap_or(0),
    }
}

/// Map the failed equipment handshake an order ended on onto the proto message.
fn proto_equipment_failure(
    failure: &probe_host_interface::HostEquipmentFailure,
) -> probe_proto::order::EquipmentFailure {
    use probe_host_interface::{HostHandshakeCause as C, HostTransferPhase as T};
    use probe_proto::order::{HandshakeCause as PC, TransferPhase as PT};
    let phase = match failure.phase {
        T::Before => PT::Before,
        T::During => PT::During,
        T::After => PT::After,
        _ => PT::Unspecified,
    };
    let cause = match failure.cause {
        Some(C::NoSignal) => PC::NoSignal,
        Some(C::EquipmentDelay) => PC::EquipmentDelay,
        Some(C::PoseTolerance) => PC::PoseTolerance,
        Some(C::Interlock) => PC::Interlock,
        Some(C::RobotAction) => PC::RobotAction,
        Some(C::DirectionMismatch) => PC::DirectionMismatch,
        Some(C::LiftHeight) => PC::LiftHeight,
        Some(C::PayloadAbsent) => PC::PayloadAbsent,
        Some(C::PlaceOccupied) => PC::PlaceOccupied,
        Some(C::LoadMismatch) => PC::LoadMismatch,
        _ => PC::Unspecified,
    };
    probe_proto::order::EquipmentFailure {
        port: failure.port.clone().unwrap_or_default(),
        phase: phase as i32,
        cause: cause as i32,
    }
}

/// Robot channels a roster opens at once. Opening one may block on the network,
/// so each runs on the blocking pool; the bound keeps a roster of hundreds from
/// taking that pool from everything else that runs on it.
const CONNECT_CONCURRENCY: usize = 16;

/// gRPC `FleetService` backed by the command channel.
pub struct FleetGrpc {
    commands: mpsc::Sender<ServerCommand>,
    connector: Option<RobotConnector>,
    /// Held from reading the unconnected channels to registering what opened,
    /// so overlapping rosters never open one robot's channel twice.
    connecting: tokio::sync::Mutex<()>,
    /// Where `ListRobotCounters` and `ListPayloadMoves` read: the order ledger.
    /// [`Intake::Unavailable`](crate::ledger::Intake::Unavailable) until
    /// [`FleetGrpc::with_counters`] attaches one.
    counters: crate::ledger::Intake,
    /// The last `SyncFleetRequest.snapshot_order` applied, by owner and scope.
    /// Lost with the process: the first snapshot after a restart applies, and
    /// the sender's orders only rise.
    snapshot_orders: tokio::sync::Mutex<std::collections::HashMap<(String, &'static str), u64>>,
}

impl FleetGrpc {
    /// Wrap a command sender as a tonic service.
    #[allow(
        clippy::must_use_candidate,
        reason = "FleetServiceServer is already #[must_use]; adding it here triggers double_must_use"
    )]
    pub fn server(
        commands: mpsc::Sender<ServerCommand>,
        connector: Option<RobotConnector>,
        counters: crate::ledger::Intake,
    ) -> FleetServiceServer<Self> {
        FleetServiceServer::new(Self::new(commands, connector).with_counters(counters))
            .max_decoding_message_size(probe_proto::fleet::MAX_MESSAGE_BYTES)
    }

    /// The service without a ledger: `ListRobotCounters` and `ListPayloadMoves` answer
    /// `UNAVAILABLE` until [`FleetGrpc::with_counters`] attaches one.
    #[must_use]
    pub fn new(commands: mpsc::Sender<ServerCommand>, connector: Option<RobotConnector>) -> Self {
        Self {
            commands,
            connector,
            connecting: tokio::sync::Mutex::new(()),
            counters: crate::ledger::Intake::Unavailable,
            snapshot_orders: tokio::sync::Mutex::new(std::collections::HashMap::new()),
        }
    }

    /// Applies one `SyncFleet` snapshot of `fleet_id`, its order already
    /// checked by the caller, through the scope's apply path.
    async fn apply_snapshot(
        &self,
        scope: &SessionScope,
        fleet_id: String,
        snapshot_hash: String,
        snapshot: ProtoSnapshot,
    ) -> Result<Response<SyncFleetResponse>, Status> {
        match snapshot {
            ProtoSnapshot::Robots(roster) => {
                let hash = (!snapshot_hash.is_empty()).then_some(snapshot_hash);
                let outcome = self
                    .sync_robots(
                        scope,
                        fleet_id.clone(),
                        roster_from_configs(roster.robots)?,
                        hash,
                    )
                    .await?;
                let connected = self.connect_declared_channels().await?;

                tracing::info!(
                    fleet = %fleet_id,
                    applied = outcome.applied,
                    added = outcome.added,
                    updated = outcome.updated,
                    removed = outcome.removed,
                    reached = outcome.reached + connected,
                    deferred = outcome.deferred,
                    "SyncFleet robots"
                );
                Ok(Response::new(SyncFleetResponse {
                    envelope: None,
                    applied: outcome.applied,
                    added: u32::try_from(outcome.added).unwrap_or(u32::MAX),
                    updated: u32::try_from(outcome.updated).unwrap_or(u32::MAX),
                    removed: u32::try_from(outcome.removed).unwrap_or(u32::MAX),
                    deferred: u32::try_from(outcome.deferred).unwrap_or(u32::MAX),
                    error_message: String::new(),
                }))
            }
            // The live layer (ADR-068). No `deferred` by design: an override exists to
            // take effect at once, and it cannot recall an order already published. The
            // hash is not read either — the set is small enough that comparing it is the
            // cheap check, and an unchanged set reports `applied = false`.
            ProtoSnapshot::Overrides(set) => self.sync_override_set(scope, &fleet_id, &set).await,
            // The same sets `InitFleet` delivers, through the same apply path. Like
            // the live layer they are compared here rather than hashed by the caller,
            // and an admitted order keeps what it was admitted with, so nothing is
            // deferred. Only `applied` is answered: the counts are the roster's.
            ProtoSnapshot::JobTemplates(set) => {
                let templates = templates_from_configs(set.templates)?;
                let held = templates.len();
                let changed = self.sync_templates(scope, templates).await?;
                tracing::info!(fleet = %fleet_id, held, changed, "SyncFleet job templates");
                Ok(Response::new(set_applied(changed)))
            }
            ProtoSnapshot::PayloadCatalog(catalog) => {
                let catalog = catalog_from_wire(catalog)?;
                let held = catalog.len();
                let changed = self
                    .sync_payload_catalog(scope, fleet_id.clone(), catalog)
                    .await?;
                tracing::info!(fleet = %fleet_id, held, changed, "SyncFleet payload catalog");
                Ok(Response::new(set_applied(changed)))
            }
        }
    }

    /// Reads the robots' counters from `intake`'s ledger: rows while it holds
    /// one, none for [`Intake::Volatile`](crate::ledger::Intake::Volatile), and
    /// `UNAVAILABLE` while there is none yet. See ADR-091.
    #[must_use]
    pub fn with_counters(mut self, intake: crate::ledger::Intake) -> Self {
        self.counters = intake;
        self
    }

    /// Send the command `make` builds to the tick task and wait for its reply.
    /// The tick applies it only if `scope`'s session admits it, and a refusal is
    /// answered `FAILED_PRECONDITION` with its token.
    async fn call<T>(
        &self,
        scope: &SessionScope,
        make: impl FnOnce(oneshot::Sender<T>) -> ServerCommand,
    ) -> Result<T, Status> {
        let gone = || Status::unavailable("fleet loop is not running");
        let (tx, rx) = oneshot::channel();
        let (refused_tx, refused_rx) = oneshot::channel();
        let command = ServerCommand::InSession {
            session: scope.id,
            owner: scope.owner.clone(),
            gate: scope.gate,
            command: Box::new(make(tx)),
            refused: refused_tx,
        };
        self.commands.send(command).await.map_err(|_| gone())?;
        match rx.await {
            Ok(reply) => Ok(reply),
            Err(_) => Err(refused_rx
                .await
                .map_or_else(|_| gone(), Status::failed_precondition)),
        }
    }

    /// Send the command `make` builds to the tick task and wait for its reply,
    /// outside any session: only opening one is.
    async fn call_outside_session<T>(
        &self,
        make: impl FnOnce(oneshot::Sender<T>) -> ServerCommand,
    ) -> Result<T, Status> {
        let gone = || Status::unavailable("fleet loop is not running");
        let (tx, rx) = oneshot::channel();
        self.commands.send(make(tx)).await.map_err(|_| gone())?;
        rx.await.map_err(|_| gone())
    }

    /// The one path a roster takes into the fleet, whichever RPC carried it
    /// (ADR-039) — split them and the first snapshot quietly stops matching
    /// every later one.
    async fn sync_robots(
        &self,
        scope: &SessionScope,
        owner: String,
        roster: Vec<crate::runtime::RobotDeclaration>,
        hash: Option<String>,
    ) -> Result<crate::runtime::RosterOutcome, Status> {
        self.call(scope, |reply| ServerCommand::SyncRobots {
            owner,
            roster,
            hash,
            reply,
        })
        .await
    }

    /// Hand a verified world to the tick. The planner and chargers are built here,
    /// off the tick; the runtime only swaps them in.
    async fn install_world(
        &self,
        scope: &SessionScope,
        model: &probe_world::WorldModel,
        hash: String,
        map: &str,
    ) -> Result<(), Status> {
        let install = crate::world_install::world_install(model, Some(hash.clone()), map);
        match self
            .call(scope, |reply| ServerCommand::InstallWorld {
                world: Box::new(install),
                reply,
            })
            .await?
        {
            crate::runtime::WorldOutcome::Unchanged => {
                tracing::info!(world = %hash, "InitFleet world is the one already running");
            }
            crate::runtime::WorldOutcome::Installed => {
                tracing::info!(
                    world = %hash,
                    nodes = model.navigation.route_nodes.len(),
                    zones = model.semantic.zones.len(),
                    ports = model.semantic.ports.len(),
                    "InitFleet installed its world"
                );
            }
            crate::runtime::WorldOutcome::Reserved { missions, charging } => {
                tracing::info!(
                    world = %hash,
                    missions,
                    charging,
                    "InitFleet reserved its world: no new work starts, and the swap comes \
                     once what runs on the current world ends"
                );
            }
        }
        Ok(())
    }

    /// Connect the robots a roster declares a channel for but the fleet has no
    /// session with yet, and register them under their serial.
    /// Returns how many connected. A robot that cannot connect stays declared and
    /// is tried again on the next roster.
    ///
    /// The channels open side by side and the robots are registered in one tick,
    /// so the time this takes does not grow with the roster by a tick per robot.
    /// Cut off before the registration is sent, it registers nothing: a channel
    /// already open is closed as its adapter drops, and the next roster opens it
    /// again. Once sent, the tick registers them whether or not anyone waits.
    async fn connect_declared_channels(&self) -> Result<usize, Status> {
        let gone = || Status::unavailable("fleet loop is not running");
        let _connecting = self.connecting.lock().await;
        let (tx, rx) = oneshot::channel();
        self.commands
            .send(ServerCommand::UnconnectedChannels { reply: tx })
            .await
            .map_err(|_| gone())?;
        let requests = rx.await.map_err(|_| gone())?;

        let Some(connector) = &self.connector else {
            for request in requests {
                tracing::warn!(
                    robot = %request.serial_number,
                    channel = ?request.channel,
                    "declares its channel, but this fleet runs no robot broker \
                     (CONDUIT_MQTT_LISTEN) — the robot stays declared and unconnected"
                );
            }
            return Ok(0);
        };

        let mut opened = Vec::with_capacity(requests.len());
        let mut pending = requests.into_iter().peekable();
        while pending.peek().is_some() {
            let opening: Vec<_> = pending
                .by_ref()
                .take(CONNECT_CONCURRENCY)
                .map(|request| {
                    let (connector, asked) = (Arc::clone(connector), request.clone());
                    let task = tokio::task::spawn_blocking(move || connector(&asked));
                    (request, task)
                })
                .collect();
            for (request, task) in opening {
                let adapter = task
                    .await
                    .map_err(|e| Status::internal(format!("robot connect task: {e}")))?;
                opened.push((request, adapter));
            }
        }

        let mut sessions = Vec::with_capacity(opened.len());
        let mut connected = Vec::with_capacity(opened.len());
        for (request, adapter) in opened {
            match adapter {
                Ok(adapter) => {
                    connected.push(request.clone());
                    sessions.push(
                        crate::session::RobotSession::new(adapter)
                            .with_serial_number(request.serial_number)
                            .with_first_place_checked(),
                    );
                }
                Err(e) => tracing::warn!(
                    robot = %request.serial_number,
                    channel = ?request.channel,
                    error = %e,
                    "could not open the robot's channel"
                ),
            }
        }
        if sessions.is_empty() {
            return Ok(0);
        }
        let (tx, rx) = oneshot::channel();
        self.commands
            .send(ServerCommand::RegisterRobots {
                sessions,
                reply: tx,
            })
            .await
            .map_err(|_| gone())?;
        rx.await.map_err(|_| gone())?;
        for request in &connected {
            tracing::info!(
                robot = %request.serial_number,
                robot_id = %request.robot_id,
                channel = ?request.channel,
                "channel opened from the roster"
            );
        }
        Ok(connected.len())
    }

    /// Deliver the job template snapshot to the tick task — the same one-path
    /// discipline [`sync_robots`](Self::sync_robots) follows.
    async fn sync_templates(
        &self,
        scope: &SessionScope,
        templates: crate::template::TemplateRegistry,
    ) -> Result<bool, Status> {
        self.call(scope, |reply| ServerCommand::SetTemplates {
            templates,
            reply,
        })
        .await
    }

    /// Deliver the live `enabled` layer to the tick task (ADR-068) — the same
    /// one-path discipline [`sync_templates`](Self::sync_templates) follows.
    ///
    /// `None` = the layer in force came from a later send, and this one was not
    /// installed.
    async fn sync_overrides(
        &self,
        scope: &SessionScope,
        overrides: crate::overrides::Overrides,
        generation: u64,
        handover: bool,
    ) -> Result<Option<crate::overrides::OverrideDiff>, Status> {
        self.call(scope, |reply| ServerCommand::SetOverrides {
            overrides,
            generation,
            handover,
            reply,
        })
        .await
    }

    /// Answer a `SyncFleet` carrying the live layer: installed in send order, so a
    /// late, older send is answered `applied = false` without being installed.
    async fn sync_override_set(
        &self,
        scope: &SessionScope,
        fleet_id: &str,
        set: &probe_proto::fleet::OverrideSet,
    ) -> Result<Response<SyncFleetResponse>, Status> {
        let overrides = overrides_from_wire(&set.overrides)?;
        let in_force = overrides.len();
        let Some(diff) = self
            .sync_overrides(scope, overrides, set.generation, false)
            .await?
        else {
            tracing::info!(
                fleet = %fleet_id,
                generation = set.generation,
                "SyncFleet overrides: a later layer is in force; this one arrived late"
            );
            return Ok(Response::new(set_applied(false)));
        };
        tracing::info!(
            fleet = %fleet_id,
            in_force,
            added = diff.added,
            updated = diff.updated,
            removed = diff.removed,
            "SyncFleet overrides"
        );
        Ok(Response::new(SyncFleetResponse {
            envelope: None,
            applied: !diff.is_noop(),
            added: u32::try_from(diff.added).unwrap_or(u32::MAX),
            updated: u32::try_from(diff.updated).unwrap_or(u32::MAX),
            removed: u32::try_from(diff.removed).unwrap_or(u32::MAX),
            deferred: 0,
            error_message: String::new(),
        }))
    }

    /// Deliver the payload types `owner` declares to the tick task — the same
    /// one-path discipline [`sync_templates`](Self::sync_templates) follows.
    async fn sync_payload_catalog(
        &self,
        scope: &SessionScope,
        owner: String,
        catalog: crate::drive_settings::Catalog,
    ) -> Result<bool, Status> {
        self.call(scope, |reply| ServerCommand::SetPayloadCatalog {
            owner,
            catalog,
            reply,
        })
        .await
    }
}

/// The scope a `SyncFleet` snapshot is ordered within by
/// `SyncFleetRequest.snapshot_order`; `None` for the live layer, which its own
/// `OverrideSet.generation` orders.
fn order_key(snapshot: &ProtoSnapshot) -> Option<&'static str> {
    match snapshot {
        ProtoSnapshot::Robots(_) => Some("robots"),
        ProtoSnapshot::JobTemplates(_) => Some("job_templates"),
        ProtoSnapshot::PayloadCatalog(_) => Some("payload_catalog"),
        ProtoSnapshot::Overrides(_) => None,
    }
}

/// The session a request names and what it needs of it (ADR-084).
struct SessionScope {
    id: Uuid,
    owner: String,
    gate: crate::service_session::Gate,
}

/// The session `envelope` names for `owner`, as a [`SessionScope`].
///
/// # Errors
/// `INVALID_ARGUMENT` when the id is empty or not a UUID.
fn session_scope(
    envelope: Option<&probe_proto::common::MessageEnvelope>,
    owner: &str,
    gate: crate::service_session::Gate,
) -> Result<SessionScope, Status> {
    let id = envelope.map_or("", |e| e.session_id.trim());
    if id.is_empty() {
        return Err(Status::invalid_argument(
            "envelope.session_id is required — open a session first",
        ));
    }
    Uuid::parse_str(id)
        .map(|id| SessionScope {
            id,
            owner: owner.to_owned(),
            gate,
        })
        .map_err(|_| Status::invalid_argument("envelope.session_id is not a UUID"))
}

/// The world an `InitFleet` carries, verified (ADR-039 Amendment 4). `None` when
/// it carries none, which keeps the world the fleet runs on.
///
/// The receiver judges: the hash is recomputed from the content, not taken from
/// the sender (the same discipline as ADR-047).
fn world_from_wire(bytes: &[u8], claimed: &str) -> Result<Option<DeliveredWorld>, Status> {
    if bytes.is_empty() {
        return Ok(None);
    }
    let pack: probe_world::WorldPack = serde_json::from_slice(bytes)
        .map_err(|e| Status::invalid_argument(format!("world_pack is not a world pack: {e}")))?;
    let hash = pack.compute_hash().0;
    if !hash.eq_ignore_ascii_case(claimed.trim()) {
        return Err(Status::invalid_argument(format!(
            "world_pack hashes to {hash}, not the world_pack_hash `{claimed}` it came with"
        )));
    }
    let model = pack
        .load_world_model()
        .map_err(|e| Status::invalid_argument(format!("world_pack {hash}: {e}")))?;
    Ok(Some(DeliveredWorld {
        model,
        hash,
        map: pack.manifest.layout_id,
    }))
}

/// A world pack read off the wire and checked against its hash.
struct DeliveredWorld {
    model: probe_world::WorldModel,
    hash: String,
    /// The manifest's `layout_id`: the map id of the background the world is
    /// drawn on.
    map: String,
}

/// Read a wire roster into declarations, refusing anything the catalogue does
/// not know (ADR-038: a typo and an extension must not look the same).
fn roster_from_configs(
    configs: Vec<RobotConfig>,
) -> Result<Vec<crate::runtime::RobotDeclaration>, Status> {
    use probe_fleet_interface::capability;

    let mut roster = Vec::with_capacity(configs.len());
    let mut named = std::collections::HashSet::with_capacity(configs.len());
    let mut declared = std::collections::HashSet::with_capacity(configs.len());
    for config in configs {
        if config.serial_number.is_empty() {
            return Err(Status::invalid_argument(
                "robot serial_number is required — it is what people and orders call the robot",
            ));
        }
        let robot_id = uuid::Uuid::parse_str(&config.robot_id).map_err(|_| {
            Status::invalid_argument(format!(
                "robot {}: robot_id `{}` is not a UUID — what the roster declares is kept under it",
                config.serial_number, config.robot_id,
            ))
        })?;
        if !named.insert(config.serial_number.clone()) {
            return Err(Status::invalid_argument(format!(
                "two robots are named {}: an order naming it could go to either",
                config.serial_number
            )));
        }
        if !declared.insert(robot_id) {
            return Err(Status::invalid_argument(format!(
                "robot {}: id {robot_id} is declared twice",
                config.serial_number
            )));
        }
        let mut capabilities = probe_fleet_interface::Capabilities::new();
        for id in &config.capabilities {
            if !capability::is_declarable(id, capability::Subject::Robot) {
                return Err(Status::invalid_argument(format!(
                    "robot {} declares unknown capability `{id}`",
                    config.serial_number,
                )));
            }
            capabilities.add(id.as_str());
        }
        for (id, param) in &config.capability_params {
            let refused = |why: String| {
                Status::invalid_argument(format!(
                    "robot {}: capability_params `{id}` {why}",
                    config.serial_number,
                ))
            };
            if !capabilities.has(id) {
                return Err(refused("names a capability it does not declare".to_owned()));
            }
            let param = serde_json::from_str(param)
                .map_err(|e| refused(format!("is not valid JSON: {e}")))?;
            probe_fleet_interface::Capabilities::check_param(&param).map_err(refused)?;
            capabilities.add_with_param(id.as_str(), param);
        }
        // 0 = not entered; the longer side sets the off-graph tolerance.
        let longer_mm = config.width_mm.max(config.depth_mm);
        let drive = model_drive(&config)?;
        let body = footprint(&config);
        let deviation = probe_fleet_interface::DeviationLimits::of_model(
            config.path_deviation_mm,
            config.heading_deviation_deg,
        );
        let mut settings =
            crate::robot_settings::declared_from_wire(config.settings.as_ref(), deviation);
        let (slots, refused) = crate::deck::declared_from_wire(&config.slots);
        settings.refused.extend(refused);
        roster.push(crate::runtime::RobotDeclaration {
            serial_number: config.serial_number,
            robot_id,
            capabilities,
            longer_side_m: (longer_mm > 0).then(|| f64::from(longer_mm) / 1000.0),
            deviation,
            drive,
            settings,
            slots,
            model_id: (!config.model_id.is_empty()).then_some(config.model_id),
            footprint: body,
        });
    }
    Ok(roster)
}

/// A model's body off the wire, `depth_mm` along its heading, and its field
/// margins; `None` when a side is not entered (0). A front margin not sent is
/// the side margin.
fn footprint(config: &RobotConfig) -> Option<crate::node_pairs::Footprint> {
    let side = config
        .field_side_margin_mm
        .map_or(crate::node_pairs::DEFAULT_FIELD_SIDE_MARGIN_M, |mm| {
            f64::from(mm) / 1000.0
        });
    (config.width_mm > 0 && config.depth_mm > 0).then(|| crate::node_pairs::Footprint {
        length_m: f64::from(config.depth_mm) / 1000.0,
        width_m: f64::from(config.width_mm) / 1000.0,
        field_side_margin_m: side,
        field_front_margin_m: config
            .field_front_margin_mm
            .map_or(side, |mm| f64::from(mm) / 1000.0),
    })
}

/// A model's drive facts off the wire. Refused as the robot would refuse them,
/// naming the robot: a roster is checked whole before any of it applies.
fn model_drive(config: &RobotConfig) -> Result<crate::drive_settings::ModelDrive, Status> {
    let profile = config.drive.as_ref();
    let drive = crate::drive_settings::ModelDrive {
        tuned: profile
            .and_then(|p| p.tuned.as_ref())
            .map(axes_from_wire)
            .unwrap_or_default(),
        body_mass_kg: profile.and_then(|p| p.body_mass_kg),
        max_payload_kg: config.max_payload_kg,
        support_width_mm: profile.and_then(|p| p.support_width_mm).map(f64::from),
        deck_height_mm: profile.and_then(|p| p.deck_height_mm).map(f64::from),
        body_cog_height_mm: profile.and_then(|p| p.body_cog_height_mm).map(f64::from),
        stability_margin: profile.and_then(|p| p.stability_margin),
        accepts: crate::drive_settings::accepted(
            config
                .slots
                .iter()
                .map(|slot| (slot.enabled, slot.payloads.as_slice())),
        ),
        pairs: config
            .pair_limits
            .iter()
            .map(|pair| {
                (
                    pair.payload.clone(),
                    declared_from_wire(pair.declared.as_ref()),
                )
            })
            .collect(),
    };
    drive
        .check()
        .map_err(|e| Status::invalid_argument(format!("robot {}: {e}", config.serial_number)))?;
    Ok(drive)
}

/// The declared payload types off the wire, by name. Refused as a robot would
/// refuse them.
fn catalog_from_wire(
    catalog: probe_proto::fleet::PayloadCatalog,
) -> Result<crate::drive_settings::Catalog, Status> {
    let mut out = crate::drive_settings::Catalog::new();
    for payload in catalog.payloads {
        if payload.name.is_empty() {
            return Err(Status::invalid_argument(
                "payload name is required — it is the join key",
            ));
        }
        // A stored limit is above zero and an unlimited type sends none, so a
        // zero is a mistake — a payload that must finish in no time.
        if payload.max_exposure_secs == Some(0) {
            return Err(Status::invalid_argument(format!(
                "payload `{}` has max_exposure_secs 0 — an unlimited type sends none",
                payload.name,
            )));
        }
        out.insert(
            payload.name,
            crate::drive_settings::CatalogPayload {
                weight_kg: payload.weight_kg,
                length_mm: payload.length_mm.map(f64::from),
                width_mm: payload.width_mm.map(f64::from),
                height_mm: payload.height_mm.map(f64::from),
                cog_height_mm: payload.cog_height_mm.map(f64::from),
                max_exposure_secs: payload.max_exposure_secs.map(u64::from),
                on_cancel: (!payload.on_cancel.is_empty()).then_some(payload.on_cancel),
                instance_tracking: payload.instance_tracking,
                label_rule: (!payload.label_rule.is_empty()).then_some(payload.label_rule),
                on_mismatch: (!payload.on_mismatch.is_empty()).then_some(payload.on_mismatch),
                carry_unread: payload.carry_unread,
                pinned: declared_from_wire(payload.pinned.as_ref()),
                tags: payload
                    .tags
                    .into_iter()
                    .map(|tag| probe_motion::drive_limits::Tag {
                        declared: declared_from_wire(tag.declared.as_ref()),
                        name: tag.name,
                        friction: tag.friction,
                    })
                    .collect(),
            },
        );
    }
    crate::drive_settings::check_catalog(&out)
        .map_err(|e| Status::invalid_argument(e.to_string()))?;
    Ok(out)
}

fn axes_from_wire(
    axes: &probe_proto::fleet::DriveAxes,
) -> probe_motion::drive_limits::Axes<Option<f64>> {
    probe_motion::drive_limits::Axes {
        speed_mps: axes.speed_mps,
        accel_mps2: axes.accel_mps2,
        decel_mps2: axes.decel_mps2,
        angular_accel_radps2: axes.angular_accel_radps2,
        lateral_accel_mps2: axes.lateral_accel_mps2,
        jerk_mps3: axes.jerk_mps3,
        lateral_jerk_mps3: axes.lateral_jerk_mps3,
    }
}

/// Absent = this place declares nothing.
fn declared_from_wire(
    declared: Option<&probe_proto::fleet::DriveDeclared>,
) -> probe_motion::drive_limits::Declared {
    let Some(declared) = declared else {
        return probe_motion::drive_limits::Declared::default();
    };
    probe_motion::drive_limits::Declared {
        limits: declared
            .limits
            .as_ref()
            .map(axes_from_wire)
            .unwrap_or_default(),
        bands: declared
            .bands
            .iter()
            .map(|b| probe_motion::drive_limits::VibrationBand {
                low_mps: b.low_mps,
                high_mps: b.high_mps,
                min_accel_mps2: b.min_accel_mps2,
            })
            .collect(),
    }
}

/// The answer for a scope that reports only whether it changed.
fn set_applied(applied: bool) -> SyncFleetResponse {
    SyncFleetResponse {
        envelope: None,
        applied,
        added: 0,
        updated: 0,
        removed: 0,
        deferred: 0,
        error_message: String::new(),
    }
}

/// Read wire job templates into a registry, converting each step through the
/// **same** path a dictated order step takes ([`order_steps`]) so the fleet and
/// the `OrderService` read one step vocabulary.
fn templates_from_configs(
    configs: Vec<JobTemplateConfig>,
) -> Result<crate::template::TemplateRegistry, Status> {
    let mut pairs = Vec::with_capacity(configs.len());
    for config in configs {
        if config.template_id.is_empty() {
            return Err(Status::invalid_argument(
                "job template template_id is required — it is the join key",
            ));
        }
        // A template with no steps, or with a step missing its target or kind,
        // plans no mission. Not installing it makes an order naming it a refusal
        // (`UnknownJobTemplate`) that frees its id, rather than an order that
        // fails after it was taken in — and the rest of the hand-over still lands.
        let steps = match order_steps(config.steps) {
            Ok(steps) if !steps.is_empty() => steps,
            Ok(_) => {
                tracing::warn!(
                    template_id = %config.template_id,
                    "job template has no steps; not installed, orders naming it are refused"
                );
                continue;
            }
            Err(status) => {
                tracing::warn!(
                    template_id = %config.template_id,
                    "job template has an unusable step ({}); not installed, orders naming it \
                     are refused",
                    status.message()
                );
                continue;
            }
        };
        let template =
            crate::template::JobTemplate::new(steps).with_payload_type(Some(config.payload_type));
        pairs.push((config.template_id, template));
    }
    Ok(crate::template::TemplateRegistry::from_templates(pairs))
}

/// Read the live `enabled` layer off the wire (ADR-068). Rows naming a kind
/// this fleet does not know are dropped, not refused — see
/// [`OverrideKind::parse`](crate::overrides::OverrideKind::parse).
///
/// # Errors
/// `INVALID_ARGUMENT` when a robot row names no robot id, as one from a Solution
/// that names robots by serial does. Taken without that row, the set would count
/// as delivered while the robot it switches off goes on working.
fn overrides_from_wire(
    rows: &[probe_proto::fleet::ObjectOverride],
) -> Result<crate::overrides::Overrides, Status> {
    let robot = crate::overrides::OverrideKind::Robot.as_str();
    if let Some(row) = rows
        .iter()
        .find(|r| r.kind == robot && Uuid::parse_str(&r.object_id).is_err())
    {
        return Err(Status::invalid_argument(format!(
            "a robot override names `{}`, which is not a robot id",
            row.object_id
        )));
    }
    Ok(crate::overrides::Overrides::from_wire(rows.iter().map(
        |r| (r.kind.as_str(), r.object_id.as_str(), r.enabled),
    )))
}

/// The robot and release a software update's outcome is for.
///
/// # Errors
/// `INVALID_ARGUMENT` when either is missing or the robot id is not a UUID.
fn update_target(robot_id: &str, release_id: &str) -> Result<(Uuid, String), Status> {
    let (robot_id, release_id) = (robot_id.trim(), release_id.trim());
    if robot_id.is_empty() || release_id.is_empty() {
        return Err(Status::invalid_argument(
            "robot_id and release_id are required",
        ));
    }
    let robot_id = Uuid::parse_str(robot_id)
        .map_err(|_| Status::invalid_argument("robot_id is not a UUID"))?;
    Ok((robot_id, release_id.to_owned()))
}

/// The hold a software update's outcome names, from its envelope's
/// `correlation_id` (ADR-084).
///
/// # Errors
/// `INVALID_ARGUMENT` when it names none or the value is not a UUID.
fn update_ticket(envelope: Option<&probe_proto::common::MessageEnvelope>) -> Result<Uuid, Status> {
    let ticket = envelope.map_or("", |e| e.correlation_id.trim());
    if ticket.is_empty() {
        return Err(Status::invalid_argument(
            "correlation_id (the hold ticket) is required",
        ));
    }
    Uuid::parse_str(ticket)
        .map_err(|_| Status::invalid_argument("correlation_id is not a hold ticket"))
}

/// The row kind the fleet contract spells `name`: the inverse of
/// [`probe_fleet_interface::CounterRowKind::as_str`].
fn counter_row_kind(name: &str) -> probe_fleet_interface::CounterRowKind {
    use probe_fleet_interface::CounterRowKind;
    match name {
        "report" => CounterRowKind::Report,
        "part_replaced" => CounterRowKind::PartReplaced,
        "baseline" => CounterRowKind::Baseline,
        "restored" => CounterRowKind::Restored,
        other => CounterRowKind::Other(
            other
                .strip_prefix("kind_")
                .and_then(|n| n.parse().ok())
                .unwrap_or(0),
        ),
    }
}

/// The controller a counters write names. One with no target becomes an empty
/// one, which every robot refuses as another controller's: a write without a
/// target is never carried out by whichever controller happens to answer.
fn counters_target(
    target: Option<probe_proto::fleet::RobotCountersTarget>,
) -> probe_fleet_interface::CountersTarget {
    target.map_or_else(Default::default, |t| {
        probe_fleet_interface::CountersTarget {
            chain_id: t.chain_id,
            host_id: t.host_id,
        }
    })
}

/// The robot a counters call names; one that is not a UUID refuses the call.
fn robot_of(robot_id: &str) -> Result<Uuid, Status> {
    Uuid::parse_str(robot_id.trim()).map_err(|_| Status::invalid_argument("robot_id is not a UUID"))
}

/// The asker's id of a counters command that writes; an empty one refuses the
/// call, since without it a repeat would write twice.
fn request_id_of(request_id: &str) -> Result<String, Status> {
    let request_id = request_id.trim();
    if request_id.is_empty() {
        return Err(Status::invalid_argument("request_id is empty"));
    }
    Ok(request_id.to_owned())
}

/// A robot's answer to a counters command in the fleet contract's terms.
struct RelayedCounters {
    outcome: RobotCountersOutcome,
    reason: String,
    rows: Vec<RobotCountersRow>,
    more: bool,
    /// `WRONG_CONTROLLER`: the controller that answered, by chain identity and
    /// hardware value.
    answered_by: (String, String),
}

impl RelayedCounters {
    /// `answer` from `robot`, its rows named as that robot's; the fleet keeps
    /// none of them, so they carry no time the fleet kept them.
    fn from_answer(robot: Uuid, answer: crate::runtime::CountersReply) -> Self {
        use probe_fleet_interface::{AdapterError, CountersAnswer};
        let mut answered_by = (String::new(), String::new());
        let (outcome, reason, rows, more) = match answer {
            Ok(CountersAnswer::Done { rows, more }) => {
                let rows = rows
                    .into_iter()
                    .map(|row| RobotCountersRow {
                        robot_id: robot.to_string(),
                        seq: row.seq,
                        kind: row.kind.as_str().into_owned(),
                        body: row.body,
                        hash: row.hash,
                        fleet_received_at_ms: 0,
                    })
                    .collect();
                (RobotCountersOutcome::Done, String::new(), rows, more)
            }
            Ok(CountersAnswer::Unsupported(why)) => {
                (RobotCountersOutcome::Unsupported, why, Vec::new(), false)
            }
            Ok(CountersAnswer::Failed(why)) => {
                (RobotCountersOutcome::Failed, why, Vec::new(), false)
            }
            Ok(CountersAnswer::Refused(why)) => {
                (RobotCountersOutcome::Refused, why, Vec::new(), false)
            }
            Ok(CountersAnswer::WrongController {
                reason,
                chain_id,
                host_id,
            }) => {
                answered_by = (chain_id, host_id);
                (
                    RobotCountersOutcome::WrongController,
                    reason,
                    Vec::new(),
                    false,
                )
            }
            Err(AdapterError::NotConnected(why)) => {
                (RobotCountersOutcome::NotConnected, why, Vec::new(), false)
            }
            Err(AdapterError::ChannelClosed) => (
                RobotCountersOutcome::NotConnected,
                AdapterError::ChannelClosed.to_string(),
                Vec::new(),
                false,
            ),
            Err(e) => (
                RobotCountersOutcome::Failed,
                e.to_string(),
                Vec::new(),
                false,
            ),
        };
        Self {
            outcome,
            reason,
            rows,
            more,
            answered_by,
        }
    }

    /// The answer to a command that writes.
    fn written(self) -> RobotCountersWriteResponse {
        RobotCountersWriteResponse {
            envelope: None,
            outcome: self.outcome.into(),
            reason: self.reason,
            rows: self.rows,
            answered_chain_id: self.answered_by.0,
            answered_host_id: self.answered_by.1,
        }
    }
}

impl FleetGrpc {
    /// Hands `command` for `robot` to the fleet's loop and waits for the robot's
    /// answer, or the reason none came.
    async fn counters_command(
        &self,
        robot: Uuid,
        command: probe_fleet_interface::CountersCommand,
    ) -> Result<crate::runtime::CountersReply, Status> {
        let (reply, answer) = oneshot::channel();
        self.commands
            .send(ServerCommand::CountersCommand {
                robot,
                command,
                reply,
            })
            .await
            .map_err(|_| Status::unavailable("the fleet is stopping"))?;
        answer
            .await
            .map_err(|_| Status::unavailable("the fleet dropped the command"))
    }
}

#[tonic::async_trait]
impl FleetService for FleetGrpc {
    /// Asks a robot for its counters' chain rows after a number and relays its
    /// answer, keeping nothing. Not session-checked: it changes nothing the
    /// fleet holds. See ADR-091.
    async fn robot_counters_after(
        &self,
        request: Request<RobotCountersAfterRequest>,
    ) -> Result<Response<RobotCountersAfterResponse>, Status> {
        let request = request.into_inner();
        let robot = robot_of(&request.robot_id)?;
        let answer = self
            .counters_command(
                robot,
                probe_fleet_interface::CountersCommand::ChainAfter {
                    seq: request.after_seq,
                    limit: request.limit,
                },
            )
            .await?;
        let relayed = RelayedCounters::from_answer(robot, answer);
        Ok(Response::new(RobotCountersAfterResponse {
            envelope: None,
            outcome: relayed.outcome.into(),
            reason: relayed.reason,
            rows: relayed.rows,
            more: relayed.more,
        }))
    }

    /// Asks the robot to record a part replaced and relays its answer, keeping
    /// nothing. Not session-checked: the request id makes a repeat harmless and
    /// who may record one is Solution's to judge. See ADR-091.
    async fn replace_robot_part(
        &self,
        request: Request<ReplaceRobotPartRequest>,
    ) -> Result<Response<RobotCountersWriteResponse>, Status> {
        let request = request.into_inner();
        let robot = robot_of(&request.robot_id)?;
        let request_id = request_id_of(&request.request_id)?;
        let answer = self
            .counters_command(
                robot,
                probe_fleet_interface::CountersCommand::ReplacePart {
                    request_id,
                    target: counters_target(request.target),
                    name: request.part,
                    serial: request.serial,
                },
            )
            .await?;
        Ok(Response::new(
            RelayedCounters::from_answer(robot, answer).written(),
        ))
    }

    /// Gives a robot whose controller was replaced the copy Solution holds of its
    /// chain and relays its answer, as [`Self::replace_robot_part`] does. A
    /// request without a copy refuses the call. See ADR-091 D5.
    async fn restore_robot_counters(
        &self,
        request: Request<RestoreRobotCountersRequest>,
    ) -> Result<Response<RobotCountersWriteResponse>, Status> {
        let request = request.into_inner();
        let robot = robot_of(&request.robot_id)?;
        let request_id = request_id_of(&request.request_id)?;
        let head = request
            .head
            .ok_or_else(|| Status::invalid_argument("head is required"))?;
        let answer = self
            .counters_command(
                robot,
                probe_fleet_interface::CountersCommand::Restore {
                    request_id,
                    target: counters_target(request.target),
                    head: probe_fleet_interface::RobotCounters {
                        robot_id: robot,
                        seq: head.seq,
                        kind: counter_row_kind(&head.kind),
                        body: head.body,
                        hash: head.hash,
                    },
                    first_hash: request.first_hash,
                    copy_chain_id: request.copy_chain_id,
                    continue_chain_id: request.continue_chain_id,
                },
            )
            .await?;
        Ok(Response::new(
            RelayedCounters::from_answer(robot, answer).written(),
        ))
    }

    /// Asks the robot to set its factory baseline and relays its answer, as
    /// [`Self::replace_robot_part`] does. See ADR-091.
    async fn set_robot_baseline(
        &self,
        request: Request<SetRobotBaselineRequest>,
    ) -> Result<Response<RobotCountersWriteResponse>, Status> {
        let request = request.into_inner();
        let robot = robot_of(&request.robot_id)?;
        let request_id = request_id_of(&request.request_id)?;
        let answer = self
            .counters_command(
                robot,
                probe_fleet_interface::CountersCommand::SetBaseline {
                    request_id,
                    target: counters_target(request.target),
                },
            )
            .await?;
        Ok(Response::new(
            RelayedCounters::from_answer(robot, answer).written(),
        ))
    }

    /// Deletes the lines on payloads the asker took, then lists the oldest it has not, a
    /// page of them. Not session-checked: it deletes only lines the asker names. See
    /// ADR-115.
    async fn list_payload_moves(
        &self,
        request: Request<ListPayloadMovesRequest>,
    ) -> Result<Response<ListPayloadMovesResponse>, Status> {
        use crate::ledger_payload_moves::MOVES_PAGE;
        let taken = request
            .into_inner()
            .taken
            .iter()
            .map(|id| Uuid::parse_str(id.trim()))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| Status::invalid_argument("taken holds an id that is not a UUID"))?;
        let ledger = match self.counters.current() {
            crate::ledger::Intake::Ledger(ledger) => ledger,
            // A development run keeps no lines: none to answer, which is not a fault.
            crate::ledger::Intake::Volatile => {
                return Ok(Response::new(ListPayloadMovesResponse::default()));
            }
            crate::ledger::Intake::Unavailable | crate::ledger::Intake::Connecting(_) => {
                return Err(Status::unavailable(
                    "the fleet has no ledger to read payload moves from",
                ));
            }
        };
        let (kept, more) = ledger
            .take_and_list_payload_moves(&taken, MOVES_PAGE)
            .await
            .map_err(|e| {
                tracing::warn!(error = %e, "could not read the payload moves from the ledger");
                Status::unavailable("the ledger did not answer")
            })?;
        Ok(Response::new(ListPayloadMovesResponse {
            envelope: None,
            moves: kept.into_iter().map(Into::into).collect(),
            more,
        }))
    }

    /// Deletes the counters rows the asker took, then lists the rows of each
    /// robot asked for that it has not taken, and the controller each is
    /// connected with now. Not session-checked: it deletes only rows the asker
    /// names. See ADR-091.
    async fn list_robot_counters(
        &self,
        request: Request<ListRobotCountersRequest>,
    ) -> Result<Response<ListRobotCountersResponse>, Status> {
        let request = request.into_inner();
        let robots = request
            .robot_ids
            .iter()
            .map(|id| Uuid::parse_str(id.trim()))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| Status::invalid_argument("robot_ids holds an id that is not a UUID"))?;
        let taken = request
            .taken
            .iter()
            .map(|t| {
                let seq = i64::try_from(t.seq).unwrap_or(i64::MAX);
                Uuid::parse_str(t.robot_id.trim()).map(|robot| (robot, seq, t.hash.clone()))
            })
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| Status::invalid_argument("taken holds a robot id that is not a UUID"))?;
        // Without links the rows still go out, and Solution reads the robots as
        // not connected: it then asks no restore, the safe side.
        let (reply, links) = oneshot::channel();
        let asked = self
            .commands
            .send(ServerCommand::CountersLinks {
                robots: robots.clone(),
                reply,
            })
            .await
            .is_ok();
        let links = if asked {
            links.await.unwrap_or_default()
        } else {
            Vec::new()
        };
        let links: Vec<RobotCountersLink> = links
            .into_iter()
            .map(|link| RobotCountersLink {
                robot_id: link.robot.to_string(),
                chain_id: link.chain_id,
                host_id: link.host_id,
                restore_target: link.restore_target,
            })
            .collect();
        let ledger = match self.counters.current() {
            crate::ledger::Intake::Ledger(ledger) => ledger,
            // A development run keeps no copy: no rows to answer, which is not a fault.
            crate::ledger::Intake::Volatile => {
                return Ok(Response::new(ListRobotCountersResponse {
                    links,
                    ..Default::default()
                }));
            }
            crate::ledger::Intake::Unavailable | crate::ledger::Intake::Connecting(_) => {
                return Err(Status::unavailable(
                    "the fleet has no ledger to read counters from",
                ));
            }
        };
        let (kept, more) = ledger
            .take_and_list_robot_counters(&taken, &robots, COUNTERS_PAGE)
            .await
            .map_err(|e| {
                tracing::warn!(error = %e, "could not read the robots' counters from the ledger");
                Status::unavailable("the ledger did not answer")
            })?;
        Ok(Response::new(ListRobotCountersResponse {
            envelope: None,
            rows: kept
                .into_iter()
                .map(|(robot, row)| RobotCountersRow {
                    robot_id: robot.to_string(),
                    seq: row.seq,
                    kind: row.kind,
                    body: row.body,
                    hash: row.hash,
                    fleet_received_at_ms: row.received_at.timestamp_millis(),
                })
                .collect(),
            links,
            more,
        }))
    }

    async fn software_update_installed(
        &self,
        request: Request<SoftwareUpdateInstalledRequest>,
    ) -> Result<Response<SoftwareUpdateInstalledResponse>, Status> {
        let req = request.into_inner();
        let (robot_id, release_id) = update_target(&req.robot_id, &req.release_id)?;
        let ticket = update_ticket(req.envelope.as_ref())?;
        let (tx, rx) = oneshot::channel();
        self.commands
            .send(ServerCommand::SoftwareUpdateInstalled {
                robot_id,
                release_id,
                ticket,
                reply: tx,
            })
            .await
            .map_err(|_| Status::unavailable("fleet loop is not running"))?;
        let released = rx
            .await
            .map_err(|_| Status::internal("no reply"))?
            .map_err(Status::internal)?;
        // Nothing held for this (robot, release) is not an error — a stale or
        // duplicate loopback closes nothing. The caller reads `released`.
        Ok(Response::new(SoftwareUpdateInstalledResponse {
            envelope: None,
            released,
            reason: if released {
                String::new()
            } else {
                "no_held_update".to_owned()
            },
        }))
    }

    async fn software_update_settled(
        &self,
        request: Request<SoftwareUpdateSettledRequest>,
    ) -> Result<Response<SoftwareUpdateSettledResponse>, Status> {
        use crate::fleet_core::UpdateOutcome;
        let req = request.into_inner();
        let (robot_id, release_id) = update_target(&req.robot_id, &req.release_id)?;
        let ticket = update_ticket(req.envelope.as_ref())?;
        let outcome = match SoftwareUpdateOutcome::try_from(req.outcome) {
            Ok(SoftwareUpdateOutcome::Failed) => UpdateOutcome::Failed(req.reason),
            Ok(SoftwareUpdateOutcome::Cancelled) => UpdateOutcome::Cancelled,
            _ => {
                return Ok(Response::new(SoftwareUpdateSettledResponse {
                    envelope: None,
                    settled: false,
                    reason: "unknown_outcome".to_owned(),
                }));
            }
        };
        let (tx, rx) = oneshot::channel();
        self.commands
            .send(ServerCommand::SoftwareUpdateSettled {
                robot_id,
                release_id,
                ticket,
                outcome,
                reply: tx,
            })
            .await
            .map_err(|_| Status::unavailable("fleet loop is not running"))?;
        let settled = rx.await.map_err(|_| Status::internal("no reply"))?;
        Ok(Response::new(SoftwareUpdateSettledResponse {
            envelope: None,
            settled,
            reason: if settled {
                String::new()
            } else {
                "no_held_update".to_owned()
            },
        }))
    }

    /// Open a service session for a solution (ADR-084): its `InitFleet`,
    /// `SyncFleet` and `ShutdownFleet` carry the id, and the fleet takes only its
    /// current session's. Taken on the same terms as a start: refused while the
    /// previous solution is still stopping.
    async fn open_session(
        &self,
        request: Request<OpenSessionRequest>,
    ) -> Result<Response<OpenSessionResponse>, Status> {
        let owner = request.into_inner().solution_id.trim().to_owned();
        if owner.is_empty() {
            return Err(Status::invalid_argument(
                "solution_id names the solution the session serves",
            ));
        }
        let session = self
            .call_outside_session(|reply| ServerCommand::OpenSession {
                owner: owner.clone(),
                reply,
            })
            .await?
            .map_err(Status::failed_precondition)?;
        tracing::info!(solution = %owner, %session, "opened a service session");
        Ok(Response::new(OpenSessionResponse {
            envelope: None,
            session_id: session.to_string(),
        }))
    }

    /// Commission robots: master data's declared capabilities become what
    /// allocation matches on (ADR-038).
    ///
    /// Start *and* first snapshot (ADR-039). Starting with the data already aboard
    /// is what keeps a fleet from having a window where it is running and knows
    /// nothing, in which every order would be rejected. Keeping it up to date
    /// afterwards is `SyncFleet`'s job. Job templates, payload deadlines and the
    /// live `enabled` layer arrive in the same call.
    ///
    /// The world pack is verified here and installed, or reserved until the work
    /// under way ends (ADR-039 Amendment 4). The policy's payload-hold options
    /// apply from here (TASK-169); the profile is not applied yet.
    async fn init_fleet(
        &self,
        request: Request<InitFleetRequest>,
    ) -> Result<Response<InitFleetResponse>, Status> {
        let req = request.into_inner();
        // Everything is checked before anything is applied: a hand-over refused
        // for its world must not leave its roster behind.
        let world = world_from_wire(&req.world_pack, &req.world_pack_hash)?;
        let roster = roster_from_configs(req.robot_configs)?;
        // Job templates come through the same handover as the roster.
        let templates = templates_from_configs(req.job_templates)?;
        let template_count = templates.len();
        // The declared payloads, with the exposure limits and the facts the robots
        // drive by, come through it too.
        let payload_catalog = req.payload_catalog.map(catalog_from_wire).transpose()?;
        let payload_count = payload_catalog
            .as_ref()
            .map_or(0, std::collections::BTreeMap::len);
        // The live layer comes through the same handover (ADR-068), and this is the
        // restart restore: the fleet may be a fresh process that remembers nothing,
        // and equipment under repair at that moment must come back still under repair.
        let overrides = overrides_from_wire(&req.overrides)?;
        let override_count = overrides.len();
        let policy = crate::site_policy::AppliedPolicy::read(&req.policy_json)
            .map_err(Status::invalid_argument)?;
        let site = policy.site.clone();
        let ignored = policy.ignored.clone();

        // Every step below is judged against the session in the tick that applies
        // it: a session opened meanwhile refuses the rest of this one.
        let scope = session_scope(
            req.envelope.as_ref(),
            &req.solution_id,
            crate::service_session::Gate::Start,
        )?;
        let scope = &scope;

        // A fleet still letting the previous solution go takes no new one.
        self.call(scope, |reply| ServerCommand::ReadyForService { reply })
            .await?
            .map_err(Status::failed_precondition)?;

        // No hash: a lifecycle event always applies. The fleet may be a fresh
        // process that remembers nothing, and Init is exactly when it must.
        let outcome = self
            .sync_robots(scope, req.solution_id.clone(), roster, None)
            .await?;
        // After the roster: the fleet ticks between the steps, and with the
        // chargers in first a robot not yet declared would read as fitted for none
        // of them.
        if let Some(world) = world {
            self.install_world(scope, &world.model, world.hash, &world.map)
                .await?;
        }
        let connected = self.connect_declared_channels().await?;
        self.sync_templates(scope, templates).await?;
        if let Some(catalog) = payload_catalog {
            self.sync_payload_catalog(scope, req.solution_id.clone(), catalog)
                .await?;
        }
        // The session's first layer is installed whatever came before; a later
        // InitFleet of the same session is ordered by generation (ADR-084 D4).
        self.sync_overrides(scope, overrides, req.overrides_generation, true)
            .await?;
        self.call(scope, |reply| ServerCommand::SetSitePolicy {
            policy,
            reply,
        })
        .await?;

        tracing::info!(
            solution = %req.solution_id,
            policy = ?site,
            ?ignored,
            applied = outcome.reached + connected,
            templates = template_count,
            payloads = payload_count,
            overrides = override_count,
            "InitFleet declared robots, job templates, payload types and the live enabled layer"
        );
        // Orders are taken again only now, so none is judged on what came before.
        // The session's syncs are taken from here too.
        self.call(scope, |reply| ServerCommand::BeginService {
            owner: req.solution_id.clone(),
            session: scope.id,
            reply,
        })
        .await?
        .map_err(Status::failed_precondition)?;
        Ok(Response::new(InitFleetResponse {
            envelope: None,
            success: true,
            fleet_id: req.solution_id,
            error_message: String::new(),
        }))
    }

    /// Reconcile one scope of master data with a running fleet (ADR-039).
    ///
    /// The snapshot is whole: what it omits is withdrawn, what it repeats is
    /// free (same hash, no-op). Absence means "not this solution's any more",
    /// never "unavailable" — a robot that is switched off or lent to another
    /// floor is still owned, and stays.
    async fn sync_fleet(
        &self,
        request: Request<SyncFleetRequest>,
    ) -> Result<Response<SyncFleetResponse>, Status> {
        let req = request.into_inner();

        match ProtoApplyMode::try_from(req.apply_mode) {
            Ok(ProtoApplyMode::ApplyDrain) => {}
            // Declared in the contract, refused out loud rather than silently
            // treated as DRAIN. Robots have no in-flight effect (a mission is
            // already bound to its robot), so the machinery QUIESCE needs —
            // dispatch gate, deferred apply, timeout — belongs with the scope
            // that actually needs it (`world`), and gets decided there.
            Ok(ProtoApplyMode::ApplyQuiesce) => {
                return Err(Status::unimplemented(
                    "APPLY_QUIESCE is not implemented for the robots, overrides, job \
                     template or payload scopes — none interrupts work in flight (a \
                     mission is already bound to its robot, an override cannot recall a \
                     published order, and an admitted order keeps the template and \
                     deadline it was admitted with), so DRAIN is the whole of it",
                ));
            }
            Err(_) => return Err(Status::invalid_argument("unknown apply_mode")),
        }

        let Some(snapshot) = req.snapshot else {
            return Err(Status::invalid_argument(
                "SyncFleetRequest.snapshot is required — a sync with no scope says nothing",
            ));
        };
        if req.fleet_id.is_empty() {
            return Err(Status::invalid_argument(
                "fleet_id is required — a snapshot replaces its owner's roster, \
                 so it has to say whose it is",
            ));
        }
        let scope = session_scope(
            req.envelope.as_ref(),
            &req.fleet_id,
            crate::service_session::Gate::Ready,
        )?;
        let scope = &scope;
        if order_key(&snapshot).is_some() && req.snapshot_order == 0 {
            return Err(Status::invalid_argument(
                "snapshot_order is required (> 0) for this scope — an unordered snapshot \
                 held up on the network could undo a newer one",
            ));
        }
        // Held through the apply: two snapshots of a scope must be applied in
        // the order they were checked, or the older one could still land last.
        let mut orders = self.snapshot_orders.lock().await;
        let ordered = order_key(&snapshot).map(|kind| (req.fleet_id.clone(), kind));
        if let Some(key) = &ordered
            && orders
                .get(key)
                .is_some_and(|last| req.snapshot_order <= *last)
        {
            tracing::warn!(
                fleet = %req.fleet_id,
                scope = key.1,
                order = req.snapshot_order,
                last = orders.get(key).copied().unwrap_or_default(),
                "SyncFleet: a snapshot read before one already applied arrived late; it is not applied"
            );
            return Ok(Response::new(SyncFleetResponse {
                envelope: None,
                applied: false,
                ..SyncFleetResponse::default()
            }));
        }
        let order = req.snapshot_order;
        let answer = self
            .apply_snapshot(scope, req.fleet_id, req.snapshot_hash, snapshot)
            .await;
        if let (Ok(_), Some(key)) = (&answer, ordered) {
            orders.insert(key, order);
        }
        answer
    }

    /// Stop for the solution named in `fleet_id`. Answers at once
    /// with where the stop stands; `released` turns true once nothing the
    /// solution started still runs, and Solution also hears it as a signal.
    async fn shutdown_fleet(
        &self,
        request: Request<ShutdownFleetRequest>,
    ) -> Result<Response<ShutdownFleetResponse>, Status> {
        let req = request.into_inner();
        if req.fleet_id.is_empty() {
            return Err(Status::invalid_argument(
                "fleet_id names the solution that is stopping",
            ));
        }
        let immediate = probe_proto::fleet::StopMode::try_from(req.mode)
            == Ok(probe_proto::fleet::StopMode::Immediate);
        let scope = session_scope(
            req.envelope.as_ref(),
            &req.fleet_id,
            crate::service_session::Gate::Stop,
        )?;
        let by = req.requested_by.filter(|actor| !actor.sub.is_empty());
        let by = by.map(|actor| crate::estop_latch::Person {
            sub: actor.sub,
            role: actor.role,
        });
        let outcome = self
            .call(&scope, |reply| ServerCommand::Shutdown {
                owner: req.fleet_id,
                immediate,
                by,
                reply,
            })
            .await?;
        Ok(Response::new(ShutdownFleetResponse {
            envelope: None,
            success: true,
            error_message: String::new(),
            released: outcome.released,
            blocking_missions: outcome
                .blocking_missions
                .iter()
                .map(Uuid::to_string)
                .collect(),
        }))
    }

    async fn get_run_bundle(
        &self,
        _request: Request<GetRunBundleRequest>,
    ) -> Result<Response<RunBundleResponse>, Status> {
        Err(Status::unimplemented(
            "GetRunBundle: run bundles are not stored yet",
        ))
    }

    async fn list_run_bundles(
        &self,
        _request: Request<ListRunBundlesRequest>,
    ) -> Result<Response<ListRunBundlesResponse>, Status> {
        Err(Status::unimplemented(
            "ListRunBundles: run bundles are not stored yet",
        ))
    }

    async fn fetch_work_instruction_pack(
        &self,
        _request: Request<FetchPackRequest>,
    ) -> Result<Response<FetchPackResponse>, Status> {
        Err(Status::unimplemented(
            "FetchWorkInstructionPack: work instruction packs are distributed by the Solution server",
        ))
    }
}

// ── WebSocket fanout ────────────────────────────────────────────────────

use axum::Router;
use axum::extract::ws::{CloseFrame, Message, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::{
    HeaderMap, StatusCode,
    header::{AUTHORIZATION, SEC_WEBSOCKET_PROTOCOL},
};
use axum::response::{IntoResponse, Response as AxumResponse};
use axum::routing::{get, post};
use futures_util::{SinkExt, StreamExt};

use crate::message_codes as codes;
use crate::ws_auth::{CLOSE_TOKEN_EXPIRED, WS_SUBPROTOCOL, WsAuth, WsAuthError, seconds_until};
use axum::middleware::map_response;
use probe_rest::{ErrorBody, json_errors};

/// Entry cap on one live-tail read (the stream is MAXLEN-bounded too) — a
/// transfer-size guard on the open-segment stitch, not a window policy.
const REWIND_MAX_ENTRIES: usize = 20_000;
/// `/rewind/window` span when the request names none (seconds).
const REWIND_WINDOW_DEFAULT_SPAN_SECS: u32 = 30;
/// Largest `/rewind/window` span a request may name (seconds).
const REWIND_WINDOW_MAX_SPAN_SECS: u32 = 120;
/// Payload-byte budget of one `/rewind/window` response (pre-compression).
/// The response says when this cut the window short (`truncated`), so no single
/// request can haul the whole recording.
const REWIND_WINDOW_MAX_BYTES: usize = 32 * 1024 * 1024;

/// Router state shared by every route [`ws_router`] serves: the fanout source,
/// the token verifier, the read side of the event stream (`None` = no live
/// tail), and the segment directory (`None` = recording disabled, so the replay
/// routes answer 503).
#[derive(Clone)]
struct WsState {
    frames: broadcast::Sender<Arc<str>>,
    auth: Arc<WsAuth>,
    stream: Option<Arc<dyn EventStream>>,
    /// Stream time (Unix ms) this fleet run started; see [`ReplaySources`].
    live_since_wall_ms: u64,
    rewind_dir: Option<std::path::PathBuf>,
    /// This run's first sealed segment number; see [`ReplaySources`].
    first_segment_seq: u64,
    /// Ops-history index db (`None` = indexing disabled → `/timeline` answers
    /// 503). Handlers open a read connection per query (ADR-056).
    timeline_db: Option<std::path::PathBuf>,
    /// Runtime-mutable retention settings for both recording axes (ADR-056).
    /// `None` when recording is off — `/config/retention` then answers 503, same
    /// as `/timeline`. The write path is Administrator-gated.
    retention: Option<Arc<crate::retention_config::RetentionConfig>>,
    /// Into the tick task: `POST /orders` submits a console order over this,
    /// reaching the same decision core the gRPC surface does.
    commands: mpsc::Sender<ServerCommand>,
    /// Where `POST /orders` writes an order before handing it on (ADR-077).
    intake: crate::ledger::Intake,
    /// This run: `GET /status`, and `POST /orders` closed before the handover.
    run: RunInfo,
}

/// This fleet run as the REST surface reports it.
#[derive(Clone)]
pub struct RunInfo {
    /// Boot phase and service, as of the last tick.
    pub status: watch::Receiver<crate::runtime::RunState>,
    /// The run's epoch.
    pub epoch: Uuid,
    /// The run's offline threshold: `/config/comms`.
    pub comms: Arc<crate::comms_config::CommsConfig>,
    /// The run's software-update time limit: `/config/sw-update`.
    pub sw_update: Arc<crate::sw_update_config::SwUpdateConfig>,
    /// The run's drive-stall limit: `/config/drive-stall`.
    pub drive_stall: Arc<crate::drive_stall_config::DriveStallConfig>,
    /// How the run's robots fetch a reserved layout: `/config/layout-rollout`.
    pub layout_rollout: Arc<crate::layout_rollout_config::LayoutRolloutConfig>,
    /// The run's robot clock thresholds: `/config/clock-tolerance`.
    pub clock_tolerance: Arc<crate::clock_tolerance_config::ClockToleranceConfig>,
    /// The run's live-order guard: `/config/intake`.
    pub intake_config: Arc<crate::intake_config::IntakeConfig>,
    /// The run's network limits: `/config/network`.
    pub network_config: Arc<crate::network_config::NetworkConfig>,
    /// The run's order retention: `/config/retention`.
    pub order_retention: Arc<crate::order_retention_config::OrderRetentionConfig>,
    /// The run's emergency stops: `/estop/release`, `/estop/resume` and
    /// `/robots/{id}/estop`.
    pub estop_latch: Arc<crate::estop_latch::EstopLatch>,
    /// The furthest sim time (ms) the run has ticked to: which run a rewind
    /// window's sim time names.
    pub reached_ms: Arc<std::sync::atomic::AtomicU64>,
    /// The run's wall-to-sim clock: which run and sim time a rewind window's
    /// wall time names.
    pub clock: Arc<crate::replay::RunClock>,
    /// How far the order-event stream is behind the ledger, when the run copies
    /// one: `/status`.
    pub stream_lag: Option<Arc<crate::ledger_stream::StreamLag>>,
    /// The run's signal map: `/signal`.
    pub signal_map: Arc<crate::signal_map::store::SignalMap>,
}

impl Default for RunInfo {
    /// A run in service from the start, as a fleet without a boot sequence is.
    fn default() -> Self {
        let (_, status) = watch::channel(crate::runtime::RunState::default());
        Self {
            status,
            epoch: Uuid::nil(),
            comms: Arc::default(),
            sw_update: Arc::default(),
            drive_stall: Arc::default(),
            layout_rollout: Arc::default(),
            clock_tolerance: Arc::default(),
            intake_config: Arc::default(),
            network_config: Arc::default(),
            order_retention: Arc::default(),
            estop_latch: Arc::default(),
            reached_ms: Arc::default(),
            clock: Arc::default(),
            stream_lag: None,
            signal_map: Arc::new(crate::signal_map::store::SignalMap::new(
                crate::signal_map::store::SignalSettings::default(),
                watch::channel(None).1,
            )),
        }
    }
}

/// Build the axum router: `GET /ws` (the fanout endpoint), the replay reads
/// `GET /rewind/manifest` and `GET /rewind/window` (ADR-042), the ops-history
/// reads under `/timeline`, `GET`/`PUT` of the settings under `/config`, and
/// `POST /orders`,
/// which writes each order through `intake` before the tick takes it.
/// There is no whole-history read: a request that could haul the entire
/// recording is not expressible in the contract.
///
/// `auth` verifies every handshake and every REST request (ADR-029). It is a
/// required argument rather than an `Option`, so there is no code path —
/// production or test — that serves any surface unauthenticated.
/// `replay.stream` is the same event stream the tick loop publishes to; without one, windows
/// have no live tail. Responses are compression-negotiated (gzip/zstd):
/// repeated full-frame JSON shrinks ~20:1, the transport-side twin of the
/// recorder's chunk compression.
#[allow(clippy::too_many_lines)] // RATIONALE: the route table is one linear builder
pub fn ws_router(
    frames: broadcast::Sender<Arc<str>>,
    auth: Arc<WsAuth>,
    replay: ReplaySources,
    commands: mpsc::Sender<ServerCommand>,
    intake: crate::ledger::Intake,
    run: RunInfo,
) -> Router {
    Router::new()
        .route("/ws", get(ws_handler))
        .route("/status", get(status_handler).options(rewind_preflight))
        .route(
            "/estop/release",
            post(estop_api::release_handler).options(orders_preflight),
        )
        .route(
            "/estop/resume",
            post(estop_api::resume_handler).options(orders_preflight),
        )
        .route(
            "/robots/{id}/estop",
            post(estop_api::stop_robot_handler).options(orders_preflight),
        )
        .route(
            "/rewind/manifest",
            get(rewind_manifest_handler).options(rewind_preflight),
        )
        .route(
            "/rewind/window",
            get(rewind_window_handler).options(rewind_preflight),
        )
        .route(
            "/rewind/marks",
            get(rewind_marks_handler).options(rewind_preflight),
        )
        .route(
            "/timeline/summary",
            get(timeline_summary_handler).options(rewind_preflight),
        )
        .route(
            "/timeline/list",
            get(timeline_list_handler).options(rewind_preflight),
        )
        .route(
            "/timeline/throughput",
            get(timeline_throughput_handler).options(rewind_preflight),
        )
        .route(
            "/config/retention",
            get(config_retention_get_handler)
                .put(config_retention_put_handler)
                .options(retention_preflight),
        )
        .route(
            "/config/comms",
            get(config_comms_get_handler)
                .put(config_comms_put_handler)
                .options(retention_preflight),
        )
        .route(
            "/config/sw-update",
            get(config_sw_update_get_handler)
                .put(config_sw_update_put_handler)
                .options(retention_preflight),
        )
        .route(
            "/policy/applied",
            get(policy_applied_handler).options(retention_preflight),
        )
        .route(
            "/config/drive-stall",
            get(config_drive_stall_get_handler)
                .put(config_drive_stall_put_handler)
                .options(retention_preflight),
        )
        .route(
            "/config/layout-rollout",
            get(config_layout_rollout_get_handler)
                .put(config_layout_rollout_put_handler)
                .options(retention_preflight),
        )
        .route(
            "/config/clock-tolerance",
            get(config_clock_tolerance_get_handler)
                .put(config_clock_tolerance_put_handler)
                .options(retention_preflight),
        )
        .route(
            "/config/intake",
            get(config_intake_get_handler)
                .put(config_intake_put_handler)
                .options(retention_preflight),
        )
        .route(
            "/config/network",
            get(config_network_get_handler)
                .put(config_network_put_handler)
                .options(retention_preflight),
        )
        .route(
            "/orders",
            post(submit_order_handler).options(orders_preflight),
        )
        .route(
            "/missions/held",
            get(held_missions_handler).options(world_preflight),
        )
        .route(
            "/orders/endings",
            get(order_endings_handler).options(world_preflight),
        )
        .route(
            "/signal/cells",
            get(signal_api::cells_handler).options(rewind_preflight),
        )
        .route(
            "/signal/zones",
            get(signal_api::zones_handler).options(rewind_preflight),
        )
        .route(
            "/signal/drops",
            get(signal_api::drops_handler).options(rewind_preflight),
        )
        .route(
            "/missions/{id}/hold",
            post(hold_mission_handler).options(world_preflight),
        )
        .route(
            "/missions/{id}/resume",
            post(resume_held_handler).options(orders_preflight),
        )
        .route(
            "/missions/{id}/payload-id",
            post(enter_payload_id_handler).options(orders_preflight),
        )
        .route(
            "/missions/{id}/settle",
            post(settle_held_handler).options(orders_preflight),
        )
        .route(
            "/robots/{id}/payload",
            post(settle_payload_handler).options(orders_preflight),
        )
        .route(
            "/robots/{id}/drive-limits",
            get(drive_limits_handler).options(world_preflight),
        )
        .route(
            "/robots/{id}/settings",
            get(robot_settings_handler).options(world_preflight),
        )
        .route(
            "/doors/{id}/closed",
            post(confirm_door_closed_handler).options(orders_preflight),
        )
        .route(
            "/robots/{id}/breaker/release",
            post(release_breaker_handler).options(orders_preflight),
        )
        .route(
            "/robots/{id}/pose",
            post(send_pose_handler).options(orders_preflight),
        )
        .route(
            "/missions/{id}/redirect",
            post(redirect_held_handler).options(orders_preflight),
        )
        .route(
            "/orders/unreadable",
            get(unreadable_orders_handler).options(world_preflight),
        )
        .route(
            "/orders/{id}/settle-unreadable",
            post(settle_unreadable_handler).options(orders_preflight),
        )
        .route(
            "/orders/{id}/priority",
            post(change_order_priority_handler).options(orders_preflight),
        )
        .route("/world", get(world_get_handler).options(world_preflight))
        .route(
            "/world/withdraw",
            post(world_withdraw_handler).options(world_preflight),
        )
        .layer(map_response(json_errors))
        .layer(map_response(readable_errors))
        .layer(tower_http::compression::CompressionLayer::new())
        .with_state(WsState {
            frames,
            auth,
            stream: replay.stream,
            live_since_wall_ms: replay.live_since_wall_ms,
            rewind_dir: replay.segments,
            first_segment_seq: replay.first_segment_seq,
            timeline_db: replay.timeline_db,
            retention: replay.retention,
            commands,
            intake,
            run,
        })
}

/// `GET /status` — where this run stands in its boot sequence. Any
/// access token reads; the host's agent and a clustering monitor watch it.
async fn status_handler(State(state): State<WsState>, headers: HeaderMap) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    if let Err(e) = state.auth.authenticate_bearer(authorization) {
        return token_refused(e);
    }
    let run = state.run.status.borrow().clone();
    with_cors(
        axum::Json(crate::wire::FleetRunStatus {
            phase: run.phase,
            epoch: state.run.epoch.to_string(),
            host: crate::ledger::host_name(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            serving_solution: run.serving_solution,
            handover_overdue: run.handover_overdue,
            active_alarms: run.active_alarms,
            active_alarms_by_grade: run.active_alarms_by_grade,
            ledger_stalled: run.ledger_stalled,
            estop_latched: run.estop_latched,
            estop_latch_unread: run.estop_latch_unread,
            unsent_order_events: state.run.stream_lag.as_ref().and_then(|lag| lag.unsent()),
            oldest_unsent_order_event_age_ms: state
                .run
                .stream_lag
                .as_ref()
                .and_then(|lag| lag.oldest_unsent_age())
                .map(|age| u64::try_from(age.as_millis()).unwrap_or(u64::MAX)),
            pair_settings: crate::lease::running_settings().into(),
        })
        .into_response(),
    )
}

/// Hand the ledger what the commands and ticks since the last offer changed:
/// the robots' payload memory, the orders waiting raised, the payloads put away,
/// then the order rows, which mark the tick's end.
fn offer_tick(
    outbox: &mut crate::ledger_outbox::OutboxHandle,
    runtime: &mut crate::runtime::FleetRuntime,
) {
    let offer = runtime.ledger_offer(|stamps| outbox.wants(stamps));
    outbox.offer_stamped(offer);
}

/// Hand the ledger writer the changes ending orders made to the robots'
/// payload memory since the last call, oldest first.
fn hand_over_payload_marks(
    outbox: &mut crate::ledger_outbox::OutboxHandle,
    runtime: &mut crate::runtime::FleetRuntime,
) {
    for mark in runtime.take_payload_marks() {
        outbox.payload(mark.into());
    }
}

/// CORS for the REST routes — the console is served from another origin (vite
/// dev / the Solution host) and, unlike the WebSocket handshake, a cross-origin
/// `fetch` is blocked without these headers. `*` is safe here: auth rides an
/// explicit bearer header (no cookies), so there is no ambient credential for
/// a foreign page to ride on.
fn with_cors(mut response: AxumResponse) -> AxumResponse {
    response.headers_mut().insert(
        axum::http::header::ACCESS_CONTROL_ALLOW_ORIGIN,
        axum::http::HeaderValue::from_static("*"),
    );
    response
}

/// Lets the console, served from another origin, read an error no handler answered.
async fn readable_errors(answer: AxumResponse) -> AxumResponse {
    let status = answer.status();
    if status.is_client_error() || status.is_server_error() {
        with_cors(answer)
    } else {
        answer
    }
}

/// An error answered as the error body under `status`, readable by the console.
/// Every refusal of the REST surface goes out through here.
fn refuse(status: StatusCode, body: ErrorBody) -> AxumResponse {
    with_cors(probe_rest::response(status, body))
}

/// The 401 of a missing or refused access token.
fn token_refused(error: WsAuthError) -> AxumResponse {
    refuse(
        StatusCode::UNAUTHORIZED,
        ErrorBody::coded(codes::TOKEN_REFUSED, error.as_str()),
    )
}

/// The 403 of an act below Administrator.
fn administrator_required(sentence: &str) -> AxumResponse {
    refuse(
        StatusCode::FORBIDDEN,
        ErrorBody::coded(codes::ADMINISTRATOR_REQUIRED, sentence),
    )
}

/// The 503 of a fleet loop that takes no command or drops its reply.
fn not_answering(sentence: &str) -> AxumResponse {
    refuse(
        StatusCode::SERVICE_UNAVAILABLE,
        ErrorBody::coded(codes::NOT_ANSWERING, sentence),
    )
}

/// The 500 of a read that failed, its cause in the log.
fn read_failed(sentence: &str) -> AxumResponse {
    refuse(StatusCode::INTERNAL_SERVER_ERROR, ErrorBody::new(sentence))
}

/// Preflight for the bearer-authenticated read routes: the `Authorization`
/// header makes the browser preflight the request. Allows `GET` only.
async fn rewind_preflight() -> AxumResponse {
    with_cors(
        (
            StatusCode::NO_CONTENT,
            [
                ("access-control-allow-methods", "GET, OPTIONS"),
                ("access-control-allow-headers", "authorization"),
            ],
        )
            .into_response(),
    )
}

/// `/world` preflight — the console reads it and withdraws with a cross-origin
/// `POST`, both carrying the bearer header.
async fn world_preflight() -> AxumResponse {
    with_cors(
        (
            StatusCode::NO_CONTENT,
            [
                ("access-control-allow-methods", "GET, POST, OPTIONS"),
                ("access-control-allow-headers", "authorization"),
            ],
        )
            .into_response(),
    )
}

/// `GET /policy/applied` — the site's policy as the fleet acts on it now, where
/// it came from, and the deployment's route-cost values. Any access token reads.
async fn policy_applied_handler(State(state): State<WsState>, headers: HeaderMap) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    if let Err(e) = state.auth.authenticate_bearer(authorization) {
        return token_refused(e);
    }
    let (tx, rx) = oneshot::channel();
    if state
        .commands
        .send(ServerCommand::PolicyApplied { reply: tx })
        .await
        .is_err()
    {
        return not_answering("fleet loop is not running");
    }
    match rx.await {
        Ok(body) => with_cors(axum::Json(body).into_response()),
        Err(_) => not_answering("fleet loop is not running"),
    }
}

/// `GET /missions/held` — the missions held because their robot may carry the
/// payload. Any access token reads.
async fn held_missions_handler(State(state): State<WsState>, headers: HeaderMap) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    if let Err(e) = state.auth.authenticate_bearer(authorization) {
        return token_refused(e);
    }
    let (tx, rx) = oneshot::channel();
    if state
        .commands
        .send(ServerCommand::HeldMissions { reply: tx })
        .await
        .is_err()
    {
        return not_answering("fleet loop is not running");
    }
    match rx.await {
        Ok(held) => with_cors(axum::Json(held).into_response()),
        Err(_) => not_answering("fleet loop is not running"),
    }
}

/// `GET /orders/endings` query.
#[derive(Debug, serde::Deserialize)]
struct EndingsQuery {
    /// Days back from now; 7 when absent, at most the ledger's default
    /// retention.
    days: Option<u32>,
}

/// Serve `GET /orders/endings` (TASK-169): how orders ended over the last
/// `days`, and people's acts on held orders, counted from the order ledger.
/// Any access token. `503` when the ledger is off or not reached.
async fn order_endings_handler(
    State(state): State<WsState>,
    Query(query): Query<EndingsQuery>,
    headers: HeaderMap,
) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    if let Err(e) = state.auth.authenticate_bearer(authorization) {
        return token_refused(e);
    }
    let days = query
        .days
        .unwrap_or(7)
        .clamp(1, crate::ledger::DEFAULT_RETENTION_DAYS);
    let crate::ledger::Intake::Ledger(ledger) = state.intake.current() else {
        return refuse(
            StatusCode::SERVICE_UNAVAILABLE,
            ErrorBody::coded(codes::LEDGER_NOT_REACHED, "the order ledger is not reached"),
        );
    };
    let (endings, acts) = match ledger.ending_tally(days).await {
        Ok(tally) => tally,
        Err(e) => {
            tracing::warn!("/orders/endings query failed: {e}");
            return read_failed("query failed");
        }
    };
    let held_since_ms = match ledger.held_since_ms().await {
        Ok(ms) => u64::try_from(ms).unwrap_or(0),
        Err(e) => {
            tracing::warn!("/orders/endings held range query failed: {e}");
            return read_failed("query failed");
        }
    };
    let count = |n: i64| u64::try_from(n).unwrap_or(0);
    let act = |kind: &str| match kind {
        crate::ledger::EVENT_PAYLOAD_HELD => "held",
        crate::ledger::EVENT_PAYLOAD_RESUMED => "resumed",
        crate::ledger::EVENT_PAYLOAD_SETTLED => "settled",
        _ => "redirected",
    };
    let body = crate::wire::OrderEndingTally {
        days,
        held_since_ms,
        endings: endings
            .into_iter()
            .map(|e| crate::wire::OrderEndingCount {
                state: e.state,
                end_reason: e.end_reason,
                cancel_kind: e.cancel_kind,
                payload: e.payload,
                orders: count(e.orders),
            })
            .collect(),
        acts: acts
            .into_iter()
            .map(|a| crate::wire::HeldActCount {
                act: act(&a.kind).to_owned(),
                cause: a.cause,
                count: count(a.acts),
            })
            .collect(),
    };
    with_cors(axum::Json(body).into_response())
}

/// The answer to a resume or settle the core refused.
fn hold_refusal(error: crate::payload_hold::HoldError) -> AxumResponse {
    use crate::payload_hold::HoldError;
    let (status, code) = match error {
        HoldError::NotHeld => (StatusCode::NOT_FOUND, codes::MISSION_NOT_HELD),
        HoldError::NotResumable => (StatusCode::CONFLICT, codes::MISSION_NOT_RESUMABLE),
        HoldError::PayloadMismatched => (StatusCode::CONFLICT, codes::PAYLOAD_MISMATCHED),
        HoldError::PayloadUnread => (StatusCode::CONFLICT, codes::PAYLOAD_ID_UNREAD),
        HoldError::NoIdAwaited => (StatusCode::CONFLICT, codes::NO_PAYLOAD_ID_AWAITED),
        HoldError::PayloadNotAboard => (StatusCode::CONFLICT, codes::PAYLOAD_NOT_ABOARD),
        HoldError::PayloadReadAboard => (StatusCode::CONFLICT, codes::PAYLOAD_READ_ABOARD),
        HoldError::NotMidway => (StatusCode::CONFLICT, codes::TRANSFER_NOT_MIDWAY),
        HoldError::NotRedirectable => (StatusCode::CONFLICT, codes::MISSION_NOT_REDIRECTABLE),
        HoldError::UnknownPlace => (StatusCode::BAD_REQUEST, codes::UNKNOWN_PLACE),
        HoldError::NotConfirmedAboard => {
            (StatusCode::CONFLICT, codes::PAYLOAD_NOT_CONFIRMED_ABOARD)
        }
        HoldError::CannotPutDownThere => (StatusCode::CONFLICT, codes::CANNOT_PUT_DOWN_THERE),
        HoldError::RobotStandsForAnother => (StatusCode::CONFLICT, codes::ROBOT_STANDS_FOR_ANOTHER),
    };
    refuse(status, ErrorBody::coded(code, error.to_string()))
}

/// How long an answer to a held-mission act waits for the ledger to commit it.
const ACT_RECORDED_WITHIN: Duration = Duration::from_secs(5);

/// The ledger record of an act by `claims`, and where to hear it committed;
/// neither when this fleet keeps no ledger.
fn act_record(
    intake: &crate::ledger::Intake,
    claims: &crate::ws_auth::Claims,
) -> (Option<ActRecord>, Option<oneshot::Receiver<()>>) {
    if !matches!(
        intake,
        crate::ledger::Intake::Ledger(_) | crate::ledger::Intake::Connecting(_)
    ) {
        return (None, None);
    }
    let (done, recorded) = oneshot::channel();
    let actor = Some(crate::ledger::Actor {
        sub: claims.sub.to_string(),
        role: claims.role.clone(),
    });
    (Some(ActRecord { actor, done }), Some(recorded))
}

/// 200 once the ledger holds the act on `id` (a mission or an order). 202
/// when it does not within [`ACT_RECORDED_WITHIN`]: the act is carried out and
/// its record follows once the ledger takes it.
async fn recorded_status(recorded: Option<oneshot::Receiver<()>>, id: Uuid) -> StatusCode {
    let Some(recorded) = recorded else {
        return StatusCode::OK;
    };
    if matches!(
        tokio::time::timeout(ACT_RECORDED_WITHIN, recorded).await,
        Ok(Ok(()))
    ) {
        StatusCode::OK
    } else {
        tracing::warn!("{id}: the act is carried out, but the ledger has not recorded it yet");
        StatusCode::ACCEPTED
    }
}

/// `POST /missions/{id}/hold` — a person has work held whose payload is, or may be, aboard
/// a robot that is not at it: nobody else may end its order, and held it is resumed, sent
/// elsewhere or settled. Where a robot not heard meanwhile comes back with the drop done, the
/// order ends all the same as failed (`held_by_person`), its payload at the destination. Any
/// access token.
async fn hold_mission_handler(
    State(state): State<WsState>,
    axum::extract::Path(mission_id): axum::extract::Path<Uuid>,
    headers: HeaderMap,
) -> AxumResponse {
    use crate::payload_hold::HoldRefusal;
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    let claims = match state.auth.authenticate_bearer(authorization) {
        Ok(claims) => claims,
        Err(e) => return token_refused(e),
    };
    let (record, recorded) = act_record(&state.intake, &claims);
    let (tx, rx) = oneshot::channel();
    let asked = ServerCommand::HoldMission {
        mission_id,
        record,
        reply: tx,
    };
    if state.commands.send(asked).await.is_err() {
        return not_answering("fleet loop is not running");
    }
    match rx.await {
        Ok(Ok(HeldAct { result: robot, .. })) => {
            let status = recorded_status(recorded, mission_id).await;
            let robot_id = robot.to_string();
            let body = crate::wire::MissionPutOnHold { robot_id };
            with_cors((status, axum::Json(body)).into_response())
        }
        Ok(Err(refusal)) => {
            let (status, code) = match refusal {
                HoldRefusal::Unknown => (StatusCode::NOT_FOUND, codes::UNKNOWN_MISSION),
                HoldRefusal::AlreadyHeld => (StatusCode::CONFLICT, codes::MISSION_ALREADY_HELD),
                HoldRefusal::BeingCancelled => {
                    (StatusCode::CONFLICT, codes::MISSION_BEING_CANCELLED)
                }
                HoldRefusal::NothingAboard => {
                    (StatusCode::CONFLICT, codes::MISSION_WITHOUT_PAYLOAD)
                }
                HoldRefusal::AtWork => (StatusCode::CONFLICT, codes::MISSION_UNDER_WAY),
            };
            refuse(status, ErrorBody::coded(code, refusal.to_string()))
        }
        Err(_) => not_answering("fleet loop is not running"),
    }
}

/// `POST /missions/{id}/resume` — the payload is still aboard: the same robot
/// carries on from the leg that stopped, and its circuit breaker is cleared. The
/// body, which may be left out, says where a person found the payload of a failed
/// pick or drop. Any access token.
async fn resume_held_handler(
    State(state): State<WsState>,
    axum::extract::Path(mission_id): axum::extract::Path<Uuid>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    let claims = match state.auth.authenticate_bearer(authorization) {
        Ok(claims) => claims,
        Err(e) => return token_refused(e),
    };
    // Read by hand: `Option<Json>` refuses an empty body sent with a content type.
    let said = (!body.is_empty())
        .then(|| serde_json::from_slice::<Option<crate::wire::ResumeHeldMission>>(&body));
    let found = match said.transpose() {
        Ok(said) => said.flatten().and_then(|said| said.payload),
        Err(e) => return refuse(StatusCode::BAD_REQUEST, ErrorBody::new(e.to_string())),
    };
    let (record, recorded) = act_record(&state.intake, &claims);
    let (tx, rx) = oneshot::channel();
    if state
        .commands
        .send(ServerCommand::ResumeHeld {
            mission_id,
            found,
            record,
            reply: tx,
        })
        .await
        .is_err()
    {
        return not_answering("fleet loop is not running");
    }
    match rx.await {
        Ok(Ok(HeldAct { result: robot, .. })) => with_cors(
            (
                recorded_status(recorded, mission_id).await,
                axum::Json(crate::wire::HeldMissionResumed {
                    robot_id: robot.to_string(),
                }),
            )
                .into_response(),
        ),
        Ok(Err(e)) => hold_refusal(e),
        Err(_) => not_answering("fleet loop is not running"),
    }
}

/// `POST /missions/{id}/payload-id` — which payload a person found aboard, where
/// reading it failed. The order's own, or any where it names none, has the work go
/// on; another is a mismatch. The same entered again does nothing more. Any access
/// token.
async fn enter_payload_id_handler(
    State(state): State<WsState>,
    axum::extract::Path(mission_id): axum::extract::Path<Uuid>,
    headers: HeaderMap,
    body: Result<axum::Json<crate::wire::EnterPayloadId>, axum::extract::rejection::JsonRejection>,
) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    let claims = match state.auth.authenticate_bearer(authorization) {
        Ok(claims) => claims,
        Err(e) => return token_refused(e),
    };
    let axum::Json(body) = match body {
        Ok(body) => body,
        Err(e) => return refuse(StatusCode::BAD_REQUEST, ErrorBody::new(e.body_text())),
    };
    let payload_id = match probe_fleet_interface::payload_identifier(&body.payload_id) {
        Ok(Some(id)) => id.to_owned(),
        Ok(None) => {
            return refuse(
                StatusCode::BAD_REQUEST,
                ErrorBody::new("enter the identifier"),
            );
        }
        Err(e) => return refuse(StatusCode::BAD_REQUEST, ErrorBody::new(e)),
    };
    let (record, recorded) = act_record(&state.intake, &claims);
    let (tx, rx) = oneshot::channel();
    if state
        .commands
        .send(ServerCommand::EnterPayloadId {
            mission_id,
            payload_id,
            record,
            by: claims.sub.to_string(),
            reply: tx,
        })
        .await
        .is_err()
    {
        return not_answering("fleet loop is not running");
    }
    match rx.await {
        Ok(Ok(HeldAct { result, .. })) => {
            let status = if result.repeated {
                StatusCode::OK
            } else {
                recorded_status(recorded, mission_id).await
            };
            let body = crate::wire::HeldMissionResumed {
                robot_id: result.robot.to_string(),
            };
            with_cors((status, axum::Json(body)).into_response())
        }
        Ok(Err(e)) => hold_refusal(e),
        Err(_) => not_answering("fleet loop is not running"),
    }
}

/// `POST /missions/{id}/redirect` — the payload is still aboard and goes to
/// another place: the same robot drives there and its circuit breaker is
/// cleared; on arrival the order ends as a settlement there would end it. Any
/// access token.
async fn redirect_held_handler(
    State(state): State<WsState>,
    axum::extract::Path(mission_id): axum::extract::Path<Uuid>,
    headers: HeaderMap,
    body: Result<
        axum::Json<crate::wire::RedirectHeldMission>,
        axum::extract::rejection::JsonRejection,
    >,
) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    let claims = match state.auth.authenticate_bearer(authorization) {
        Ok(claims) => claims,
        Err(e) => return token_refused(e),
    };
    let axum::Json(body) = match body {
        Ok(body) => body,
        Err(e) => return refuse(StatusCode::BAD_REQUEST, ErrorBody::new(e.body_text())),
    };
    let place = body.place.trim().to_owned();
    if place.is_empty() {
        return refuse(StatusCode::BAD_REQUEST, ErrorBody::new("name the place"));
    }
    let (record, recorded) = act_record(&state.intake, &claims);
    let (tx, rx) = oneshot::channel();
    if state
        .commands
        .send(ServerCommand::RedirectHeld {
            mission_id,
            place,
            record,
            by: claims.sub.to_string(),
            reply: tx,
        })
        .await
        .is_err()
    {
        return not_answering("fleet loop is not running");
    }
    match rx.await {
        Ok(Ok(HeldAct { result: robot, .. })) => with_cors(
            (
                recorded_status(recorded, mission_id).await,
                axum::Json(crate::wire::HeldMissionResumed {
                    robot_id: robot.to_string(),
                }),
            )
                .into_response(),
        ),
        Ok(Err(e)) => hold_refusal(e),
        Err(_) => not_answering("fleet loop is not running"),
    }
}

/// `POST /missions/{id}/settle` — a person says where the payload went; the
/// mission's order ends and the robot is free. Any access token.
async fn settle_held_handler(
    State(state): State<WsState>,
    axum::extract::Path(mission_id): axum::extract::Path<Uuid>,
    headers: HeaderMap,
    body: Result<
        axum::Json<crate::wire::SettleHeldMission>,
        axum::extract::rejection::JsonRejection,
    >,
) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    let claims = match state.auth.authenticate_bearer(authorization) {
        Ok(claims) => claims,
        Err(e) => return token_refused(e),
    };
    let settlement = match settlement_of(body) {
        Ok(settlement) => settlement,
        Err(refusal) => return refusal,
    };
    let (record, recorded) = act_record(&state.intake, &claims);
    let (tx, rx) = oneshot::channel();
    if state
        .commands
        .send(ServerCommand::SettleHeld {
            mission_id,
            settlement,
            record,
            reply: tx,
        })
        .await
        .is_err()
    {
        return not_answering("fleet loop is not running");
    }
    match rx.await {
        Ok(Ok(HeldAct { result: place, .. })) => with_cors(
            (
                recorded_status(recorded, mission_id).await,
                axum::Json(crate::wire::HeldMissionSettled {
                    place: (&place).into(),
                }),
            )
                .into_response(),
        ),
        Ok(Err(e)) => hold_refusal(e),
        Err(_) => not_answering("fleet loop is not running"),
    }
}

/// `GET /robots/{id}/drive-limits` — the limits the robot drives by now, each
/// axis with what set it, as it last reported them. Any access token. Read on
/// demand rather than carried on every fanout frame: the console asks while a
/// robot's card is open. See ADR-099.
async fn drive_limits_handler(
    State(state): State<WsState>,
    axum::extract::Path(robot_id): axum::extract::Path<Uuid>,
    headers: HeaderMap,
) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    if let Err(e) = state.auth.authenticate_bearer(authorization) {
        return token_refused(e);
    }
    let (tx, rx) = oneshot::channel();
    if state
        .commands
        .send(ServerCommand::DriveLimits {
            robot_id,
            reply: tx,
        })
        .await
        .is_err()
    {
        return not_answering("fleet loop is not running");
    }
    match rx.await {
        Ok(Some(read)) => with_cors(
            axum::Json(crate::wire::RobotDriveLimits {
                robot_id,
                reported: read
                    .reported
                    .as_ref()
                    .map(crate::wire::DriveLimitsLive::from_report),
                hardware: read
                    .hardware
                    .as_ref()
                    .map(crate::wire::AxisCeilingLive::list),
            })
            .into_response(),
        ),
        Ok(None) => refuse(
            StatusCode::NOT_FOUND,
            ErrorBody::coded(codes::UNKNOWN_ROBOT, "no such robot in this fleet"),
        ),
        Err(_) => not_answering("fleet loop is not running"),
    }
}

/// `GET /robots/{id}/settings` — what the fleet hands the robot of its model's
/// settings and what the robot makes of them. Any access token. Read on demand, as the
/// drive limits are. See ADR-088.
async fn robot_settings_handler(
    State(state): State<WsState>,
    axum::extract::Path(robot_id): axum::extract::Path<Uuid>,
    headers: HeaderMap,
) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    if let Err(e) = state.auth.authenticate_bearer(authorization) {
        return token_refused(e);
    }
    let (tx, rx) = oneshot::channel();
    let asked = ServerCommand::RobotSettings {
        robot_id,
        reply: tx,
    };
    if state.commands.send(asked).await.is_err() {
        return not_answering("fleet loop is not running");
    }
    match rx.await {
        Ok(Some(read)) => with_cors(axum::Json(read).into_response()),
        Ok(None) => refuse(
            StatusCode::NOT_FOUND,
            ErrorBody::coded(codes::UNKNOWN_ROBOT, "no such robot in this fleet"),
        ),
        Err(_) => not_answering("fleet loop is not running"),
    }
}

/// `POST /robots/{id}/payload` — a person says whether a payload is aboard
/// the robot: for a robot with no load sensor, the only way the fleet forgets
/// one, and for one whose sensor and the fleet's memory disagree, how they are
/// put back in line. Refused while the robot has work under way or held, of one slot only
/// for the work whose payload is there. Any access token. See ADR-035 Amendment 2.
async fn settle_payload_handler(
    State(state): State<WsState>,
    axum::extract::Path(robot_id): axum::extract::Path<Uuid>,
    headers: HeaderMap,
    body: Result<
        axum::Json<crate::wire::SettleRobotPayload>,
        axum::extract::rejection::JsonRejection,
    >,
) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    let claims = match state.auth.authenticate_bearer(authorization) {
        Ok(claims) => claims,
        Err(e) => return token_refused(e),
    };
    let crate::wire::SettleRobotPayload { aboard, slot } = match body {
        Ok(axum::Json(body)) => body,
        Err(e) => return refuse(StatusCode::BAD_REQUEST, ErrorBody::new(e.body_text())),
    };
    let (record, recorded) = act_record(&state.intake, &claims);
    let (tx, rx) = oneshot::channel();
    if state
        .commands
        .send(ServerCommand::SettlePayload {
            robot_id,
            slot: slot.clone(),
            aboard,
            record,
            reply: tx,
        })
        .await
        .is_err()
    {
        return not_answering("fleet loop is not running");
    }
    match rx.await {
        Ok(Ok(aboard)) => with_cors(
            (
                recorded_status(recorded, robot_id).await,
                axum::Json(crate::wire::RobotPayloadSettled { aboard, slot }),
            )
                .into_response(),
        ),
        Ok(Err(e @ crate::runtime::SettlePayloadError::UnknownRobot)) => refuse(
            StatusCode::NOT_FOUND,
            ErrorBody::coded(codes::UNKNOWN_ROBOT, e.to_string()),
        ),
        Ok(Err(e @ crate::runtime::SettlePayloadError::UnknownSlot)) => refuse(
            StatusCode::BAD_REQUEST,
            ErrorBody::coded(codes::UNKNOWN_SLOT, e.to_string()),
        ),
        Ok(Err(crate::runtime::SettlePayloadError::Busy(busy))) => refuse(
            StatusCode::CONFLICT,
            ErrorBody::coded(busy.code(), busy.to_string()),
        ),
        Err(_) => not_answering("fleet loop is not running"),
    }
}

/// `POST /robots/{id}/breaker/release` — a person who has seen to why a robot
/// kept failing its work releases its tripped circuit breaker: it is offered
/// work again, pinned work to it included, and its
/// `robot_circuit_breaker_tripped` alarm clears. A robot whose place is not believed
/// until a person has seen to it, or that was stopped for moving with no order, is let
/// go by the same word. Any access token, as resuming
/// a held mission, which releases it too. Who released it goes into the fleet
/// database. 409 when nothing of these holds the robot; 202 when it is released but
/// the record is not written (no database, or it did not take it).
async fn release_breaker_handler(
    State(state): State<WsState>,
    axum::extract::Path(robot_id): axum::extract::Path<Uuid>,
    headers: HeaderMap,
) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    let claims = match state.auth.authenticate_bearer(authorization) {
        Ok(claims) => claims,
        Err(e) => return token_refused(e),
    };
    let (tx, rx) = oneshot::channel();
    if state
        .commands
        .send(ServerCommand::ReleaseBreaker {
            robot_id,
            reply: tx,
        })
        .await
        .is_err()
    {
        return not_answering("fleet loop is not running");
    }
    match rx.await {
        Ok(Ok(released)) => {
            let crate::runtime::Released { failures, held_for } = released;
            tracing::warn!(robot = %robot_id, failures, ?held_for, sub = %claims.sub, role = %claims.role, "a person released a robot");
            let actor = crate::ledger::Actor {
                sub: claims.sub.to_string(),
                role: claims.role.clone(),
            };
            let recorded = match state.intake.current() {
                crate::ledger::Intake::Ledger(ledger) => {
                    match ledger
                        .record_breaker_release(robot_id, failures, &held_for, &actor)
                        .await
                    {
                        Ok(()) => true,
                        Err(e) => {
                            tracing::warn!(robot = %robot_id, error = %e, "the breaker's release is not recorded");
                            false
                        }
                    }
                }
                _ => false,
            };
            let status = if recorded {
                StatusCode::OK
            } else {
                StatusCode::ACCEPTED
            };
            with_cors(
                (
                    status,
                    axum::Json(crate::wire::BreakerReleased { robot_id, failures }),
                )
                    .into_response(),
            )
        }
        Ok(Err(e @ crate::runtime::ReleaseBreakerError::UnknownRobot)) => refuse(
            StatusCode::NOT_FOUND,
            ErrorBody::coded(codes::UNKNOWN_ROBOT, e.to_string()),
        ),
        Ok(Err(e @ crate::runtime::ReleaseBreakerError::NotTripped)) => refuse(
            StatusCode::CONFLICT,
            ErrorBody::coded(codes::BREAKER_NOT_TRIPPED, e.to_string()),
        ),
        Ok(Err(e @ crate::runtime::ReleaseBreakerError::NotTaken)) => refuse(
            StatusCode::SERVICE_UNAVAILABLE,
            ErrorBody::coded(codes::RELEASE_NOT_TAKEN, e.to_string()),
        ),
        Err(_) => not_answering("fleet loop is not running"),
    }
}

/// `POST /robots/{id}/pose` — a person says where a robot stands, and the fleet passes it
/// on: whether to take it is the robot's to decide. Any access token, as releasing the
/// robot's breaker. Answered at once with the request's id; what the robot says to it rides
/// its frame (`pose_request`) and goes into the operations history. See ADR-011.
async fn send_pose_handler(
    State(state): State<WsState>,
    axum::extract::Path(robot_id): axum::extract::Path<Uuid>,
    headers: HeaderMap,
    body: Result<axum::Json<crate::wire::SendRobotPose>, axum::extract::rejection::JsonRejection>,
) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    let claims = match state.auth.authenticate_bearer(authorization) {
        Ok(claims) => claims,
        Err(e) => return token_refused(e),
    };
    let place = match body {
        Ok(axum::Json(place)) => (place.x, place.y, place.theta),
        Err(e) => return refuse(StatusCode::BAD_REQUEST, ErrorBody::new(e.body_text())),
    };
    let by = crate::fleet_core::PoseSender {
        sub: claims.sub.to_string(),
        role: claims.role,
    };
    let (tx, rx) = oneshot::channel();
    if state
        .commands
        .send(ServerCommand::SendPose {
            robot_id,
            place,
            by,
            reply: tx,
        })
        .await
        .is_err()
    {
        return not_answering("fleet loop is not running");
    }
    match rx.await {
        Ok(Ok(request_id)) => with_cors(
            (
                StatusCode::ACCEPTED,
                axum::Json(crate::wire::RobotPoseSent { request_id }),
            )
                .into_response(),
        ),
        Ok(Err(e @ crate::runtime::SendPoseError::UnknownRobot)) => refuse(
            StatusCode::NOT_FOUND,
            ErrorBody::coded(codes::UNKNOWN_ROBOT, e.to_string()),
        ),
        Ok(Err(e @ crate::runtime::SendPoseError::NoLayout)) => {
            refuse(StatusCode::CONFLICT, ErrorBody::new(e.to_string()))
        }
        Err(_) => not_answering("fleet loop is not running"),
    }
}

/// `POST /doors/{id}/closed` — a person saw the door closed on site: the
/// `door_left_open` alarm against it clears. Every role may say so: it is a fact
/// seen at the door, not a setting, and who said it goes into the fleet
/// database. 409 when no such alarm stands; 202 when the alarm cleared but the
/// record is not written (no database, or it did not take it). See ADR-102.
async fn confirm_door_closed_handler(
    State(state): State<WsState>,
    axum::extract::Path(door): axum::extract::Path<String>,
    headers: HeaderMap,
) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    let claims = match state.auth.authenticate_bearer(authorization) {
        Ok(claims) => claims,
        Err(e) => return token_refused(e),
    };
    let (tx, rx) = oneshot::channel();
    if state
        .commands
        .send(ServerCommand::ConfirmDoorClosed {
            door: door.clone(),
            reply: tx,
        })
        .await
        .is_err()
    {
        return not_answering("fleet loop is not running");
    }
    match rx.await {
        Ok(Ok(())) => {
            tracing::warn!(door = %door, sub = %claims.sub, role = %claims.role, "a person confirmed a door left open is closed");
            let actor = crate::ledger::Actor {
                sub: claims.sub.to_string(),
                role: claims.role.clone(),
            };
            let recorded = match state.intake.current() {
                crate::ledger::Intake::Ledger(ledger) => {
                    match ledger.record_door_closure(&door, &actor).await {
                        Ok(()) => true,
                        Err(e) => {
                            tracing::warn!(door = %door, error = %e, "the door's closure is not recorded");
                            false
                        }
                    }
                }
                _ => false,
            };
            let status = if recorded {
                StatusCode::OK
            } else {
                StatusCode::ACCEPTED
            };
            with_cors((status, axum::Json(crate::wire::DoorClosed { door })).into_response())
        }
        Ok(Err(e)) => refuse(
            StatusCode::CONFLICT,
            ErrorBody::coded(codes::DOOR_NOT_LEFT_OPEN, e.to_string()),
        ),
        Err(_) => not_answering("fleet loop is not running"),
    }
}

/// How a person found the payload, from a settle body; a 400 when the body
/// does not say.
fn settlement_of(
    body: Result<
        axum::Json<crate::wire::SettleHeldMission>,
        axum::extract::rejection::JsonRejection,
    >,
) -> Result<crate::payload_hold::Settlement, AxumResponse> {
    use crate::payload_hold::Settlement;
    let axum::Json(body) =
        body.map_err(|e| refuse(StatusCode::BAD_REQUEST, ErrorBody::new(e.body_text())))?;
    match (body.outcome.as_str(), body.place.as_deref().map(str::trim)) {
        ("delivered", _) => Ok(Settlement::Delivered),
        ("returned_to_origin", _) => Ok(Settlement::ReturnedToOrigin),
        // The ledger keeps the words as they are given, and a NUL is no text to it.
        ("elsewhere", Some(place)) if place.contains('\0') => Err(refuse(
            StatusCode::BAD_REQUEST,
            ErrorBody::new("`place` holds a NUL character"),
        )),
        ("elsewhere", Some(place)) if !place.is_empty() => Ok(Settlement::Elsewhere {
            place: place.to_owned(),
        }),
        ("elsewhere", _) => Err(refuse(
            StatusCode::BAD_REQUEST,
            ErrorBody::new("`elsewhere` names the place"),
        )),
        ("unknown", _) => Ok(Settlement::Unknown),
        (other, _) => Err(refuse(
            StatusCode::BAD_REQUEST,
            ErrorBody::new(format!("unknown outcome `{other}`")),
        )),
    }
}

/// `GET /orders/unreadable` — unfinished orders the ledger holds whose record
/// this fleet version cannot read, so nobody drives them. Any
/// access token. Empty without a ledger.
async fn unreadable_orders_handler(
    State(state): State<WsState>,
    headers: HeaderMap,
) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    if let Err(e) = state.auth.authenticate_bearer(authorization) {
        return token_refused(e);
    }
    let crate::ledger::Intake::Ledger(ledger) = state.intake.current() else {
        return with_cors(axum::Json(Vec::<crate::wire::UnreadableOrder>::new()).into_response());
    };
    match crate::ledger_restore::unreadable(&ledger).await {
        Ok(orders) => with_cors(
            axum::Json(
                orders
                    .into_iter()
                    .map(|o| crate::wire::UnreadableOrder {
                        order_id: o.order_id.to_string(),
                        external_id: o.external_id,
                        host_system: o.host_system,
                        received_at: o.received_at,
                    })
                    .collect::<Vec<_>>(),
            )
            .into_response(),
        ),
        Err(e) => {
            tracing::warn!("/orders/unreadable query failed: {e}");
            read_failed("query failed")
        }
    }
}

/// `POST /orders/{id}/settle-unreadable` — a person says where the payload of
/// an order this fleet cannot read went; the order ends and the upstream is
/// told. Any access token.
async fn settle_unreadable_handler(
    State(state): State<WsState>,
    axum::extract::Path(order_id): axum::extract::Path<Uuid>,
    headers: HeaderMap,
    body: Result<
        axum::Json<crate::wire::SettleHeldMission>,
        axum::extract::rejection::JsonRejection,
    >,
) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    let claims = match state.auth.authenticate_bearer(authorization) {
        Ok(claims) => claims,
        Err(e) => return token_refused(e),
    };
    let settlement = match settlement_of(body) {
        Ok(settlement) => settlement,
        Err(refusal) => return refusal,
    };
    let not_unreadable = || {
        refuse(
            StatusCode::NOT_FOUND,
            ErrorBody::coded(
                codes::ORDER_NOT_UNREADABLE,
                "not an unfinished order this fleet cannot read",
            ),
        )
    };
    let crate::ledger::Intake::Ledger(ledger) = state.intake.current() else {
        return not_unreadable();
    };
    let external_id = match crate::ledger_restore::unreadable(&ledger).await {
        Ok(orders) => match orders.into_iter().find(|o| o.order_id == order_id) {
            Some(order) => order.external_id,
            None => return not_unreadable(),
        },
        Err(e) => {
            tracing::warn!("/orders/{order_id}/settle-unreadable query failed: {e}");
            return read_failed("query failed");
        }
    };
    let (record, recorded) = act_record(&state.intake, &claims);
    let (tx, rx) = oneshot::channel();
    if state
        .commands
        .send(ServerCommand::SettleUnreadable {
            order_id,
            external_id,
            settlement,
            record,
            reply: tx,
        })
        .await
        .is_err()
    {
        return not_answering("fleet loop is not running");
    }
    match rx.await {
        Ok(Ok(place)) => with_cors(
            (
                recorded_status(recorded, order_id).await,
                axum::Json(crate::wire::HeldMissionSettled {
                    place: (&place).into(),
                }),
            )
                .into_response(),
        ),
        Ok(Err(_)) => not_unreadable(),
        Err(_) => not_answering("fleet loop is not running"),
    }
}

/// `POST /orders/{id}/priority` — changes how urgent a waiting order is. Manager
/// and above.
async fn change_order_priority_handler(
    State(state): State<WsState>,
    axum::extract::Path(order_id): axum::extract::Path<Uuid>,
    headers: HeaderMap,
    body: Result<
        axum::Json<crate::wire::ChangeOrderPriorityBody>,
        axum::extract::rejection::JsonRejection,
    >,
) -> AxumResponse {
    use crate::fleet_core::PriorityRefusal;

    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    let claims = match state.auth.authenticate_bearer(authorization) {
        Ok(claims) => claims,
        Err(e) => return token_refused(e),
    };
    if !crate::ws_auth::role_at_least_manager(&claims.role) {
        return refuse(
            StatusCode::FORBIDDEN,
            ErrorBody::coded(
                codes::MANAGER_REQUIRED,
                "changing an order's priority requires Manager",
            ),
        );
    }
    let level = match body {
        Ok(axum::Json(body)) => i32::try_from(body.priority).unwrap_or(i32::MAX),
        Err(e) => return refuse(StatusCode::BAD_REQUEST, ErrorBody::new(e.body_text())),
    };
    let to = match order_priority(Some(level)) {
        Ok(to) => to,
        Err(e) => return refuse(StatusCode::BAD_REQUEST, ErrorBody::new(e.message())),
    };
    let (record, recorded) = act_record(&state.intake, &claims);
    let key = crate::fleet_core::OrderKey::Id(order_id);
    let (tx, rx) = oneshot::channel();
    if state
        .commands
        .send(ServerCommand::ChangePriority {
            order: key.clone(),
            to,
            by: crate::order::PrioritySetBy::Person,
            request: None,
            record,
            reply: tx,
        })
        .await
        .is_err()
    {
        return not_answering("fleet loop is not running");
    }
    match rx.await {
        Ok(Ok(change)) => with_cors(
            (
                recorded_status(recorded, order_id).await,
                axum::Json(crate::wire::OrderPriorityChanged {
                    order_id,
                    from: change.from.into(),
                    priority: change.to.into(),
                }),
            )
                .into_response(),
        ),
        Ok(Err(refusal)) => {
            // The core forgets an order that ended, the ledger does not.
            let refusal = match (refusal, state.intake.current()) {
                (PriorityRefusal::Unknown, crate::ledger::Intake::Ledger(ledger)) => {
                    match ledger.order_is_open("", &key).await {
                        Ok(Some(true)) => PriorityRefusal::NotTakenIn,
                        Ok(Some(false)) => PriorityRefusal::Ended,
                        Ok(None) => PriorityRefusal::Unknown,
                        Err(e) => {
                            tracing::warn!("order {order_id} not looked up: {e}");
                            return read_failed("query failed");
                        }
                    }
                }
                (refusal, _) => refusal,
            };
            let (status, code) = match refusal {
                PriorityRefusal::Unknown => (StatusCode::NOT_FOUND, codes::UNKNOWN_ORDER),
                PriorityRefusal::NotTakenIn => (StatusCode::CONFLICT, codes::ORDER_NOT_TAKEN_IN),
                PriorityRefusal::Ended => (StatusCode::CONFLICT, codes::ORDER_ENDED),
                PriorityRefusal::Assigned => (StatusCode::CONFLICT, codes::ORDER_ASSIGNED),
            };
            refuse(status, ErrorBody::coded(code, refusal.to_string()))
        }
        Err(_) => not_answering("fleet loop is not running"),
    }
}

/// Ask the tick for the world status.
async fn world_status(
    commands: &mpsc::Sender<ServerCommand>,
) -> Option<crate::runtime::WorldStatus> {
    let (tx, rx) = oneshot::channel();
    commands
        .send(ServerCommand::WorldStatus { reply: tx })
        .await
        .ok()?;
    rx.await.ok()
}

fn world_status_body(status: crate::runtime::WorldStatus) -> crate::wire::WorldSwapStatus {
    crate::wire::WorldSwapStatus {
        current_hash: status.current,
        reserved: status.reserved,
        reserved_hash: status.reserved_hash,
        blocking_missions: status
            .blockers
            .missions
            .iter()
            .map(Uuid::to_string)
            .collect(),
        charging_robots: status
            .blockers
            .charging
            .iter()
            .map(Uuid::to_string)
            .collect(),
        parking_robots: status
            .blockers
            .parking
            .iter()
            .map(Uuid::to_string)
            .collect(),
    }
}

/// Serve `GET /world` (ADR-039 Amendment 4): the world the fleet runs on, the
/// one reserved to replace it, and what the swap waits for. Any access token.
async fn world_get_handler(State(state): State<WsState>, headers: HeaderMap) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    if let Err(e) = state.auth.authenticate_bearer(authorization) {
        return token_refused(e);
    }
    match world_status(&state.commands).await {
        Some(status) => with_cors(axum::Json(world_status_body(status)).into_response()),
        None => not_answering("fleet loop is not running"),
    }
}

/// Serve `POST /world/withdraw` (ADR-039 Amendment 4): call a reserved swap off
/// and keep the current world, which lets new work start again. Administrator
/// and above: it decides what the whole site runs on. `409` when nothing is
/// reserved.
async fn world_withdraw_handler(State(state): State<WsState>, headers: HeaderMap) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    let claims = match state.auth.authenticate_bearer(authorization) {
        Ok(claims) => claims,
        Err(e) => return token_refused(e),
    };
    if !crate::ws_auth::role_at_least_administrator(&claims.role) {
        return administrator_required("withdrawing a world swap requires Administrator");
    }
    let (tx, rx) = oneshot::channel();
    if state
        .commands
        .send(ServerCommand::WithdrawWorld { reply: tx })
        .await
        .is_err()
    {
        return not_answering("fleet loop is not running");
    }
    match rx.await {
        Ok(Some(hash)) => {
            tracing::info!(world = ?hash, "a reserved world swap was withdrawn");
            match world_status(&state.commands).await {
                Some(status) => with_cors(axum::Json(world_status_body(status)).into_response()),
                None => not_answering("fleet loop is not running"),
            }
        }
        Ok(None) => refuse(
            StatusCode::CONFLICT,
            ErrorBody::coded(codes::NO_WORLD_SWAP_RESERVED, "no world swap is reserved"),
        ),
        Err(_) => not_answering("fleet loop is not running"),
    }
}

/// `/config/retention` preflight — the console writes it with a cross-origin
/// `PUT` carrying a JSON body, so the method and `content-type` must be allowed
/// beside the bearer header.
async fn retention_preflight() -> AxumResponse {
    with_cors(
        (
            StatusCode::NO_CONTENT,
            [
                ("access-control-allow-methods", "GET, PUT, OPTIONS"),
                (
                    "access-control-allow-headers",
                    "authorization, content-type",
                ),
            ],
        )
            .into_response(),
    )
}

/// `POST /orders` preflight — the JSON body plus the bearer header make the
/// browser preflight the cross-origin submit.
async fn orders_preflight() -> AxumResponse {
    with_cors(
        (
            StatusCode::NO_CONTENT,
            [
                ("access-control-allow-methods", "POST, OPTIONS"),
                (
                    "access-control-allow-headers",
                    "authorization, content-type",
                ),
            ],
        )
            .into_response(),
    )
}

/// Turn a `POST /orders` body into a
/// [`HostOrder`](probe_host_interface::HostOrder), applying the same wire
/// validation the gRPC `SubmitOrder` does for this kind — a malformed request
/// (no release, no targets) is a `400`, not a rejection: it never became an
/// order to judge (ADR-034).
fn build_console_order(
    body: SubmitOrderBody,
) -> Result<probe_host_interface::HostOrder, &'static str> {
    // The console mints the correlation id; the receipt hands it back as
    // `order_id` so the operator can find the order in the live view.
    // A software update names its targets in `robots` instead.
    let pin = body
        .robot
        .clone()
        .filter(|serial| !serial.is_empty())
        .filter(|_| !matches!(body.kind, ConsoleOrderKind::SoftwareUpdate));
    let payload_id =
        probe_fleet_interface::payload_identifier(&body.payload_id)?.map(str::to_owned);
    let intent = match body.kind {
        ConsoleOrderKind::Transport => {
            if body.origin.is_empty() {
                return Err("origin is required");
            }
            if body.destination.is_empty() {
                return Err("destination is required");
            }
            if body.payload_type.is_empty() {
                return Err("payload_type is required");
            }
            probe_host_interface::OrderIntent::Transport {
                origin: body.origin,
                destination: body.destination,
                payload_type: body.payload_type,
            }
        }
        ConsoleOrderKind::Move => {
            if body.destination.is_empty() {
                return Err("destination is required");
            }
            probe_host_interface::OrderIntent::Move {
                destination: body.destination,
                robot: None,
            }
        }
        ConsoleOrderKind::JobTemplate => {
            if body.template_id.is_empty() {
                return Err("template_id is required");
            }
            probe_host_interface::OrderIntent::JobTemplate {
                template_id: body.template_id,
                bindings: body.bindings,
            }
        }
        ConsoleOrderKind::SoftwareUpdate => {
            if body.release_id.is_empty() {
                return Err("release_id is required");
            }
            if body.robots.is_empty() {
                return Err("robots must name at least one target");
            }
            probe_host_interface::OrderIntent::SoftwareUpdate {
                release_id: body.release_id,
                robots: body.robots,
            }
        }
    };
    let order = probe_host_interface::HostOrder::from_intent(Uuid::new_v4().to_string(), intent)
        .pinned_to(pin)
        .with_payload_id(payload_id);
    if order_holds_nul(&order) {
        return Err(ORDER_HOLDS_NUL);
    }
    Ok(order)
}

/// The console's refusal of an order the ledger cannot take now: the same
/// `FleetNotReady` the gRPC intake answers, as a receipt rather than a 503.
fn console_not_ready() -> AxumResponse {
    axum::Json(SubmitOrderReceipt {
        accepted: false,
        order_id: None,
        mission_count: None,
        rejection: Some(
            crate::order::RejectionReason::FleetNotReady
                .name()
                .to_owned(),
        ),
    })
    .into_response()
}

/// Write a console order to the ledger before it is handed on (ADR-077): the
/// order to hand on, or the finished answer when it must not be.
async fn record_console_order(
    intake: &crate::ledger::Intake,
    order: probe_host_interface::HostOrder,
    claims: &crate::ws_auth::Claims,
) -> Result<probe_host_interface::HostOrder, AxumResponse> {
    let ledger = match intake.current() {
        crate::ledger::Intake::Unavailable | crate::ledger::Intake::Connecting(_) => {
            return Err(console_not_ready());
        }
        crate::ledger::Intake::Volatile => return Ok(order),
        crate::ledger::Intake::Ledger(ledger) if ledger.health().is_down() => {
            return Err(console_not_ready());
        }
        crate::ledger::Intake::Ledger(ledger) => ledger,
    };
    let order = order.with_order_id(Uuid::new_v4());
    let actor = crate::ledger::Actor {
        sub: claims.sub.to_string(),
        role: claims.role.clone(),
    };
    let console = crate::ledger::snake_name(&crate::order::OrderSource::Console);
    match ledger
        .record_order(&order, &console, &console, Some(&actor))
        .await
    {
        Ok(crate::ledger::Admission::Recorded(_)) => Ok(order),
        // The console mints a fresh external id per submission, so neither can
        // happen; each is answered as the gRPC path would.
        Ok(crate::ledger::Admission::Resubmitted { order_id, .. }) => {
            Err(axum::Json(SubmitOrderReceipt {
                accepted: true,
                order_id: Some(order_id.to_string()),
                mission_count: None,
                rejection: None,
            })
            .into_response())
        }
        Ok(crate::ledger::Admission::Conflict) => Err(axum::Json(SubmitOrderReceipt {
            accepted: false,
            order_id: None,
            mission_count: None,
            rejection: Some(
                crate::order::RejectionReason::ExternalIdConflict
                    .name()
                    .to_owned(),
            ),
        })
        .into_response()),
        Err(e) => {
            tracing::warn!("console order not written to the ledger: {e}");
            Err(console_not_ready())
        }
    }
}

/// Serve `POST /orders`: bearer-check, role-check a software update
/// (Administrator and above), build the order, run it through the tick task,
/// and answer with the verdict. Rejections come back as `200` with
/// `accepted: false` — the request was well-formed, the world just refused it
/// (ADR-034), and the dialog needs the reason, not an HTTP error.
async fn submit_order_handler(
    State(state): State<WsState>,
    headers: HeaderMap,
    body: Result<axum::Json<SubmitOrderBody>, axum::extract::rejection::JsonRejection>,
) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    let claims = match state.auth.authenticate_bearer(authorization) {
        Ok(claims) => claims,
        Err(e) => {
            tracing::warn!("/orders refused: {e}");
            return token_refused(e);
        }
    };
    let phase = state.run.status.borrow().phase;
    if let Some(refusal) = refusal_of(phase) {
        return refuse(
            StatusCode::SERVICE_UNAVAILABLE,
            ErrorBody::coded(refusal_code(phase), refusal),
        );
    }
    let axum::Json(body) = match body {
        Ok(body) => body,
        Err(e) => return refuse(StatusCode::BAD_REQUEST, ErrorBody::new(e.body_text())),
    };
    // A software update installs on a robot's host: the Solution Server's host
    // install rung. The field orders stay open to every role.
    if matches!(body.kind, ConsoleOrderKind::SoftwareUpdate)
        && !crate::ws_auth::role_at_least_administrator(&claims.role)
    {
        return administrator_required("a software update order requires Administrator");
    }
    let order = match build_console_order(body) {
        Ok(order) => order,
        Err(msg) => return refuse(StatusCode::BAD_REQUEST, ErrorBody::new(msg)),
    };
    let order = match record_console_order(&state.intake, order, &claims).await {
        Ok(order) => order,
        Err(response) => return with_cors(response),
    };
    let (reply_tx, reply_rx) = oneshot::channel();
    if state
        .commands
        .send(ServerCommand::SubmitOrder {
            order: Box::new(order),
            reply: reply_tx,
        })
        .await
        .is_err()
    {
        return not_answering("fleet is shutting down");
    }
    let Ok(outcome) = reply_rx.await else {
        return not_answering("fleet did not answer");
    };

    let receipt = match outcome {
        crate::fleet_core::ProcessOutcome::Accepted {
            order_id,
            mission_ids,
        } => SubmitOrderReceipt {
            accepted: true,
            order_id: Some(order_id.to_string()),
            mission_count: Some(mission_ids.len()),
            rejection: None,
        },
        crate::fleet_core::ProcessOutcome::Rejected { reason, .. } => SubmitOrderReceipt {
            accepted: false,
            order_id: None,
            mission_count: None,
            rejection: Some(reason.name().to_owned()),
        },
        crate::fleet_core::ProcessOutcome::Failed { detail, .. } => {
            return refuse(StatusCode::INTERNAL_SERVER_ERROR, ErrorBody::new(detail));
        }
    };
    with_cors(axum::Json(receipt).into_response())
}

/// Bearer-check a replay request and hand back the segment directory, or the
/// finished refusal response.
fn replay_gate(state: &WsState, headers: &HeaderMap) -> Result<std::path::PathBuf, AxumResponse> {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    if let Err(e) = state.auth.authenticate_bearer(authorization) {
        tracing::warn!("/rewind replay refused: {e}");
        return Err(token_refused(e));
    }
    state.rewind_dir.clone().ok_or_else(|| {
        refuse(
            StatusCode::SERVICE_UNAVAILABLE,
            ErrorBody::coded(
                codes::RECORDING_OFF,
                "rewind unavailable: recording not configured",
            ),
        )
    })
}

// ── Ops-history timeline (ADR-056) ───────────────────────────────────────────

/// Default / max rows in a `/timeline/list` page.
const TIMELINE_LIST_DEFAULT_LIMIT: u32 = 100;
const TIMELINE_LIST_MAX_LIMIT: u32 = 500;

/// Query params for `/timeline/*` — the day to read (server-local; absent or
/// malformed = today), for the throughput a rolling window instead, and, for
/// the list, paging.
#[derive(serde::Deserialize)]
struct TimelineQuery {
    /// Calendar day `YYYY-MM-DD` (server local TZ). Absent or malformed = today.
    day: Option<String>,
    /// Throughput only: count the last this many minutes up to now instead of
    /// the day, clamped to [`THROUGHPUT_WINDOW_MINUTES`].
    window_minutes: Option<u32>,
    /// Page cursor from a prior `/timeline/list` response (`next_cursor`).
    cursor: Option<i64>,
    /// Max rows in a page (default 100, clamped to 1..=500).
    limit: Option<u32>,
}

/// The rolling throughput window's bounds, in minutes. Below ten a few orders
/// swing the ratio; past a day the ops history may no longer hold the start,
/// its retention being one day at the least.
const THROUGHPUT_WINDOW_MINUTES: std::ops::RangeInclusive<u32> = 10..=1_440;

/// The last `minutes` (clamped to [`THROUGHPUT_WINDOW_MINUTES`]) up to `now_ms`,
/// as `[from, to)`: `to` is just past now, so an event stamped this
/// millisecond counts.
fn rolling_window(minutes: u32, now_ms: u64) -> (u64, u64) {
    let minutes = minutes.clamp(
        *THROUGHPUT_WINDOW_MINUTES.start(),
        *THROUGHPUT_WINDOW_MINUTES.end(),
    );
    let to = now_ms.saturating_add(1);
    (to.saturating_sub(u64::from(minutes) * 60_000), to)
}

/// Bearer-check a `/timeline` request and hand back the index db path, or the
/// finished refusal (401 no token, 503 indexing disabled).
fn timeline_gate(state: &WsState, headers: &HeaderMap) -> Result<std::path::PathBuf, AxumResponse> {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    if let Err(e) = state.auth.authenticate_bearer(authorization) {
        tracing::warn!("/timeline request refused: {e}");
        return Err(token_refused(e));
    }
    state.timeline_db.clone().ok_or_else(|| {
        refuse(
            StatusCode::SERVICE_UNAVAILABLE,
            ErrorBody::coded(
                codes::HISTORY_OFF,
                "timeline unavailable: indexing not configured",
            ),
        )
    })
}

/// Now on the wall clock (Unix epoch ms): what each frame stamps its events
/// with for the ops history, and what the rolling throughput window ends at,
/// so the two read one clock. Wall time, not sim time: the ops history is
/// keyed by the calendar a person reads.
fn wall_now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// The `[from, to)` wall-clock window of a calendar day in the **server's local
/// time zone** (ADR-056). `day` is `YYYY-MM-DD`; `None` or a malformed day =
/// today. "Today" is a wall-clock question, so the boundary is local midnight,
/// not sim time.
fn calendar_day_window(day: Option<&str>) -> (u64, u64) {
    use chrono::{Local, NaiveDate, TimeZone};
    let date = day
        .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
        .unwrap_or_else(|| Local::now().date_naive());
    let midnight_ms = |d: NaiveDate| -> u64 {
        let naive = d.and_hms_opt(0, 0, 0).unwrap_or_default();
        // DST-safe: a spring-forward midnight has no single instant, so take the
        // earliest valid one; fall back to treating it as UTC if even that is gap.
        let dt = Local
            .from_local_datetime(&naive)
            .earliest()
            .unwrap_or_else(|| Local.from_utc_datetime(&naive));
        u64::try_from(dt.timestamp_millis().max(0)).unwrap_or(0)
    };
    (
        midnight_ms(date),
        midnight_ms(date.succ_opt().unwrap_or(date)),
    )
}

/// Serve `GET /timeline/summary` (ADR-056) — the day's counts by category/grade
/// over the server-local calendar-day window. The console folds the `Alarm`
/// counts into its severity chips.
async fn timeline_summary_handler(
    State(state): State<WsState>,
    Query(query): Query<TimelineQuery>,
    headers: HeaderMap,
) -> AxumResponse {
    let db = match timeline_gate(&state, &headers) {
        Ok(db) => db,
        Err(refused) => return refused,
    };
    let (from_ms, to_ms) = calendar_day_window(query.day.as_deref());
    let counts = match tokio::task::spawn_blocking(move || {
        crate::timeline_index::TimelineIndex::open(&db)?.summary(from_ms, to_ms)
    })
    .await
    {
        Ok(Ok(counts)) => counts,
        Ok(Err(e)) => {
            tracing::warn!("/timeline/summary query failed: {e}");
            return read_failed("query failed");
        }
        Err(e) => {
            tracing::warn!("/timeline/summary task failed: {e}");
            return read_failed("query failed");
        }
    };
    let body = crate::wire::TimelineSummary {
        window_from_ms: from_ms,
        window_to_ms: to_ms,
        counts: counts
            .into_iter()
            .map(|c| crate::wire::TimelineCount {
                category: c.category,
                grade: c.grade,
                count: c.count,
            })
            .collect(),
    };
    with_cors(axum::Json(body).into_response())
}

/// Serve `GET /timeline/throughput` — how much work came in and finished in
/// the day window or, with `window_minutes`, the last that many minutes: a
/// time-axis KPI counted from the same ops-history index the summary reads.
/// Live-only, not a rewind scrub. The rolling window reads the wall clock the
/// frames stamp their events with, so the two windows meet.
async fn timeline_throughput_handler(
    State(state): State<WsState>,
    Query(query): Query<TimelineQuery>,
    headers: HeaderMap,
) -> AxumResponse {
    let db = match timeline_gate(&state, &headers) {
        Ok(db) => db,
        Err(refused) => return refused,
    };
    let (from_ms, to_ms) = match query.window_minutes {
        Some(minutes) => rolling_window(minutes, wall_now_ms()),
        None => calendar_day_window(query.day.as_deref()),
    };
    let counts = match tokio::task::spawn_blocking(move || {
        crate::timeline_index::TimelineIndex::open(&db)?.throughput(from_ms, to_ms)
    })
    .await
    {
        Ok(Ok(counts)) => counts,
        Ok(Err(e)) => {
            tracing::warn!("/timeline/throughput query failed: {e}");
            return read_failed("query failed");
        }
        Err(e) => {
            tracing::warn!("/timeline/throughput task failed: {e}");
            return read_failed("query failed");
        }
    };
    let body = crate::wire::TimelineThroughput {
        window_from_ms: from_ms,
        window_to_ms: to_ms,
        received_orders: counts.received_orders,
        completed_orders: counts.orders,
        completed_missions: counts.missions,
        completed_tasks: counts.tasks,
    };
    with_cors(axum::Json(body).into_response())
}

/// Serve `GET /timeline/list` (ADR-056) — a page of the day's events, newest
/// first, of the same index the summary counts (so a chip's number matches the
/// list it opens). `cursor` pages older, `limit` caps the page.
async fn timeline_list_handler(
    State(state): State<WsState>,
    Query(query): Query<TimelineQuery>,
    headers: HeaderMap,
) -> AxumResponse {
    let db = match timeline_gate(&state, &headers) {
        Ok(db) => db,
        Err(refused) => return refused,
    };
    let (from_ms, to_ms) = calendar_day_window(query.day.as_deref());
    let limit = query
        .limit
        .unwrap_or(TIMELINE_LIST_DEFAULT_LIMIT)
        .clamp(1, TIMELINE_LIST_MAX_LIMIT);
    let cursor = query.cursor;
    let page = match tokio::task::spawn_blocking(move || {
        crate::timeline_index::TimelineIndex::open(&db)?.list(from_ms, to_ms, cursor, limit)
    })
    .await
    {
        Ok(Ok(page)) => page,
        Ok(Err(e)) => {
            tracing::warn!("/timeline/list query failed: {e}");
            return read_failed("query failed");
        }
        Err(e) => {
            tracing::warn!("/timeline/list task failed: {e}");
            return read_failed("query failed");
        }
    };
    let body = crate::wire::TimelineList {
        window_from_ms: from_ms,
        window_to_ms: to_ms,
        rows: page.rows.into_iter().map(timeline_row).collect(),
        next_cursor: page.next_cursor,
    };
    with_cors(axum::Json(body).into_response())
}

/// An index row as the ops-history list and the rewind marks send it.
fn timeline_row(r: crate::timeline_index::ListedRow) -> crate::wire::TimelineRow {
    crate::wire::TimelineRow {
        id: r.id,
        wall_ms: r.row.wall_ms,
        sim_ms: r.row.sim_ms,
        kind: r.row.kind,
        category: r.row.category,
        grade: r.row.grade,
        robot_id: r.row.robot_id,
        detail: r.row.detail,
        code: r.row.code,
        params: r.row.params,
        end_reason: r.row.end_reason,
    }
}

// ── Retention settings (ADR-056) ─────────────────────────────────────────────

/// Build the settings body from the live config plus the fixed calendar-day
/// boundary in the server's local zone (ADR-056 — shown, not adjustable).
fn retention_settings_body(
    retention: &crate::retention_config::RetentionConfig,
    orders: &crate::order_retention_config::OrderRetentionConfig,
) -> crate::wire::RetentionSettings {
    use crate::order_retention_config::{DEFAULT_DAYS, MAX_DAYS, MIN_DAYS};
    use chrono::Offset;
    let offset_minutes = chrono::Local::now().offset().fix().local_minus_utc() / 60;
    crate::wire::RetentionSettings {
        ops_history_retention_days: retention.ops_history_days(),
        rewind_retention_hours: retention.rewind_hours(),
        order_retention_days: orders.days(),
        min_order_retention_days: MIN_DAYS,
        max_order_retention_days: MAX_DAYS,
        default_order_retention_days: DEFAULT_DAYS,
        boundary_kind: "calendar-day".to_owned(),
        boundary_utc_offset_minutes: offset_minutes,
    }
}

/// The `/config/comms` body for the threshold the run judges by now.
fn comms_settings_body(comms: &crate::comms_config::CommsConfig) -> crate::wire::CommsSettings {
    use crate::comms_config::{
        DEFAULT_DANGER_AFTER, DEFAULT_NEW_PLACE_WAIT, DEFAULT_OFFLINE_AFTER, DEFAULT_RESTART_CLAIM,
        DROP_GAP_RANGE, LinkNotes, MAX_DANGER_AFTER_MINS, MAX_NEW_PLACE_WAIT_SECS,
        MAX_OFFLINE_AFTER, MAX_RESTART_CLAIM_SECS, MIN_DANGER_AFTER_MINS, MIN_NEW_PLACE_WAIT_SECS,
        MIN_OFFLINE_AFTER, MIN_RESTART_CLAIM_SECS, WEAK_AFTER_RANGE, WEAK_CELLULAR_RANGE,
        WEAK_WIFI_RANGE,
    };
    let (link, unset) = (comms.link_notes(), LinkNotes::default());
    crate::wire::CommsSettings {
        offline_after_secs: comms.offline_after_secs(),
        min_offline_after_secs: MIN_OFFLINE_AFTER.as_secs(),
        max_offline_after_secs: MAX_OFFLINE_AFTER.as_secs(),
        default_offline_after_secs: DEFAULT_OFFLINE_AFTER.as_secs(),
        danger_after_mins: comms.danger_after_mins(),
        min_danger_after_mins: MIN_DANGER_AFTER_MINS,
        max_danger_after_mins: MAX_DANGER_AFTER_MINS,
        default_danger_after_mins: DEFAULT_DANGER_AFTER.as_secs() / 60,
        restart_claim_secs: comms.restart_claim_secs(),
        min_restart_claim_secs: MIN_RESTART_CLAIM_SECS,
        max_restart_claim_secs: MAX_RESTART_CLAIM_SECS,
        default_restart_claim_secs: DEFAULT_RESTART_CLAIM.as_secs(),
        new_place_wait_secs: comms.new_place_wait_secs(),
        min_new_place_wait_secs: MIN_NEW_PLACE_WAIT_SECS,
        max_new_place_wait_secs: MAX_NEW_PLACE_WAIT_SECS,
        default_new_place_wait_secs: DEFAULT_NEW_PLACE_WAIT.as_secs(),
        weak_wifi_dbm: link.weak_wifi_dbm,
        min_weak_wifi_dbm: *WEAK_WIFI_RANGE.start(),
        max_weak_wifi_dbm: *WEAK_WIFI_RANGE.end(),
        default_weak_wifi_dbm: unset.weak_wifi_dbm,
        weak_cellular_dbm: link.weak_cellular_dbm,
        min_weak_cellular_dbm: *WEAK_CELLULAR_RANGE.start(),
        max_weak_cellular_dbm: *WEAK_CELLULAR_RANGE.end(),
        default_weak_cellular_dbm: unset.weak_cellular_dbm,
        weak_after_secs: link.weak_after_secs,
        min_weak_after_secs: *WEAK_AFTER_RANGE.start(),
        max_weak_after_secs: *WEAK_AFTER_RANGE.end(),
        default_weak_after_secs: unset.weak_after_secs,
        link_drop_gap_secs: link.link_drop_gap_secs,
        min_link_drop_gap_secs: *DROP_GAP_RANGE.start(),
        max_link_drop_gap_secs: *DROP_GAP_RANGE.end(),
        default_link_drop_gap_secs: unset.link_drop_gap_secs,
    }
}

/// Serve `GET /config/comms` — the offline threshold and its range. Any access
/// token reads.
async fn config_comms_get_handler(
    State(state): State<WsState>,
    headers: HeaderMap,
) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    if let Err(e) = state.auth.authenticate_bearer(authorization) {
        tracing::warn!("/config/comms request refused: {e}");
        return token_refused(e);
    }
    with_cors(axum::Json(comms_settings_body(&state.run.comms)).into_response())
}

/// Whether each threshold of `update` that stands alone is within its range, or why not.
/// The link settings are judged with the kept ones ([`link_notes_after`]).
fn check_comms_update(update: &crate::wire::CommsUpdate) -> Result<(), String> {
    use crate::comms_config as limits;
    limits::check_secs(update.offline_after_secs).map_err(|e| e.to_string())?;
    if let Some(mins) = update.danger_after_mins {
        limits::check_danger_mins(mins).map_err(|e| e.to_string())?;
    }
    if let Some(secs) = update.restart_claim_secs {
        limits::check_restart_claim_secs(secs).map_err(|e| e.to_string())?;
    }
    if let Some(secs) = update.new_place_wait_secs {
        limits::check_new_place_wait_secs(secs).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// The link settings a change of the comms settings leads to: its own over the
/// `kept` ones, judged with what stays as it is, since a shorter offline threshold
/// alone may leave the kept gap longer than it. `Err` holds the refusal.
fn link_notes_after(
    update: &crate::wire::CommsUpdate,
    kept: crate::comms_config::LinkNotes,
) -> Result<crate::comms_config::LinkNotes, AxumResponse> {
    use crate::comms_config::{LinkNotes, LinkNotesRefused};
    let link = LinkNotes {
        weak_wifi_dbm: update.weak_wifi_dbm.unwrap_or(kept.weak_wifi_dbm),
        weak_cellular_dbm: update.weak_cellular_dbm.unwrap_or(kept.weak_cellular_dbm),
        weak_after_secs: update.weak_after_secs.unwrap_or(kept.weak_after_secs),
        link_drop_gap_secs: update.link_drop_gap_secs.unwrap_or(kept.link_drop_gap_secs),
    };
    link.check(update.offline_after_secs).map_err(|e| {
        let body = match e {
            LinkNotesRefused::GapOverOffline { .. } => {
                ErrorBody::coded(codes::LINK_DROP_GAP_OVER_OFFLINE, e.to_string())
            }
            LinkNotesRefused::OutOfRange { .. } => ErrorBody::new(e.to_string()),
        };
        refuse(StatusCode::BAD_REQUEST, body)
    })?;
    Ok(link)
}

/// Serve `PUT /config/comms` — set the offline threshold and, when given, the
/// danger threshold, the claim window, the new-place wait and the link settings.
/// Administrator and above only.
///
/// The value is saved to the fleet database before it applies, so a pair's
/// standby takes over with it and a failed save changes nothing. A fleet whose
/// database is configured but not reached refuses with `503` rather than apply
/// a value it would lose; a development fleet without a ledger applies it for
/// this run only.
async fn config_comms_put_handler(
    State(state): State<WsState>,
    headers: HeaderMap,
    body: Result<axum::Json<crate::wire::CommsUpdate>, axum::extract::rejection::JsonRejection>,
) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    let claims = match state.auth.authenticate_bearer(authorization) {
        Ok(claims) => claims,
        Err(e) => {
            tracing::warn!("/config/comms write refused: {e}");
            return token_refused(e);
        }
    };
    if !crate::ws_auth::role_at_least_administrator(&claims.role) {
        return administrator_required("changing the offline threshold requires Administrator");
    }
    let axum::Json(update) = match body {
        Ok(body) => body,
        Err(e) => return refuse(StatusCode::BAD_REQUEST, ErrorBody::new(e.body_text())),
    };
    if let Err(why) = check_comms_update(&update) {
        return refuse(StatusCode::BAD_REQUEST, ErrorBody::new(why));
    }
    let ledger = match state.intake.current() {
        crate::ledger::Intake::Ledger(ledger) => Some(ledger),
        crate::ledger::Intake::Volatile => None,
        crate::ledger::Intake::Unavailable | crate::ledger::Intake::Connecting(_) => {
            return refuse(
                StatusCode::SERVICE_UNAVAILABLE,
                ErrorBody::coded(
                    codes::DATABASE_NOT_REACHED,
                    "the fleet database is not reached; the setting could not be kept",
                ),
            );
        }
    };
    // Saved and applied as one step, so a restore cannot land in between.
    let _writes = crate::fleet_settings::write_lock().await;
    let kept = match saved_setting(ledger.as_ref(), crate::fleet_settings::COMMS).await {
        Ok(kept) => kept.unwrap_or_else(|| crate::fleet_settings::StoredComms {
            offline_after_secs: update.offline_after_secs,
            danger_after_mins: state.run.comms.danger_after_mins(),
            restart_claim_secs: state.run.comms.saved_restart_claim_secs(),
            new_place_wait_secs: state.run.comms.saved_new_place_wait_secs(),
            link: state.run.comms.link_notes(),
        }),
        Err(refused) => return refused,
    };
    let danger_after_mins = update.danger_after_mins.unwrap_or(kept.danger_after_mins);
    let restart_claim_secs = update.restart_claim_secs.or(kept.restart_claim_secs);
    let new_place_wait_secs = update.new_place_wait_secs.or(kept.new_place_wait_secs);
    let link = match link_notes_after(&update, kept.link) {
        Ok(link) => link,
        Err(refused) => return refused,
    };
    if let Some(ledger) = ledger {
        let stored = crate::fleet_settings::StoredComms {
            offline_after_secs: update.offline_after_secs,
            danger_after_mins,
            restart_claim_secs,
            new_place_wait_secs,
            link,
        };
        if let Err(e) =
            crate::fleet_settings::save(&ledger, crate::fleet_settings::COMMS, &stored).await
        {
            tracing::error!("/config/comms could not persist: {e}");
            return refuse(
                StatusCode::INTERNAL_SERVER_ERROR,
                ErrorBody::coded(
                    codes::SETTING_NOT_SAVED,
                    "the offline threshold could not be saved; nothing changed",
                ),
            );
        }
    }
    // The change is checked above, so it cannot be refused.
    let _ = state.run.comms.apply_secs(update.offline_after_secs);
    let _ = state.run.comms.apply_danger_mins(danger_after_mins);
    state
        .run
        .comms
        .apply_saved_restart_claim(restart_claim_secs);
    state
        .run
        .comms
        .apply_saved_new_place_wait(new_place_wait_secs);
    let _ = state.run.comms.apply_link_notes(link);
    with_cors(axum::Json(comms_settings_body(&state.run.comms)).into_response())
}

/// The `/config/sw-update` body for the limit the run judges by now.
fn sw_update_settings_body(
    config: &crate::sw_update_config::SwUpdateConfig,
) -> crate::wire::SwUpdateSettings {
    use crate::sw_update_config::{DEFAULT_TIMEOUT_MINS, MAX_TIMEOUT_MINS, MIN_TIMEOUT_MINS};
    crate::wire::SwUpdateSettings {
        timeout_mins: config.timeout_mins(),
        min_timeout_mins: MIN_TIMEOUT_MINS,
        max_timeout_mins: MAX_TIMEOUT_MINS,
        default_timeout_mins: DEFAULT_TIMEOUT_MINS,
    }
}

/// Serve `GET /config/sw-update` — the software-update time limit and its range.
/// Any access token reads.
async fn config_sw_update_get_handler(
    State(state): State<WsState>,
    headers: HeaderMap,
) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    if let Err(e) = state.auth.authenticate_bearer(authorization) {
        tracing::warn!("/config/sw-update request refused: {e}");
        return token_refused(e);
    }
    with_cors(axum::Json(sw_update_settings_body(&state.run.sw_update)).into_response())
}

/// Serve `PUT /config/sw-update` — set the software-update time limit.
/// Administrator and above only; saved before it applies, as
/// `PUT /config/comms`.
async fn config_sw_update_put_handler(
    State(state): State<WsState>,
    headers: HeaderMap,
    body: Result<
        axum::Json<crate::wire::SwUpdateSettingsUpdate>,
        axum::extract::rejection::JsonRejection,
    >,
) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    let claims = match state.auth.authenticate_bearer(authorization) {
        Ok(claims) => claims,
        Err(e) => {
            tracing::warn!("/config/sw-update write refused: {e}");
            return token_refused(e);
        }
    };
    if !crate::ws_auth::role_at_least_administrator(&claims.role) {
        return administrator_required(
            "changing the software-update time limit requires Administrator",
        );
    }
    let axum::Json(update) = match body {
        Ok(body) => body,
        Err(e) => return refuse(StatusCode::BAD_REQUEST, ErrorBody::new(e.body_text())),
    };
    if let Err(e) = crate::sw_update_config::check_mins(update.timeout_mins) {
        return refuse(StatusCode::BAD_REQUEST, ErrorBody::new(e.to_string()));
    }
    let ledger = match state.intake.current() {
        crate::ledger::Intake::Ledger(ledger) => Some(ledger),
        crate::ledger::Intake::Volatile => None,
        crate::ledger::Intake::Unavailable | crate::ledger::Intake::Connecting(_) => {
            return refuse(
                StatusCode::SERVICE_UNAVAILABLE,
                ErrorBody::coded(
                    codes::DATABASE_NOT_REACHED,
                    "the fleet database is not reached; the setting could not be kept",
                ),
            );
        }
    };
    let _writes = crate::fleet_settings::write_lock().await;
    if let Some(ledger) = ledger {
        let stored = crate::fleet_settings::StoredSwUpdate {
            timeout_mins: update.timeout_mins,
        };
        if let Err(e) =
            crate::fleet_settings::save(&ledger, crate::fleet_settings::SW_UPDATE, &stored).await
        {
            tracing::error!("/config/sw-update could not persist: {e}");
            return refuse(
                StatusCode::INTERNAL_SERVER_ERROR,
                ErrorBody::coded(
                    codes::SETTING_NOT_SAVED,
                    "the software-update time limit could not be saved; nothing changed",
                ),
            );
        }
    }
    // Checked above, so this cannot refuse.
    let _ = state.run.sw_update.apply_mins(update.timeout_mins);
    with_cors(axum::Json(sw_update_settings_body(&state.run.sw_update)).into_response())
}

/// The `/config/drive-stall` body for the limit the run judges by now.
fn drive_stall_settings_body(
    config: &crate::drive_stall_config::DriveStallConfig,
) -> crate::wire::DriveStallSettings {
    use crate::drive_stall_config::{
        DEFAULT_DANGER_AFTER_S, DEFAULT_TIMEOUT_S, MAX_DANGER_AFTER_S, MAX_TIMEOUT_S,
        MIN_DANGER_AFTER_S, MIN_TIMEOUT_S,
    };
    crate::wire::DriveStallSettings {
        timeout_s: config.timeout_s(),
        min_timeout_s: MIN_TIMEOUT_S,
        max_timeout_s: MAX_TIMEOUT_S,
        default_timeout_s: DEFAULT_TIMEOUT_S,
        danger_after_s: config.danger_after_s(),
        min_danger_after_s: MIN_DANGER_AFTER_S,
        max_danger_after_s: MAX_DANGER_AFTER_S,
        default_danger_after_s: DEFAULT_DANGER_AFTER_S,
    }
}

/// Serve `GET /config/drive-stall` — the drive-stall limits and their ranges.
/// Any access token reads.
async fn config_drive_stall_get_handler(
    State(state): State<WsState>,
    headers: HeaderMap,
) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    if let Err(e) = state.auth.authenticate_bearer(authorization) {
        tracing::warn!("/config/drive-stall request refused: {e}");
        return token_refused(e);
    }
    with_cors(axum::Json(drive_stall_settings_body(&state.run.drive_stall)).into_response())
}

/// Serve `PUT /config/drive-stall` — set the drive-stall limit.
/// Administrator and above only; saved before it applies, as
/// `PUT /config/comms`.
async fn config_drive_stall_put_handler(
    State(state): State<WsState>,
    headers: HeaderMap,
    body: Result<
        axum::Json<crate::wire::DriveStallSettingsUpdate>,
        axum::extract::rejection::JsonRejection,
    >,
) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    let claims = match state.auth.authenticate_bearer(authorization) {
        Ok(claims) => claims,
        Err(e) => {
            tracing::warn!("/config/drive-stall write refused: {e}");
            return token_refused(e);
        }
    };
    if !crate::ws_auth::role_at_least_administrator(&claims.role) {
        return administrator_required("changing the drive-stall limit requires Administrator");
    }
    let axum::Json(update) = match body {
        Ok(body) => body,
        Err(e) => return refuse(StatusCode::BAD_REQUEST, ErrorBody::new(e.body_text())),
    };
    let ledger = match state.intake.current() {
        crate::ledger::Intake::Ledger(ledger) => Some(ledger),
        crate::ledger::Intake::Volatile => None,
        crate::ledger::Intake::Unavailable | crate::ledger::Intake::Connecting(_) => {
            return refuse(
                StatusCode::SERVICE_UNAVAILABLE,
                ErrorBody::coded(
                    codes::DATABASE_NOT_REACHED,
                    "the fleet database is not reached; the setting could not be kept",
                ),
            );
        }
    };
    let _writes = crate::fleet_settings::write_lock().await;
    // Read under the lock: another write may be changing the one kept.
    let danger_after_s = update
        .danger_after_s
        .unwrap_or_else(|| state.run.drive_stall.danger_after_s());
    if let Err(e) = crate::drive_stall_config::check_s(update.timeout_s, danger_after_s) {
        return refuse(StatusCode::BAD_REQUEST, ErrorBody::new(e.to_string()));
    }
    if let Some(ledger) = ledger {
        let stored = crate::fleet_settings::StoredDriveStall {
            timeout_s: update.timeout_s,
            danger_after_s,
        };
        if let Err(e) =
            crate::fleet_settings::save(&ledger, crate::fleet_settings::DRIVE_STALL, &stored).await
        {
            tracing::error!("/config/drive-stall could not persist: {e}");
            return refuse(
                StatusCode::INTERNAL_SERVER_ERROR,
                ErrorBody::coded(
                    codes::SETTING_NOT_SAVED,
                    "the drive-stall limit could not be saved; nothing changed",
                ),
            );
        }
    }
    // Checked above, so this cannot refuse.
    let _ = state
        .run
        .drive_stall
        .apply_s(update.timeout_s, danger_after_s);
    with_cors(axum::Json(drive_stall_settings_body(&state.run.drive_stall)).into_response())
}

/// The `/config/layout-rollout` body for the values the run decides by now.
fn layout_rollout_settings_body(
    config: &crate::layout_rollout_config::LayoutRolloutConfig,
) -> crate::wire::LayoutRolloutSettings {
    use crate::layout_rollout_config::{
        DEFAULT_FETCHES_AT_ONCE, DEFAULT_TAKE_LIMIT_S, MAX_FETCHES_AT_ONCE, MAX_TAKE_LIMIT_S,
        MIN_FETCHES_AT_ONCE, MIN_TAKE_LIMIT_S,
    };
    crate::wire::LayoutRolloutSettings {
        take_limit_s: config.take_limit_s(),
        min_take_limit_s: MIN_TAKE_LIMIT_S,
        max_take_limit_s: MAX_TAKE_LIMIT_S,
        default_take_limit_s: DEFAULT_TAKE_LIMIT_S,
        fetches_at_once: config.fetches_at_once(),
        min_fetches_at_once: MIN_FETCHES_AT_ONCE,
        max_fetches_at_once: MAX_FETCHES_AT_ONCE,
        default_fetches_at_once: DEFAULT_FETCHES_AT_ONCE,
    }
}

/// Serve `GET /config/layout-rollout` — how the robots fetch a reserved layout
/// and the accepted ranges. Any access token reads.
async fn config_layout_rollout_get_handler(
    State(state): State<WsState>,
    headers: HeaderMap,
) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    if let Err(e) = state.auth.authenticate_bearer(authorization) {
        tracing::warn!("/config/layout-rollout request refused: {e}");
        return token_refused(e);
    }
    with_cors(axum::Json(layout_rollout_settings_body(&state.run.layout_rollout)).into_response())
}

/// Serve `PUT /config/layout-rollout` — set how the robots fetch a reserved
/// layout. Administrator and above only; saved before it applies, as
/// `PUT /config/comms`.
async fn config_layout_rollout_put_handler(
    State(state): State<WsState>,
    headers: HeaderMap,
    body: Result<
        axum::Json<crate::wire::LayoutRolloutSettingsUpdate>,
        axum::extract::rejection::JsonRejection,
    >,
) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    let claims = match state.auth.authenticate_bearer(authorization) {
        Ok(claims) => claims,
        Err(e) => {
            tracing::warn!("/config/layout-rollout write refused: {e}");
            return token_refused(e);
        }
    };
    if !crate::ws_auth::role_at_least_administrator(&claims.role) {
        return administrator_required("changing the layout rollout requires Administrator");
    }
    let axum::Json(update) = match body {
        Ok(body) => body,
        Err(e) => return refuse(StatusCode::BAD_REQUEST, ErrorBody::new(e.body_text())),
    };
    if let Err(e) = crate::layout_rollout_config::check(update.take_limit_s, update.fetches_at_once)
    {
        return refuse(StatusCode::BAD_REQUEST, ErrorBody::new(e.to_string()));
    }
    let ledger = match state.intake.current() {
        crate::ledger::Intake::Ledger(ledger) => Some(ledger),
        crate::ledger::Intake::Volatile => None,
        crate::ledger::Intake::Unavailable | crate::ledger::Intake::Connecting(_) => {
            return refuse(
                StatusCode::SERVICE_UNAVAILABLE,
                ErrorBody::coded(
                    codes::DATABASE_NOT_REACHED,
                    "the fleet database is not reached; the setting could not be kept",
                ),
            );
        }
    };
    let _writes = crate::fleet_settings::write_lock().await;
    if let Some(ledger) = ledger {
        let stored = crate::fleet_settings::StoredLayoutRollout {
            take_limit_s: update.take_limit_s,
            fetches_at_once: update.fetches_at_once,
        };
        if let Err(e) =
            crate::fleet_settings::save(&ledger, crate::fleet_settings::LAYOUT_ROLLOUT, &stored)
                .await
        {
            tracing::error!("/config/layout-rollout could not persist: {e}");
            return refuse(
                StatusCode::INTERNAL_SERVER_ERROR,
                ErrorBody::coded(
                    codes::SETTING_NOT_SAVED,
                    "the layout rollout could not be saved; nothing changed",
                ),
            );
        }
    }
    // Checked above, so this cannot refuse.
    let _ = state
        .run
        .layout_rollout
        .apply(update.take_limit_s, update.fetches_at_once);
    with_cors(axum::Json(layout_rollout_settings_body(&state.run.layout_rollout)).into_response())
}

/// The `/config/clock-tolerance` body for the values the run judges by now.
fn clock_tolerance_settings_body(
    config: &crate::clock_tolerance_config::ClockToleranceConfig,
) -> crate::wire::ClockToleranceSettings {
    use crate::clock_tolerance_config::{MAX_MS, MIN_MS};
    let tolerance = config.tolerance();
    let default = crate::readiness::ClockTolerance::default();
    crate::wire::ClockToleranceSettings {
        warn_ms: tolerance.warn_ms,
        error_ms: tolerance.error_ms,
        min_ms: MIN_MS,
        max_ms: MAX_MS,
        default_warn_ms: default.warn_ms,
        default_error_ms: default.error_ms,
    }
}

/// Serve `GET /config/clock-tolerance` — the robot clock thresholds and the
/// accepted range. Any access token reads.
async fn config_clock_tolerance_get_handler(
    State(state): State<WsState>,
    headers: HeaderMap,
) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    if let Err(e) = state.auth.authenticate_bearer(authorization) {
        tracing::warn!("/config/clock-tolerance request refused: {e}");
        return token_refused(e);
    }
    with_cors(axum::Json(clock_tolerance_settings_body(&state.run.clock_tolerance)).into_response())
}

/// Serve `PUT /config/clock-tolerance` — set the robot clock thresholds.
/// Administrator and above only; saved before they apply, as
/// `PUT /config/comms`.
async fn config_clock_tolerance_put_handler(
    State(state): State<WsState>,
    headers: HeaderMap,
    body: Result<
        axum::Json<crate::wire::ClockToleranceSettingsUpdate>,
        axum::extract::rejection::JsonRejection,
    >,
) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    let claims = match state.auth.authenticate_bearer(authorization) {
        Ok(claims) => claims,
        Err(e) => {
            tracing::warn!("/config/clock-tolerance write refused: {e}");
            return token_refused(e);
        }
    };
    if !crate::ws_auth::role_at_least_administrator(&claims.role) {
        return administrator_required("changing the clock thresholds requires Administrator");
    }
    let axum::Json(update) = match body {
        Ok(body) => body,
        Err(e) => return refuse(StatusCode::BAD_REQUEST, ErrorBody::new(e.body_text())),
    };
    if let Err(e) = crate::clock_tolerance_config::check(update.warn_ms, update.error_ms) {
        return refuse(StatusCode::BAD_REQUEST, ErrorBody::new(e.to_string()));
    }
    let ledger = match state.intake.current() {
        crate::ledger::Intake::Ledger(ledger) => Some(ledger),
        crate::ledger::Intake::Volatile => None,
        crate::ledger::Intake::Unavailable | crate::ledger::Intake::Connecting(_) => {
            return refuse(
                StatusCode::SERVICE_UNAVAILABLE,
                ErrorBody::coded(
                    codes::DATABASE_NOT_REACHED,
                    "the fleet database is not reached; the setting could not be kept",
                ),
            );
        }
    };
    let _writes = crate::fleet_settings::write_lock().await;
    if let Some(ledger) = ledger {
        let stored = crate::fleet_settings::StoredClockTolerance {
            warn_ms: update.warn_ms,
            error_ms: update.error_ms,
        };
        if let Err(e) =
            crate::fleet_settings::save(&ledger, crate::fleet_settings::CLOCK_TOLERANCE, &stored)
                .await
        {
            tracing::error!("/config/clock-tolerance could not persist: {e}");
            return refuse(
                StatusCode::INTERNAL_SERVER_ERROR,
                ErrorBody::coded(
                    codes::SETTING_NOT_SAVED,
                    "the clock thresholds could not be saved; nothing changed",
                ),
            );
        }
    }
    // Checked above, so this cannot refuse.
    let _ = state
        .run
        .clock_tolerance
        .apply(update.warn_ms, update.error_ms);
    with_cors(axum::Json(clock_tolerance_settings_body(&state.run.clock_tolerance)).into_response())
}

/// Refuses a change of the setting at `path` by anyone below Administrator;
/// `needs` words the refusal.
fn setting_writer(
    state: &WsState,
    headers: &HeaderMap,
    path: &str,
    needs: &str,
) -> Result<(), AxumResponse> {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    match state.auth.authenticate_bearer(authorization) {
        Ok(claims) if crate::ws_auth::role_at_least_administrator(&claims.role) => Ok(()),
        Ok(_) => Err(administrator_required(needs)),
        Err(e) => {
            tracing::warn!("{path} write refused: {e}");
            Err(token_refused(e))
        }
    }
}

/// Saves a changed setting under `key`, as `PUT /config/comms` does: a fleet
/// whose database is configured but not reached refuses, and a development fleet
/// without a ledger keeps the change for this run only. `Err` = nothing was
/// saved, and nothing may apply. The caller holds
/// [`write_lock`](crate::fleet_settings::write_lock).
async fn keep_setting<T: serde::Serialize>(
    state: &WsState,
    key: &str,
    value: &T,
) -> Result<(), AxumResponse> {
    let ledger = match state.intake.current() {
        crate::ledger::Intake::Ledger(ledger) => ledger,
        crate::ledger::Intake::Volatile => return Ok(()),
        crate::ledger::Intake::Unavailable | crate::ledger::Intake::Connecting(_) => {
            return Err(refuse(
                StatusCode::SERVICE_UNAVAILABLE,
                ErrorBody::coded(
                    codes::DATABASE_NOT_REACHED,
                    "the fleet database is not reached; the setting could not be kept",
                ),
            ));
        }
    };
    crate::fleet_settings::save(&ledger, key, value)
        .await
        .map_err(|e| {
            tracing::error!("fleet setting `{key}` could not persist: {e}");
            refuse(
                StatusCode::INTERNAL_SERVER_ERROR,
                ErrorBody::coded(
                    codes::SETTING_NOT_SAVED,
                    "the setting could not be saved; nothing changed",
                ),
            )
        })
}

/// The setting saved under `key`, for a change of some of its values to keep the rest of as
/// they are saved. The run's own may be what it started with: its restore has not come to
/// the setting yet, or could not read it, or another host changed it since. `None` with none
/// saved, or no ledger. The caller holds [`write_lock`](crate::fleet_settings::write_lock).
async fn saved_setting<T: serde::de::DeserializeOwned>(
    ledger: Option<&crate::ledger::Ledger>,
    key: &str,
) -> Result<Option<T>, AxumResponse> {
    let Some(ledger) = ledger else {
        return Ok(None);
    };
    crate::fleet_settings::load(ledger, key).await.map_err(|e| {
        tracing::error!("fleet setting `{key}` could not be read for a change of it: {e}");
        refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            ErrorBody::coded(
                codes::SETTING_NOT_SAVED,
                "the setting could not be saved; nothing changed",
            ),
        )
    })
}

/// The `/config/intake` body for the guard the run goes by now.
fn intake_settings_body(
    config: &crate::intake_config::IntakeConfig,
) -> crate::wire::IntakeSettings {
    use crate::intake_config::{MAX_LIVE_ORDERS, MIN_LIVE_ORDERS};
    let count = |orders: usize| u64::try_from(orders).unwrap_or(u64::MAX);
    crate::wire::IntakeSettings {
        max_live_orders: config.chosen(),
        applied_max_live_orders: count(config.limit()),
        default_max_live_orders: count(config.by_robots()),
        min_max_live_orders: MIN_LIVE_ORDERS,
        max_max_live_orders: MAX_LIVE_ORDERS,
    }
}

/// Serve `GET /config/intake` — the live-order guard and its range. Any access
/// token reads.
async fn config_intake_get_handler(
    State(state): State<WsState>,
    headers: HeaderMap,
) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    if let Err(e) = state.auth.authenticate_bearer(authorization) {
        tracing::warn!("/config/intake request refused: {e}");
        return token_refused(e);
    }
    with_cors(axum::Json(intake_settings_body(&state.run.intake_config)).into_response())
}

/// Serve `PUT /config/intake` — set the live-order guard. Administrator and above
/// only; saved before it applies, as `PUT /config/comms`.
async fn config_intake_put_handler(
    State(state): State<WsState>,
    headers: HeaderMap,
    body: Result<
        axum::Json<crate::wire::IntakeSettingsUpdate>,
        axum::extract::rejection::JsonRejection,
    >,
) -> AxumResponse {
    if let Err(refused) = setting_writer(
        &state,
        &headers,
        "/config/intake",
        "changing the order guard requires Administrator",
    ) {
        return refused;
    }
    let axum::Json(update) = match body {
        Ok(body) => body,
        Err(e) => return refuse(StatusCode::BAD_REQUEST, ErrorBody::new(e.body_text())),
    };
    let chosen = crate::intake_config::StoredIntake {
        max_live_orders: update.max_live_orders,
    };
    if let Err(e) = crate::intake_config::check(chosen) {
        return refuse(StatusCode::BAD_REQUEST, ErrorBody::new(e.to_string()));
    }
    let _writes = crate::fleet_settings::write_lock().await;
    if let Err(refused) = keep_setting(&state, crate::fleet_settings::INTAKE, &chosen).await {
        return refused;
    }
    // Checked above, so this cannot refuse.
    let _ = state.run.intake_config.apply(chosen);
    with_cors(axum::Json(intake_settings_body(&state.run.intake_config)).into_response())
}

/// The `/config/network` body for the values the run judges by now.
fn network_settings_body(
    config: &crate::network_config::NetworkConfig,
) -> crate::wire::NetworkSettings {
    use crate::network_config::{
        MAX_PARK_LIMIT_M, MAX_SIZE_FACTOR, MAX_TOLERANCE_M, MIN_PARK_LIMIT_M, MIN_SIZE_FACTOR,
        MIN_TOLERANCE_M, NetworkLimits,
    };
    let now = config.limits();
    let default = NetworkLimits::default();
    crate::wire::NetworkSettings {
        off_graph_size_factor: now.off_graph_size_factor,
        min_off_graph_size_factor: MIN_SIZE_FACTOR,
        max_off_graph_size_factor: MAX_SIZE_FACTOR,
        default_off_graph_size_factor: default.off_graph_size_factor,
        off_graph_tolerance_m: now.off_graph_tolerance_m,
        min_off_graph_tolerance_m: MIN_TOLERANCE_M,
        max_off_graph_tolerance_m: MAX_TOLERANCE_M,
        default_off_graph_tolerance_m: default.off_graph_tolerance_m,
        world_swap_park_limit_m: now.world_swap_park_limit_m,
        min_world_swap_park_limit_m: MIN_PARK_LIMIT_M,
        max_world_swap_park_limit_m: MAX_PARK_LIMIT_M,
        default_world_swap_park_limit_m: default.world_swap_park_limit_m,
    }
}

/// Serve `GET /config/network` — how far a robot may stand from the route network
/// and may be moved before a world swap, with the ranges. Any access token reads.
async fn config_network_get_handler(
    State(state): State<WsState>,
    headers: HeaderMap,
) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    if let Err(e) = state.auth.authenticate_bearer(authorization) {
        tracing::warn!("/config/network request refused: {e}");
        return token_refused(e);
    }
    with_cors(axum::Json(network_settings_body(&state.run.network_config)).into_response())
}

/// Serve `PUT /config/network` — set any of the network limits. Administrator and
/// above only; saved before they apply, as `PUT /config/comms`.
async fn config_network_put_handler(
    State(state): State<WsState>,
    headers: HeaderMap,
    body: Result<
        axum::Json<crate::wire::NetworkSettingsUpdate>,
        axum::extract::rejection::JsonRejection,
    >,
) -> AxumResponse {
    if let Err(refused) = setting_writer(
        &state,
        &headers,
        "/config/network",
        "changing the network limits requires Administrator",
    ) {
        return refused;
    }
    let axum::Json(update) = match body {
        Ok(body) => body,
        Err(e) => return refuse(StatusCode::BAD_REQUEST, ErrorBody::new(e.body_text())),
    };
    let chosen = crate::network_config::StoredNetwork {
        off_graph_size_factor: update.off_graph_size_factor,
        off_graph_tolerance_m: update.off_graph_tolerance_m,
        world_swap_park_limit_m: update.world_swap_park_limit_m,
    };
    if let Err(e) = crate::network_config::check(&chosen) {
        return refuse(StatusCode::BAD_REQUEST, ErrorBody::new(e.to_string()));
    }
    let _writes = crate::fleet_settings::write_lock().await;
    let ledger = match state.intake.current() {
        crate::ledger::Intake::Ledger(ledger) => Some(ledger),
        _ => None,
    };
    let kept = match saved_setting(ledger.as_ref(), crate::fleet_settings::NETWORK).await {
        Ok(kept) => kept,
        Err(refused) => return refused,
    };
    let stored = chosen.or(kept.unwrap_or_else(|| state.run.network_config.saved()));
    if let Err(refused) = keep_setting(&state, crate::fleet_settings::NETWORK, &stored).await {
        return refused;
    }
    state.run.network_config.apply_saved(kept);
    // Checked above, so this cannot refuse.
    let _ = state.run.network_config.apply(chosen);
    with_cors(axum::Json(network_settings_body(&state.run.network_config)).into_response())
}

/// Bearer-check a `/config/retention` request and hand back the live config, or
/// the finished refusal (401 no token, 503 recording/config disabled). Reads
/// take any access token — the same rule as `/timeline`.
fn retention_gate(
    state: &WsState,
    headers: &HeaderMap,
) -> Result<Arc<crate::retention_config::RetentionConfig>, AxumResponse> {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    if let Err(e) = state.auth.authenticate_bearer(authorization) {
        tracing::warn!("/config/retention request refused: {e}");
        return Err(token_refused(e));
    }
    state.retention.clone().ok_or_else(|| {
        refuse(
            StatusCode::SERVICE_UNAVAILABLE,
            ErrorBody::coded(
                codes::RECORDING_OFF,
                "retention config unavailable: recording not configured",
            ),
        )
    })
}

/// Serve `GET /config/retention` (ADR-056) — the two retention windows plus
/// the read-only calendar-day boundary. Any authenticated caller may read; the
/// settings page renders it read-only below Administrator.
async fn config_retention_get_handler(
    State(state): State<WsState>,
    headers: HeaderMap,
) -> AxumResponse {
    let retention = match retention_gate(&state, &headers) {
        Ok(r) => r,
        Err(refused) => return refused,
    };
    with_cors(
        axum::Json(retention_settings_body(
            &retention,
            &state.run.order_retention,
        ))
        .into_response(),
    )
}

/// Serve `PUT /config/retention` (ADR-056) — set both windows and, when given,
/// the order retention. Administrator and above only
/// (`role_at_least_administrator`); the change applies to the running prune
/// threads at once and is persisted for the next restart. A value outside its
/// range or a malformed body is a `400`; a persistence failure is a `500` (the
/// windows took effect this run but may not survive a restart). The order
/// retention applies only once it is saved, and is refused with no database to
/// keep it: a sweep by one the site does not keep would delete orders for good.
async fn config_retention_put_handler(
    State(state): State<WsState>,
    headers: HeaderMap,
    body: Result<axum::Json<crate::wire::RetentionUpdate>, axum::extract::rejection::JsonRejection>,
) -> AxumResponse {
    let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
    let claims = match state.auth.authenticate_bearer(authorization) {
        Ok(claims) => claims,
        Err(e) => {
            tracing::warn!("/config/retention write refused: {e}");
            return token_refused(e);
        }
    };
    if !crate::ws_auth::role_at_least_administrator(&claims.role) {
        return administrator_required("changing retention requires Administrator");
    }
    let Some(retention) = state.retention.clone() else {
        return refuse(
            StatusCode::SERVICE_UNAVAILABLE,
            ErrorBody::coded(
                codes::RECORDING_OFF,
                "retention config unavailable: recording not configured",
            ),
        );
    };
    let axum::Json(update) = match body {
        Ok(body) => body,
        Err(e) => return refuse(StatusCode::BAD_REQUEST, ErrorBody::new(e.body_text())),
    };
    if let Some(Err(e)) = update
        .order_retention_days
        .map(crate::order_retention_config::check)
    {
        return refuse(StatusCode::BAD_REQUEST, ErrorBody::new(e.to_string()));
    }
    let ledger = match state.intake.current() {
        crate::ledger::Intake::Ledger(ledger) => Some(ledger),
        crate::ledger::Intake::Volatile => None,
        // The windows are kept on this host too.
        crate::ledger::Intake::Unavailable if update.order_retention_days.is_none() => None,
        crate::ledger::Intake::Unavailable | crate::ledger::Intake::Connecting(_) => {
            return refuse(
                StatusCode::SERVICE_UNAVAILABLE,
                ErrorBody::coded(
                    codes::DATABASE_NOT_REACHED,
                    "the fleet database is not reached; retention could not be kept",
                ),
            );
        }
    };
    // Applied and saved as one step, so a restore cannot land in between.
    let _writes = crate::fleet_settings::write_lock().await;
    let key = crate::fleet_settings::RETENTION;
    let kept: Option<crate::fleet_settings::StoredRetention> =
        match saved_setting(ledger.as_ref(), key).await {
            Ok(kept) => kept,
            Err(refused) => return refused,
        };
    let orders = &state.run.order_retention;
    let order_retention_days = update
        .order_retention_days
        .or(kept.map_or_else(|| orders.saved_days(), |kept| kept.order_retention_days));
    match retention.set(
        update.ops_history_retention_days,
        update.rewind_retention_hours,
    ) {
        Ok(()) => {}
        Err(crate::retention_config::RetentionError::Invalid(msg)) => {
            return refuse(StatusCode::BAD_REQUEST, ErrorBody::new(msg));
        }
        // This host's file is what it starts with until it has read the database.
        Err(crate::retention_config::RetentionError::Io(e)) if ledger.is_some() => {
            tracing::warn!("/config/retention is kept in the fleet database alone: {e}");
        }
        Err(crate::retention_config::RetentionError::Io(e)) => {
            tracing::error!("/config/retention could not persist: {e}");
            return refuse(
                StatusCode::INTERNAL_SERVER_ERROR,
                ErrorBody::coded(
                    codes::RETENTION_NOT_SAVED,
                    "retention applied for this run but could not be saved",
                ),
            );
        }
    }
    if let Some(ledger) = ledger {
        let stored = crate::fleet_settings::StoredRetention {
            ops_history_retention_days: retention.ops_history_days(),
            rewind_retention_hours: retention.rewind_hours(),
            order_retention_days,
        };
        if let Err(e) = crate::fleet_settings::save(&ledger, key, &stored).await {
            tracing::error!("/config/retention could not reach the fleet database: {e}");
            return refuse(
                StatusCode::INTERNAL_SERVER_ERROR,
                ErrorBody::coded(
                    codes::RETENTION_NOT_SAVED_FOR_PAIR,
                    "retention applied on this host but not saved for the pair",
                ),
            );
        }
    }
    orders.apply_saved(order_retention_days);
    with_cors(axum::Json(retention_settings_body(&retention, orders)).into_response())
}

/// Serve `GET /rewind/manifest` (ADR-042): the recording's shape — closed
/// segments and whether a live tail continues past them. Scanning reads each
/// file's footer only, so this stays cheap at full retention (hundreds of
/// segments).
async fn rewind_manifest_handler(State(state): State<WsState>, headers: HeaderMap) -> AxumResponse {
    let dir = match replay_gate(&state, &headers) {
        Ok(dir) => dir,
        Err(refused) => return refused,
    };
    let segments = match tokio::task::spawn_blocking(move || crate::replay::scan(&dir)).await {
        Ok(segments) => segments,
        Err(e) => {
            tracing::warn!("/rewind/manifest scan task failed: {e}");
            return read_failed("scan failed");
        }
    };
    let manifest = crate::wire::RewindManifest {
        segments: segments
            .into_iter()
            .map(|s| crate::wire::RewindSegment {
                file: s.file,
                wall_start_ms: s.wall_start_ms,
                wall_from_ms: s.wall_from_ms,
                wall_to_ms: s.wall_to_ms,
                run_id: s.run_id,
                sim_from_ms: s.sim_from_ms,
                sim_to_ms: s.sim_to_ms,
                entries: s.entries,
                seekable: s.seekable,
                run: s.run,
            })
            .collect(),
        has_live_tail: state.stream.is_some(),
        default_span_secs: REWIND_WINDOW_DEFAULT_SPAN_SECS,
        max_span_secs: REWIND_WINDOW_MAX_SPAN_SECS,
        current_run: state.run.clock.view().map(|clock| crate::wire::RewindRun {
            run_id: state.first_segment_seq,
            wall_from_ms: clock.first.1,
            sim_from_ms: clock.first.0,
            wall_reached_ms: clock.latest.1,
            sim_reached_ms: clock.latest.0,
        }),
        retention_secs: state
            .retention
            .as_ref()
            .map(|r| r.rewind_hours().saturating_mul(3_600)),
    };
    with_cors(axum::Json(manifest).into_response())
}

/// Query of `GET /rewind/window` — a playback head and an optional span.
#[derive(serde::Deserialize)]
struct RewindWindowQuery {
    /// Window start (sim ms, inclusive), within the run [`window_source`]
    /// resolves. One of this and `at_wall_ms`.
    ///
    /// [`window_source`]: crate::replay::window_source
    at_ms: Option<u64>,
    /// Window start as a frame wall-clock ms: names one run, whose sim time
    /// there starts the window. One of this and `at_ms`.
    at_wall_ms: Option<u64>,
    /// Window length (seconds); absent = [`REWIND_WINDOW_DEFAULT_SPAN_SECS`],
    /// clamped to 1..=[`REWIND_WINDOW_MAX_SPAN_SECS`].
    span_secs: Option<u32>,
}

impl RewindWindowQuery {
    /// The window's start; `None` unless exactly one of the two is named.
    fn start(&self) -> Option<crate::replay::WindowStart> {
        match (self.at_ms, self.at_wall_ms) {
            (Some(at_ms), None) => Some(crate::replay::WindowStart::Sim(at_ms)),
            (None, Some(wall_ms)) => Some(crate::replay::WindowStart::Wall(wall_ms)),
            _ => None,
        }
    }
}

/// This run as a wall-clock seek sees it; `None` before its first frame.
fn current_run(state: &WsState) -> Option<crate::replay::CurrentRun> {
    state
        .run
        .clock
        .view()
        .map(|clock| crate::replay::CurrentRun {
            run_id: state.first_segment_seq,
            clock,
        })
}

/// Serve `GET /rewind/window` (ADR-042): the server seeks — the summary
/// chunk index picks the chunks covering the head, only those decompress, and
/// the transfer scales with the span watched.
///
/// The sim clock repeats across runs, so the window resolves to one run
/// ([`crate::replay::window_source`]): this run wherever it has reached the
/// window's start, sealed or not, else the latest earlier run covering it.
/// This run's live tail (event stream) is appended for sim times past its last
/// closed entry; an earlier run's window has none.
async fn rewind_window_handler(
    State(state): State<WsState>,
    Query(query): Query<RewindWindowQuery>,
    headers: HeaderMap,
) -> AxumResponse {
    let dir = match replay_gate(&state, &headers) {
        Ok(dir) => dir,
        Err(refused) => return refused,
    };
    let span_secs = query
        .span_secs
        .unwrap_or(REWIND_WINDOW_DEFAULT_SPAN_SECS)
        .clamp(1, REWIND_WINDOW_MAX_SPAN_SECS);
    let span_ms = u64::from(span_secs).saturating_mul(1_000);
    let Some(start) = query.start() else {
        return refuse(
            StatusCode::BAD_REQUEST,
            ErrorBody::new("name the window start by one of at_ms and at_wall_ms"),
        );
    };

    let first_seq = state.first_segment_seq;
    let reached_ms = state
        .run
        .reached_ms
        .load(std::sync::atomic::Ordering::Relaxed);
    let current = current_run(&state);
    let closed = tokio::task::spawn_blocking(move || {
        let segments = crate::replay::scan(&dir);
        let (source, at_ms, seek) = crate::replay::resolve_window(
            &segments,
            first_seq,
            reached_ms,
            current.as_ref(),
            start,
            span_ms,
        );
        let end_ms = at_ms.saturating_add(span_ms);
        crate::replay::read_closed_window(&source.segments, at_ms, end_ms, REWIND_WINDOW_MAX_BYTES)
            .map(|slice| (slice, source.live_tail, at_ms, end_ms, seek))
    })
    .await;
    let (mut slice, live_tail, at_ms, end_ms, seek) = match closed {
        Ok(Ok(parts)) => parts,
        Ok(Err(e)) => {
            tracing::warn!("/rewind/window read failed: {e}");
            return read_failed("segment read failed");
        }
        Err(e) => {
            tracing::warn!("/rewind/window task failed: {e}");
            return read_failed("segment read failed");
        }
    };

    // Live tail: only for this run's window, past its sealed coverage.
    if !slice.truncated
        && live_tail
        && let Some(stream) = &state.stream
    {
        let closed_end = slice
            .entries
            .last()
            .map_or(at_ms.saturating_sub(1), |e| e.sim_time_ms);
        if closed_end < end_ms {
            match stream
                .read_range(
                    state.live_since_wall_ms,
                    closed_end.saturating_add(1),
                    end_ms,
                    REWIND_MAX_ENTRIES,
                )
                .await
            {
                // Ledger copies stay out: the sealed half carries the tick's own
                // order events, and a window is one shape end to end.
                Ok(tail) => slice
                    .entries
                    .extend(tail.into_iter().filter(|e| e.seq.is_none())),
                Err(e) => tracing::warn!("/rewind/window live tail read failed: {e}"),
            }
        }
    }

    let window = crate::wire::RewindWindow {
        entries: slice
            .entries
            .into_iter()
            .map(|e| crate::wire::RewindEntry {
                sim_time_ms: e.sim_time_ms,
                kind: e.kind,
                payload: e.payload,
            })
            .collect(),
        truncated: slice.truncated,
        run_id: seek.map(|s| s.run_id),
        sim_from_ms: seek.map(|s| s.sim_ms),
    };
    with_cors(axum::Json(window).into_response())
}

/// Buckets a `GET /rewind/marks` request gets when it names none.
const REWIND_MARKS_DEFAULT_BUCKETS: u32 = 500;
/// Most buckets a `GET /rewind/marks` request may name.
const REWIND_MARKS_MAX_BUCKETS: u32 = 2_000;

/// Query of `GET /rewind/marks` — a wall-clock track and how finely to bucket it.
#[derive(serde::Deserialize)]
struct RewindMarksQuery {
    /// Track start (frame wall-clock ms, inclusive).
    from_wall_ms: u64,
    /// Track end (frame wall-clock ms, exclusive).
    to_wall_ms: u64,
    /// Buckets across the track; absent = [`REWIND_MARKS_DEFAULT_BUCKETS`],
    /// clamped to 1..=[`REWIND_MARKS_MAX_BUCKETS`].
    buckets: Option<u32>,
}

/// Serve `GET /rewind/marks` (ADR-042): the events along a wall-clock track in
/// buckets, read from the ops-history index (ADR-056), which already holds
/// every event with its frame wall clock and grade. The read is the same size
/// however long the track, and covers every run on it.
async fn rewind_marks_handler(
    State(state): State<WsState>,
    Query(query): Query<RewindMarksQuery>,
    headers: HeaderMap,
) -> AxumResponse {
    let db = match timeline_gate(&state, &headers) {
        Ok(db) => db,
        Err(refused) => return refused,
    };
    let (from_ms, to_ms) = (query.from_wall_ms, query.to_wall_ms);
    if to_ms <= from_ms {
        return refuse(
            StatusCode::BAD_REQUEST,
            ErrorBody::new("to_wall_ms must be after from_wall_ms"),
        );
    }
    let buckets = query
        .buckets
        .unwrap_or(REWIND_MARKS_DEFAULT_BUCKETS)
        .clamp(1, REWIND_MARKS_MAX_BUCKETS);
    let bucket_ms = (to_ms - from_ms).div_ceil(u64::from(buckets)).max(1);
    let marks = match tokio::task::spawn_blocking(move || {
        crate::timeline_index::TimelineIndex::open(&db)?.marks(from_ms, to_ms, bucket_ms)
    })
    .await
    {
        Ok(Ok(marks)) => marks,
        Ok(Err(e)) => {
            tracing::warn!("/rewind/marks query failed: {e}");
            return read_failed("query failed");
        }
        Err(e) => {
            tracing::warn!("/rewind/marks task failed: {e}");
            return read_failed("query failed");
        }
    };
    let body = crate::wire::RewindMarks {
        bucket_ms,
        buckets: marks
            .into_iter()
            .map(|m| crate::wire::RewindMarkBucket {
                index: m.index,
                count: m.count,
                top_grade: m.top_grade,
                event: timeline_row(m.event),
            })
            .collect(),
    };
    with_cors(axum::Json(body).into_response())
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<WsState>,
    headers: HeaderMap,
) -> AxumResponse {
    let offered = headers
        .get(SEC_WEBSOCKET_PROTOCOL)
        .and_then(|v| v.to_str().ok());
    let claims = match state.auth.authenticate(offered) {
        Ok(claims) => claims,
        Err(e) => {
            // Refused before the upgrade, so the browser sees a plain 401 rather
            // than an opened-then-closed socket.
            tracing::warn!("/ws handshake refused: {e}");
            return token_refused(e);
        }
    };

    // The socket outlives the token's remaining lifetime otherwise: a console
    // left open past `exp` would keep streaming on an expired credential.
    let lifetime = Duration::from_secs(seconds_until(claims.exp));
    let mut rx = state.frames.subscribe();
    // A browser that offered subprotocols fails the connection unless the server
    // selects one, so the echo is part of the contract, not decoration.
    ws.protocols([WS_SUBPROTOCOL])
        .on_upgrade(move |socket| async move {
            let expiry = tokio::time::sleep(lifetime);
            tokio::pin!(expiry);
            // Read and write halves are driven together. A write-only loop never sees
            // the client's Close frame, so the browser stays in CLOSING while this
            // task keeps pushing frames at 5 Hz: the client's `onclose` never fires,
            // its connection status stays "connected" on every other screen, and each
            // revisit leaks another socket.
            let (mut sender, mut receiver) = socket.split();
            loop {
                tokio::select! {
                    frame = rx.recv() => {
                        let json = match frame {
                            Ok(json) => json,
                            // A client that fell behind skips to the frames still
                            // held: each is the whole fleet, so none is owed.
                            Err(broadcast::error::RecvError::Lagged(_)) => continue,
                            Err(broadcast::error::RecvError::Closed) => break,
                        };
                        if sender.send(Message::Text((*json).into())).await.is_err() {
                            break;
                        }
                    }
                    incoming = receiver.next() => {
                        // Close, transport error, or end of stream all mean the same
                        // thing here: nobody is listening. The fanout carries no
                        // client-to-server protocol, so anything else is ignored
                        // (axum answers Ping itself).
                        match incoming {
                            None | Some(Err(_) | Ok(Message::Close(_))) => break,
                            Some(Ok(_)) => {}
                        }
                    }
                    () = &mut expiry => {
                        // A distinct private close code so the client can tell "your
                        // credential aged out — refresh and come back" apart from a
                        // dropped server, which it must answer by reconnecting with
                        // the *same* token.
                        let _ = sender.send(Message::Close(Some(CloseFrame {
                            code: CLOSE_TOKEN_EXPIRED,
                            reason: "token expired".into(),
                        }))).await;
                        break;
                    }
                }
            }
        })
}

/// Read sources for the replay and history routes: the two halves of one
/// recording a rewind window stitches (ADR-042) — the live tail in the event
/// stream and the sealed segments on disk — plus the ops-history index and the
/// retention settings. The default has none of them.
#[derive(Default)]
pub struct ReplaySources {
    /// Live tail (`None` = rewind windows have no live tail).
    pub stream: Option<Arc<dyn EventStream>>,
    /// Stream time (Unix ms) this fleet run started. The live tail reads only
    /// entries appended since: the stream outlives restarts, and an earlier
    /// run's entries repeat the sim times a window names. `0` reads all.
    pub live_since_wall_ms: u64,
    /// Sealed-segment directory (`None` = recording disabled → replay 503s).
    pub segments: Option<std::path::PathBuf>,
    /// The number this run's first sealed segment takes: segments numbered from
    /// it on are this run's, earlier ones an earlier run's. `0` = all are this
    /// run's.
    pub first_segment_seq: u64,
    /// Ops-history index db path (`None` = indexing disabled → `/timeline` 503s).
    pub timeline_db: Option<std::path::PathBuf>,
    /// Runtime-mutable retention settings (`None` = recording off →
    /// `/config/retention` 503s). Governs both recording axes (ADR-056).
    pub retention: Option<Arc<crate::retention_config::RetentionConfig>>,
}

/// Where orders come in: the queue the tick drains, and how intake stands with
/// the ledger (ADR-077).
pub struct OrderIntake {
    /// The queue both order surfaces hand accepted orders to.
    pub queue: crate::host_queue::QueuedHost,
    /// Written before accepted, volatile, or refused.
    pub intake: crate::ledger::Intake,
    /// This run's epoch: the `fleet-epoch` header and the run record's key.
    pub epoch: Uuid,
}

/// Run the gRPC server and the WebSocket server until one of them stops.
///
/// # Errors
/// Returns the transport error of whichever server fails first.
pub async fn serve(
    handle: &FleetServerHandle,
    grpc_addr: SocketAddr,
    ws_addr: SocketAddr,
    auth: Arc<WsAuth>,
    replay: ReplaySources,
    orders: OrderIntake,
    transport: probe_tls::ServerTransport,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // One decision serves both surfaces — a fleet whose gRPC is encrypted and
    // whose WebSocket is not would be encrypted in name only (ADR-041). The
    // caller resolves it so the startup banner can name the scheme it actually
    // got instead of a hard-coded one.
    let tls = match transport {
        probe_tls::ServerTransport::Tls(material) => Some(*material),
        probe_tls::ServerTransport::Plaintext => None,
    };

    let mut builder = tonic::transport::Server::builder();
    if let Some(material) = &tls {
        let identity = tonic::transport::Identity::from_pem(&material.cert_pem, &material.key_pem);
        let mut grpc_tls = tonic::transport::ServerTlsConfig::new().identity(identity);
        // The gRPC surface is server-to-server: Solution syncs the fleet and
        // order-sim submits orders over it. Its callers are services, so the identity
        // that matters is a certificate, not a human's token.
        if let Some(ca) = &material.client_ca_pem {
            grpc_tls = grpc_tls.client_ca_root(tonic::transport::Certificate::from_pem(ca.clone()));
        } else {
            tracing::warn!(
                "gRPC is served over TLS without {} — any client that trusts our CA can \
                 submit orders. Loopback only; set it to require client certificates.",
                probe_tls::ENV_CLIENT_CA
            );
        }
        builder = builder.tls_config(grpc_tls)?;
    }

    // Only Solution drives the fleet; only an order source submits orders.
    let grpc = builder
        .add_service(InterceptedService::new(
            FleetGrpc::server(
                handle.commands.clone(),
                handle.connector.clone(),
                orders.intake.clone(),
            ),
            probe_tls::caller::admit(probe_tls::caller::Callers::Solution),
        ))
        .add_service(InterceptedService::new(
            OrderServiceServer::new(
                OrderGrpc::new(orders.queue, orders.intake.clone())
                    .with_epoch(orders.epoch)
                    .with_status(handle.status.clone())
                    .with_commands(handle.commands.clone()),
            ),
            probe_tls::caller::admit(probe_tls::caller::Callers::Orders),
        ))
        .serve(grpc_addr);

    let app = ws_router(
        handle.frames.clone(),
        auth,
        replay,
        handle.commands.clone(),
        orders.intake,
        RunInfo {
            status: handle.status.clone(),
            epoch: orders.epoch,
            comms: Arc::clone(&handle.comms),
            sw_update: Arc::clone(&handle.sw_update),
            drive_stall: Arc::clone(&handle.drive_stall),
            layout_rollout: Arc::clone(&handle.layout_rollout),
            clock_tolerance: Arc::clone(&handle.clock_tolerance),
            intake_config: Arc::clone(&handle.intake_config),
            network_config: Arc::clone(&handle.network_config),
            order_retention: Arc::clone(&handle.order_retention),
            estop_latch: Arc::clone(&handle.estop_latch),
            reached_ms: Arc::clone(&handle.reached_ms),
            clock: Arc::clone(&handle.clock),
            stream_lag: handle.stream_lag.clone(),
            signal_map: Arc::clone(&handle.signal_map),
        },
    );

    tokio::select! {
        r = grpc => r.map_err(Into::into),
        r = async {
            let listener = tokio::net::TcpListener::bind(ws_addr).await?;
            match tls {
                // The browser reaches this surface, so it never asks for a client
                // certificate — operators are authenticated by the access token in
                // the WebSocket subprotocol (ADR-029), which is exactly what TLS is
                // here to stop leaking on the wire.
                Some(material) => {
                    let config = probe_tls::rustls_server_config(&probe_tls::ServerTlsMaterial {
                        client_ca_pem: None,
                        ..material
                    })?;
                    let listener = probe_tls::TlsListener::from_listener(listener, config)?;
                    axum::serve(listener, app).await.map_err(anyhow::Error::from)
                }
                None => axum::serve(listener, app).await.map_err(anyhow::Error::from),
            }
        } => r.map_err(Into::into),
    }
}

/// The standby of a redundant pair answers `GET /status` with `standby` on the
/// fleet's HTTP address, and nothing else, until the caller drops this future
/// on taking the lease. Same TLS rule and bearer check as the full surface.
/// The caller binds `listener`, so that an address already taken stops the
/// start.
///
/// # Errors
///
/// The TLS material does not load.
pub async fn serve_standby_status(
    listener: tokio::net::TcpListener,
    auth: Arc<WsAuth>,
    epoch: Uuid,
    transport: probe_tls::ServerTransport,
    phase: watch::Receiver<crate::runtime::RunState>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    type StandbyState = (Arc<WsAuth>, Uuid, watch::Receiver<crate::runtime::RunState>);
    async fn standby_status(
        State((auth, epoch, phase)): State<StandbyState>,
        headers: HeaderMap,
    ) -> AxumResponse {
        let authorization = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
        if let Err(e) = auth.authenticate_bearer(authorization) {
            return token_refused(e);
        }
        with_cors(
            axum::Json(crate::wire::FleetRunStatus {
                phase: phase.borrow().phase,
                epoch: epoch.to_string(),
                host: crate::ledger::host_name(),
                version: env!("CARGO_PKG_VERSION").to_owned(),
                serving_solution: None,
                handover_overdue: false,
                active_alarms: 0,
                active_alarms_by_grade: crate::wire::alarms_by_grade(std::iter::empty()),
                ledger_stalled: false,
                estop_latched: false,
                estop_latch_unread: false,
                unsent_order_events: None,
                oldest_unsent_order_event_age_ms: None,
                pair_settings: crate::lease::running_settings().into(),
            })
            .into_response(),
        )
    }

    let app = axum::Router::new()
        .route("/status", get(standby_status).options(rewind_preflight))
        .layer(map_response(json_errors))
        .layer(map_response(readable_errors))
        .with_state((auth, epoch, phase));
    match transport {
        probe_tls::ServerTransport::Tls(material) => {
            let config = probe_tls::rustls_server_config(&probe_tls::ServerTlsMaterial {
                client_ca_pem: None,
                ..*material
            })?;
            let listener = probe_tls::TlsListener::from_listener(listener, config)?;
            axum::serve(listener, app).await?;
        }
        probe_tls::ServerTransport::Plaintext => axum::serve(listener, app).await?,
    }
    Ok(())
}

/// `StreamOrderStatus` behaviour, driven through the service impl directly —
/// no socket, so the ordering these assert is the ordering the code produces
/// rather than the one the network happened to deliver.
#[cfg(test)]
mod order_stream_tests {
    use super::*;
    use futures_util::StreamExt;
    use probe_host_interface::{HostInterfacePort, HostOrderState, HostSystem, OrderStatusReport};
    use uuid::Uuid;

    fn service() -> (crate::host_queue::QueuedHost, OrderGrpc) {
        let host = crate::host_queue::QueuedHost::new("test-host", HostSystem::Simulator);
        let service = OrderGrpc {
            host: host.clone(),
            intake: crate::ledger::Intake::Volatile,
            fleet_epoch: Uuid::new_v4().to_string(),
            status: None,
            commands: None,
        };
        (host, service)
    }

    fn report(external_id: &str, state: HostOrderState) -> OrderStatusReport {
        OrderStatusReport::new(external_id, Uuid::new_v4(), state, 0)
    }

    /// The failed equipment handshake an order ended on reaches the wire, and a
    /// report without one leaves the message unset.
    #[test]
    fn the_equipment_failure_an_order_ended_on_reaches_the_wire() {
        use probe_host_interface::{HostEquipmentFailure, HostHandshakeCause, HostTransferPhase};
        let failed = report("MES-E", HostOrderState::Failed).with_equipment_failure(Some(
            HostEquipmentFailure::new(
                Some("P-1".into()),
                HostTransferPhase::After,
                Some(HostHandshakeCause::Interlock),
            ),
        ));
        let wire = proto_status(&crate::host_queue::Published {
            report: failed,
            seq: None,
        });
        let equipment = wire.equipment_failure.expect("set");
        assert_eq!(equipment.port, "P-1");
        assert_eq!(
            equipment.phase,
            probe_proto::order::TransferPhase::After as i32
        );
        assert_eq!(
            equipment.cause,
            probe_proto::order::HandshakeCause::Interlock as i32
        );

        let plain = proto_status(&crate::host_queue::Published {
            report: report("MES-P", HostOrderState::Completed),
            seq: None,
        });
        assert!(plain.equipment_failure.is_none());
    }

    /// What says where a payload is goes upstream in the place's own message, and a report
    /// that says nothing of it leaves those fields unset.
    #[test]
    fn the_grounds_of_a_payloads_place_reach_the_upstream() {
        use probe_host_interface::{
            HostPayloadEvidence as E, HostPayloadGrounds, HostPayloadLocation,
        };
        use probe_proto::order::PayloadEvidence as Wire;

        let aboard = report("MES-1", HostOrderState::Failed).with_ending(
            None,
            Some(HostPayloadLocation::OnRobot {
                robot_id: uuid::Uuid::nil(),
            }),
        );
        let wire = |report: OrderStatusReport| {
            let published = crate::host_queue::Published { report, seq: None };
            proto_status(&published).payload_location.expect("where")
        };
        let plain = wire(aboard.clone());
        assert_eq!(plain.node_id, "");
        assert_eq!(plain.evidence(), Wire::Unspecified);
        assert_eq!(plain.known_at_ms, 0);
        for (evidence, says) in [
            (E::RobotSensor, Wire::RobotSensor),
            (E::EquipmentSensor, Wire::EquipmentSensor),
            (E::Handshake, Wire::Handshake),
            (E::Person, Wire::Person),
            (E::Progress, Wire::Progress),
            (E::PortSensor, Wire::PortSensor),
        ] {
            let told = wire(
                aboard
                    .clone()
                    .with_payload_grounds(Some(HostPayloadGrounds {
                        node_id: Some("B".to_owned()),
                        evidence: Some(evidence),
                        known_at_ms: Some(1_700),
                    })),
            );
            assert_eq!(told.node_id, "B");
            assert_eq!(told.evidence(), says);
            assert_eq!(told.known_at_ms, 1_700);
        }
    }

    /// The refusal of a withdrawal reaches the upstream with the request it answers and the
    /// place of the payload, and the console with when it was. Neither shows one where none
    /// was refused.
    #[test]
    fn a_refused_withdrawal_reaches_the_upstream_and_the_console() {
        use crate::order::{Order, OrderSource, OrderSpec};
        use crate::order_manager::OrderManager;
        use probe_host_interface::{
            HostCancelRefusal, HostCancelRefusalReason as Reason, HostPayloadLocation,
        };
        use probe_proto::order::{CancelRefusalReason as Wire, PayloadPlace};

        let plain = report("MES-1", HostOrderState::Processing);
        let wire = |report: OrderStatusReport| {
            proto_status(&crate::host_queue::Published { report, seq: None })
        };
        assert!(wire(plain.clone()).cancel_refusal.is_none());
        for (reason, request, says, name) in [
            (
                Reason::PayloadAboard,
                Some("m-1"),
                Wire::CancelRefusalPayloadAboard,
                "payload_aboard",
            ),
            (
                Reason::PayloadMayBeAboard,
                None,
                Wire::CancelRefusalPayloadMayBeAboard,
                "payload_may_be_aboard",
            ),
        ] {
            let refusal = HostCancelRefusal::new(request.map(str::to_owned), reason);
            let refused = plain
                .clone()
                .with_ending(None, Some(HostPayloadLocation::Unknown))
                .with_cancel_refusal(refusal);
            let told = wire(refused);
            let refusal = told.cancel_refusal.as_ref().expect("set");
            assert_eq!(refusal.message_id, request.unwrap_or_default());
            assert_eq!(refusal.reason(), says);
            assert_eq!(told.state(), ProtoOrderState::OrderProcessing);
            assert_eq!(told.end_reason(), ProtoEndReason::Unspecified);
            let place = told.payload_location.expect("where it is");
            assert_eq!(place.kind(), PayloadPlace::Unknown);

            let order = Order::new(OrderSource::Mes, OrderSpec::new("A", "B", "pallet"));
            let id = order.id();
            let mut orders = OrderManager::new();
            orders.accept(order, "MES-1", None);
            let live = |orders: &OrderManager| {
                let record = orders.records().first().expect("the order");
                serde_json::to_value(order_live(record, None, None)).expect("JSON")
            };
            assert!(live(&orders).get("cancel_refusal").is_none());
            orders.note_cancel_refused(id, reason, 1_700_000_000_000);
            assert_eq!(
                live(&orders)["cancel_refusal"],
                serde_json::json!({ "reason": name, "at_ms": 1_700_000_000_000_u64 })
            );
        }
    }

    /// The console sees where a job template's order puts its payload down, now and before the
    /// upstream changed it, and nothing where the steps do not tell.
    #[test]
    fn a_job_template_order_shows_where_its_payload_goes() {
        use crate::order::{Order, OrderSource, OrderSpec, OrderStep, StepKind};
        use crate::order_manager::OrderManager;

        let intent = OrderIntent::JobTemplate {
            template_id: "JT-01".to_owned(),
            bindings: std::collections::BTreeMap::new(),
        };
        let step = |kind, at: &str| OrderStep::new(kind, at);
        let steps = vec![step(StepKind::Pick, "P-1"), step(StepKind::Drop, "P-2")];
        for (steps, goes, went) in [
            (steps.clone(), "P-3", Some("P-2")),
            ([steps.clone(), steps].concat(), "", None),
        ] {
            let spec = OrderSpec::from_intent(intent.clone()).with_steps(steps);
            let order = Order::new(OrderSource::Mes, spec);
            let id = order.id();
            let mut orders = OrderManager::new();
            orders.accept(order, "MES-1", None);
            let live = |orders: &OrderManager| order_live(&orders.records()[0], None, None);
            assert_eq!(live(&orders).destination, went.unwrap_or_default());
            orders.set_destination(id, "P-3");
            let row = live(&orders);
            assert_eq!(row.destination, goes);
            assert_eq!(row.destination_changed_from.as_deref(), went);
            assert_eq!(row.origin, "");
        }
    }

    async fn open(
        service: &OrderGrpc,
        order_id: &str,
    ) -> impl futures_util::Stream<Item = Result<ProtoOrderStatus, Status>> + use<> {
        service
            .stream_order_status(Request::new(StreamOrderStatusRequest {
                envelope: None,
                order_id: order_id.to_owned(),
                after_seq: 0,
            }))
            .await
            .expect("stream opens")
            .into_inner()
    }

    /// The next frame, or a failure. A missing frame is the exact regression
    /// these tests guard — waiting forever for it is what the code under test
    /// would do wrong, so the *test* must not do it too.
    async fn next_frame(
        stream: &mut (impl futures_util::Stream<Item = Result<ProtoOrderStatus, Status>> + Unpin),
    ) -> ProtoOrderStatus {
        tokio::time::timeout(std::time::Duration::from_secs(2), stream.next())
            .await
            .expect("a frame within 2s")
            .expect("stream not ended")
            .expect("ok")
    }

    /// The stream carries the fleet's identity as a `fleet-epoch` header, and
    /// two processes carry different ones — that change is what tells a
    /// reconnecting upstream the fleet process restarted.
    #[tokio::test]
    async fn the_stream_stamps_a_per_process_fleet_epoch_header() {
        let req = || {
            Request::new(StreamOrderStatusRequest {
                envelope: None,
                order_id: String::new(),
                after_seq: 0,
            })
        };
        let (_h1, s1) = service();
        let r1 = s1.stream_order_status(req()).await.expect("opens");
        let e1 = r1
            .metadata()
            .get("fleet-epoch")
            .expect("epoch header present")
            .to_str()
            .expect("ascii")
            .to_owned();
        assert!(!e1.is_empty());

        // A second service stands in for a restarted process — a new identity.
        let (_h2, s2) = service();
        let r2 = s2.stream_order_status(req()).await.expect("opens");
        let e2 = r2.metadata().get("fleet-epoch").expect("present");
        assert_ne!(e1.as_str(), e2.to_str().expect("ascii"));
    }

    /// A subscriber that arrives late still learns where things stand. Without
    /// the opening snapshot, an order that reached its terminal state before the
    /// subscription would never be mentioned — there is no further change to
    /// report, so the client would wait for one forever.
    #[tokio::test]
    async fn an_open_stream_names_every_order_it_knows() {
        let (host, service) = service();
        let mut port = host.clone();
        port.report_status(&report("OSIM-1", HostOrderState::Completed))
            .expect("report");
        port.report_status(&report("OSIM-2", HostOrderState::Processing))
            .expect("report");

        let mut stream = Box::pin(open(&service, "").await);
        let mut seen = Vec::new();
        for _ in 0..2 {
            seen.push(next_frame(&mut stream).await.external_id);
        }
        seen.sort();
        assert_eq!(seen, vec!["OSIM-1".to_string(), "OSIM-2".to_string()]);
    }

    /// Live updates arrive after the snapshot.
    #[tokio::test]
    async fn a_report_made_after_subscribing_is_pushed() {
        let (host, service) = service();
        let mut stream = Box::pin(open(&service, "").await);

        let mut port = host.clone();
        port.report_status(&report("OSIM-9", HostOrderState::Processing))
            .expect("report");

        assert_eq!(next_frame(&mut stream).await.external_id, "OSIM-9");
    }

    /// Asking about one order gets one order. The negative half is the point:
    /// without it a stream that ignores the filter passes the positive case.
    #[tokio::test]
    async fn a_filtered_stream_carries_only_that_order() {
        let (host, service) = service();
        let mut port = host.clone();
        port.report_status(&report("OSIM-1", HostOrderState::Processing))
            .expect("report");
        port.report_status(&report("OSIM-2", HostOrderState::Processing))
            .expect("report");

        let mut stream = Box::pin(open(&service, "OSIM-2").await);
        assert_eq!(next_frame(&mut stream).await.external_id, "OSIM-2");

        // Nothing else is waiting — a stream that leaked OSIM-1 would have a
        // second frame ready immediately.
        let more = tokio::time::timeout(std::time::Duration::from_millis(50), stream.next()).await;
        assert!(more.is_err(), "the other order must not be on this stream");
    }

    /// Before the handover an order is refused `UNAVAILABLE` — the upstream
    /// resends it, and it is not counted as refused — and taken once the boot
    /// phase opens.
    #[tokio::test]
    async fn an_order_before_the_handover_is_unavailable_then_taken() {
        let (host, service) = service();
        let (phase, status) = watch::channel(crate::runtime::RunState {
            phase: crate::wire::BootPhase::AwaitingHandover,
            ..Default::default()
        });
        let service = service.with_status(status);
        let order = || {
            Request::new(SubmitOrderRequest {
                envelope: None,
                order_source: "ORDER_SIM".to_owned(),
                kind: ProtoOrderKind::JobTemplate as i32,
                source_zone_id: String::new(),
                dest_zone_id: String::new(),
                payload_type: String::new(),
                priority: None,
                extra_json: String::new(),
                steps: Vec::new(),
                template_id: "JT-01".to_owned(),
                template_bindings: std::collections::HashMap::new(),
                robot: String::new(),
                payload_id: String::new(),
            })
        };

        let refused = service.submit_order(order()).await.expect_err("starting");
        assert_eq!(refused.code(), tonic::Code::Unavailable);
        assert_eq!(refused.message(), STARTING_MESSAGE);
        assert!(host.clone().poll_orders().expect("poll").is_empty());

        phase.send_modify(|s| s.phase = crate::wire::BootPhase::Reclaiming);
        service.submit_order(order()).await.expect("taken");
        assert_eq!(host.clone().poll_orders().expect("poll").len(), 1);
    }

    /// A NUL is no text to the ledger. An order with one anywhere is refused as such at both
    /// doors: told that the ledger is not ready, its upstream would send it again for good.
    /// So is a request about an order.
    #[tokio::test]
    async fn an_order_with_a_nul_is_refused_at_both_doors() {
        let (host, service) = service();
        let order = || SubmitOrderRequest {
            kind: ProtoOrderKind::Transport as i32,
            source_zone_id: "A".to_owned(),
            dest_zone_id: "B".to_owned(),
            payload_type: "tote".to_owned(),
            ..SubmitOrderRequest::default()
        };
        let named = |id: &str| {
            Some(probe_proto::common::MessageEnvelope {
                correlation_id: id.to_owned(),
                message_id: id.to_owned(),
                ..probe_proto::common::MessageEnvelope::default()
            })
        };
        for (what, sent) in [
            (
                "its id",
                SubmitOrderRequest {
                    envelope: named("MES\0-1"),
                    ..order()
                },
            ),
            (
                "a place",
                SubmitOrderRequest {
                    dest_zone_id: "B\0".to_owned(),
                    ..order()
                },
            ),
            (
                "extra data",
                SubmitOrderRequest {
                    extra_json: r#"{"lot":["7\u0000"]}"#.to_owned(),
                    ..order()
                },
            ),
            (
                "the name of extra data",
                SubmitOrderRequest {
                    extra_json: r#"{"lot\u0000":7}"#.to_owned(),
                    ..order()
                },
            ),
        ] {
            let refused = service.submit_order(Request::new(sent)).await;
            let refused = refused.expect_err(what);
            assert_eq!(refused.code(), tonic::Code::InvalidArgument, "{what}");
            assert!(host.clone().poll_orders().expect("poll").is_empty());
        }
        // The two characters that write one in JSON are text like any other.
        let written = SubmitOrderRequest {
            extra_json: r#"{"path":"C:\\u0000"}"#.to_owned(),
            ..order()
        };
        service
            .submit_order(Request::new(written))
            .await
            .expect("taken");

        let console: SubmitOrderBody = serde_json::from_value(serde_json::json!({
            "kind": "transport", "origin": "A", "destination": "B\0", "payload_type": "tote",
        }))
        .expect("a body");
        assert!(build_console_order(console).is_err());

        for (external_id, message_id) in [("MES\0-1", "m-1"), ("MES-1", "m\0-1")] {
            let envelope = || named(message_id);
            let cancel = CancelOrderRequest {
                envelope: envelope(),
                external_id: external_id.to_owned(),
            };
            let refused = service.cancel_order(Request::new(cancel)).await;
            assert_eq!(
                refused.expect_err("refused").code(),
                tonic::Code::InvalidArgument
            );
            let sent_on = ChangeOrderDestinationRequest {
                envelope: envelope(),
                external_id: external_id.to_owned(),
                destination: "B".to_owned(),
            };
            let refused = service
                .change_order_destination(Request::new(sent_on))
                .await;
            assert_eq!(
                refused.expect_err("refused").code(),
                tonic::Code::InvalidArgument
            );
        }
    }

    /// The order's payload id comes through the gRPC intake and the console's body as
    /// sent, an empty one naming none; one too long or holding a control character is
    /// refused before anything is taken.
    #[tokio::test]
    async fn an_orders_payload_id_is_taken_or_refused_at_both_doors() {
        let (host, service) = service();
        let order = |payload_id: &str| {
            Request::new(SubmitOrderRequest {
                envelope: None,
                order_source: "ORDER_SIM".to_owned(),
                kind: ProtoOrderKind::Transport as i32,
                source_zone_id: "A".to_owned(),
                dest_zone_id: "B".to_owned(),
                payload_type: "tote".to_owned(),
                priority: None,
                extra_json: String::new(),
                steps: Vec::new(),
                template_id: String::new(),
                template_bindings: std::collections::HashMap::new(),
                robot: String::new(),
                payload_id: payload_id.to_owned(),
            })
        };
        let console = |payload_id: &str| {
            let body: SubmitOrderBody = serde_json::from_value(serde_json::json!({
                "kind": "transport", "origin": "A", "destination": "B",
                "payload_type": "tote", "payload_id": payload_id,
            }))
            .expect("a body");
            build_console_order(body).map(|order| order.payload_id)
        };
        let longest = "x".repeat(100);
        for (sent, kept) in [
            ("C-1", Some("C-1")),
            (" C-1  ", Some("C-1")),
            ("C-1\r\n", Some("C-1")),
            ("", None),
            ("   ", None),
            (&*longest, Some(&*longest)),
        ] {
            service.submit_order(order(sent)).await.expect("taken");
            let orders = host.clone().poll_orders().expect("poll");
            assert_eq!(orders[0].payload_id.as_deref(), kept, "gRPC {sent:?}");
            assert_eq!(console(sent).map(|id| id.as_deref() == kept), Ok(true));
        }
        for sent in ["x".repeat(101), "C\n1".to_owned()] {
            let refused = service
                .submit_order(order(&sent))
                .await
                .expect_err("refused");
            assert_eq!(refused.code(), tonic::Code::InvalidArgument, "{sent:?}");
            assert!(host.clone().poll_orders().expect("poll").is_empty());
            assert!(console(&sent).is_err(), "console {sent:?}");
        }
    }

    /// A status says which payload was named and which was read, and nothing at all
    /// for an order that has neither.
    #[test]
    fn a_status_carries_the_payloads_identity_and_why_it_ended() {
        use probe_host_interface::{HostEndReason, HostIdentityState, HostPayloadIdentity};
        use probe_proto::order::{EndReason as Why, PayloadIdentityState as State};
        let wire = |edit: &dyn Fn(&mut OrderStatusReport)| {
            let mut report = report("MES-1", HostOrderState::Failed);
            edit(&mut report);
            proto_status(&crate::host_queue::Published { report, seq: None })
        };
        assert_eq!(wire(&|_| {}).payload_identity, None);
        for (state, said) in [
            (None, State::PayloadIdentityUnspecified),
            (
                Some(HostIdentityState::NotScanned),
                State::PayloadIdentityNotScanned,
            ),
            (Some(HostIdentityState::Match), State::PayloadIdentityMatch),
            (
                Some(HostIdentityState::Mismatch),
                State::PayloadIdentityMismatch,
            ),
            (
                Some(HostIdentityState::Unreadable),
                State::PayloadIdentityUnreadable,
            ),
            (
                Some(HostIdentityState::PersonConfirmed),
                State::PayloadIdentityPersonConfirmed,
            ),
        ] {
            let status = wire(&|report| {
                report.payload_identity = Some(HostPayloadIdentity {
                    expected: Some("C-1".to_owned()),
                    scanned: None,
                    state,
                });
            });
            let identity = status.payload_identity.expect("said");
            assert_eq!(
                (
                    identity.expected.as_str(),
                    identity.scanned.as_str(),
                    identity.state
                ),
                ("C-1", "", said as i32)
            );
        }
        let ended = wire(&|report| report.end_reason = Some(HostEndReason::PayloadMismatch));
        assert_eq!(ended.end_reason, Why::PayloadMismatch as i32);
    }

    /// The upstream is told why an order ended in its own words alone: the fleet's own reason
    /// is for the fleet's ledger, and changes nothing of what goes out.
    #[test]
    fn the_fleets_own_reason_does_not_go_to_the_upstream() {
        use probe_host_interface::HostEndReason;
        let mut ended = report("MES-1", HostOrderState::Failed);
        ended.end_reason = Some(HostEndReason::OperatorCancel);
        let wire = |own: Option<&str>| {
            let report = ended.clone().with_fleet_reason(own.map(str::to_owned));
            proto_status(&crate::host_queue::Published { report, seq: None })
        };
        let own = "held_by_person";
        let told = wire(Some(own));
        assert_eq!(told, wire(None));
        assert!(!format!("{told:?}").contains(own), "{told:?}");
    }

    /// The gRPC wire for a `JobTemplate` order: kind + `template_id` + bindings
    /// parse into the `JobTemplate` intent the fleet expands at intake. The
    /// transport fields are empty and irrelevant.
    #[tokio::test]
    async fn a_job_template_submit_order_parses_into_the_job_template_intent() {
        let (host, service) = service();
        let mut template_bindings = std::collections::HashMap::new();
        template_bindings.insert("station".to_owned(), "STK-01".to_owned());
        service
            .submit_order(Request::new(SubmitOrderRequest {
                envelope: None,
                order_source: "ORDER_SIM".to_owned(),
                kind: ProtoOrderKind::JobTemplate as i32,
                source_zone_id: String::new(),
                dest_zone_id: String::new(),
                payload_type: String::new(),
                priority: None,
                extra_json: String::new(),
                steps: Vec::new(),
                template_id: "JT-01".to_owned(),
                template_bindings,
                robot: String::new(),
                payload_id: String::new(),
            }))
            .await
            .expect("a job template order is accepted");

        let mut port = host.clone();
        let orders = port.poll_orders().expect("poll");
        assert_eq!(orders.len(), 1);
        let mut expected = std::collections::BTreeMap::new();
        expected.insert("station".to_owned(), "STK-01".to_owned());
        assert_eq!(
            orders[0].intent,
            probe_host_interface::OrderIntent::JobTemplate {
                template_id: "JT-01".to_owned(),
                bindings: expected,
            }
        );
    }

    /// The wire's `robot` pins any kind of order. A move keeps it in its intent,
    /// where the console's move pin has always been; another kind keeps it on
    /// the order. Empty pins nothing.
    #[tokio::test]
    async fn the_robot_field_pins_an_order_whatever_its_kind() {
        let (host, service) = service();
        let order = |kind: ProtoOrderKind, robot: &str| {
            Request::new(SubmitOrderRequest {
                kind: kind as i32,
                source_zone_id: "M".to_owned(),
                dest_zone_id: "B".to_owned(),
                payload_type: "pallet".to_owned(),
                robot: robot.to_owned(),
                ..Default::default()
            })
        };
        for request in [
            order(ProtoOrderKind::Transport, "R-1"),
            order(ProtoOrderKind::Move, "R-2"),
            order(ProtoOrderKind::Transport, ""),
        ] {
            service.submit_order(request).await.expect("taken");
        }

        let orders = host.clone().poll_orders().expect("poll");
        let pins: Vec<_> = orders.iter().map(|o| o.pinned_robot()).collect();
        assert_eq!(pins, [Some("R-1"), Some("R-2"), None]);
        assert_eq!(orders[0].robot.as_deref(), Some("R-1"));
        assert!(matches!(
            &orders[1].intent,
            probe_host_interface::OrderIntent::Move { robot: Some(r), .. } if r == "R-2"
        ));
        assert_eq!(orders[1].robot, None);
    }

    /// The console pins any kind but a software update, whose targets are its
    /// own `robots`; an empty serial pins nothing.
    #[test]
    fn the_console_pins_every_kind_but_a_software_update() {
        let pin = |body: serde_json::Value| {
            let body: SubmitOrderBody = serde_json::from_value(body).expect("a body");
            let order = build_console_order(body).expect("an order");
            (order.pinned_robot().map(str::to_owned), order.robot)
        };
        assert_eq!(
            pin(serde_json::json!({"kind": "job_template", "template_id": "JT", "robot": "R-1"})),
            (Some("R-1".to_owned()), Some("R-1".to_owned()))
        );
        assert_eq!(
            pin(serde_json::json!({"kind": "move", "destination": "B", "robot": "R-2"})),
            (Some("R-2".to_owned()), None)
        );
        assert_eq!(
            pin(serde_json::json!({"kind": "move", "destination": "B", "robot": ""})),
            (None, None)
        );
        assert_eq!(
            pin(serde_json::json!({
                "kind": "software_update", "release_id": "rel", "robots": ["R-3"], "robot": "R-3"
            })),
            (None, None)
        );
    }

    /// A job template says itself what its orders carry: a payload type sent with one from
    /// the console is not read, as nothing but its own kind's fields is.
    #[test]
    fn a_job_template_order_says_no_payload_of_its_own() {
        let order = |kind: &str| {
            let body = serde_json::json!({
                "kind": kind, "template_id": "JT", "origin": "A", "destination": "B",
                "payload_type": "tote",
            });
            build_console_order(serde_json::from_value(body).expect("a body")).expect("an order")
        };
        assert_eq!(order("transport").payload_type(), Some("tote"));
        assert_eq!(order("job_template").payload_type(), None);
    }

    /// A `JobTemplate` order that does not say **which** course is refused at the
    /// wire (`INVALID_ARGUMENT`) — it never becomes an order.
    #[tokio::test]
    async fn a_job_template_submit_order_needs_a_template_id() {
        let (_host, service) = service();
        let status = service
            .submit_order(Request::new(SubmitOrderRequest {
                envelope: None,
                order_source: "ORDER_SIM".to_owned(),
                kind: ProtoOrderKind::JobTemplate as i32,
                source_zone_id: String::new(),
                dest_zone_id: String::new(),
                payload_type: String::new(),
                priority: None,
                extra_json: String::new(),
                steps: Vec::new(),
                template_id: String::new(),
                template_bindings: std::collections::HashMap::new(),
                robot: String::new(),
                payload_id: String::new(),
            }))
            .await;
        assert_eq!(
            status.expect_err("empty template_id is invalid").code(),
            tonic::Code::InvalidArgument
        );
    }

    /// A software update is a person's decision (ADR-048), taken on the console where
    /// Fleet checks the Administrator rung. The gRPC entrance only proves a service
    /// certificate, so it refuses the kind and queues nothing.
    #[tokio::test]
    async fn a_software_update_over_grpc_is_refused_and_queues_nothing() {
        let (host, service) = service();
        let status = service
            .submit_order(Request::new(SubmitOrderRequest {
                envelope: None,
                order_source: "ORDER_SIM".to_owned(),
                kind: ProtoOrderKind::SoftwareUpdate as i32,
                source_zone_id: String::new(),
                dest_zone_id: String::new(),
                payload_type: String::new(),
                priority: None,
                extra_json: String::new(),
                steps: Vec::new(),
                template_id: String::new(),
                template_bindings: std::collections::HashMap::new(),
                robot: String::new(),
                payload_id: String::new(),
            }))
            .await;
        assert_eq!(
            status.expect_err("a service cannot order an update").code(),
            tonic::Code::PermissionDenied
        );
        let mut port = host.clone();
        assert!(port.poll_orders().expect("poll").is_empty());
    }

    /// The missions an order became travel with its status.
    #[tokio::test]
    async fn the_missions_an_order_became_ride_along() {
        let (host, service) = service();
        let legs = vec![Uuid::new_v4(), Uuid::new_v4()];
        let mut port = host.clone();
        port.report_status(
            &report("OSIM-1", HostOrderState::Processing).with_missions(legs.clone()),
        )
        .expect("report");

        let mut stream = Box::pin(open(&service, "").await);
        let item = next_frame(&mut stream).await;
        assert_eq!(
            item.linked_mission_ids,
            legs.iter().map(ToString::to_string).collect::<Vec<_>>()
        );
    }

    /// Both surfaces answer the same question the same way — they share
    /// `proto_status`, and this is what keeps that true.
    #[tokio::test]
    async fn the_query_and_the_stream_agree() {
        let (host, service) = service();
        let mut port = host.clone();
        port.report_status(
            &report("OSIM-1", HostOrderState::Processing).with_missions(vec![Uuid::new_v4()]),
        )
        .expect("report");

        let queried = service
            .get_order_status(Request::new(GetOrderStatusRequest {
                envelope: None,
                order_id: "OSIM-1".to_owned(),
            }))
            .await
            .expect("status")
            .into_inner();
        let mut stream = Box::pin(open(&service, "OSIM-1").await);
        let streamed = next_frame(&mut stream).await;
        assert_eq!(queried, streamed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_proto::fleet::RobotRoster;

    fn speed(mps: f64) -> probe_proto::fleet::DriveDeclared {
        probe_proto::fleet::DriveDeclared {
            limits: Some(probe_proto::fleet::DriveAxes {
                speed_mps: Some(mps),
                ..Default::default()
            }),
            bands: Vec::new(),
        }
    }

    /// A model's drive facts read off the wire as sent: its tuning, its deck's
    /// accepted payloads and its pair overrides by name. One the kernel would
    /// refuse is refused with the robot named, and a Solution that sends none
    /// gives a model with no facts.
    #[test]
    fn a_models_drive_facts_read_off_the_wire() {
        let config = RobotConfig {
            serial_number: "SIM-09".to_owned(),
            max_payload_kg: Some(300.0),
            slots: vec![probe_proto::fleet::PayloadSlot {
                id: "A1".to_owned(),
                enabled: true,
                payloads: vec!["tote".to_owned()],
                ..Default::default()
            }],
            drive: Some(probe_proto::fleet::DriveProfile {
                tuned: speed(1.4).limits,
                body_mass_kg: Some(150.0),
                support_width_mm: Some(520),
                deck_height_mm: Some(310),
                body_cog_height_mm: Some(240),
                stability_margin: Some(0.6),
            }),
            pair_limits: vec![probe_proto::fleet::PayloadPairLimits {
                payload: "tote".to_owned(),
                declared: Some(speed(0.9)),
            }],
            ..RobotConfig::default()
        };
        let drive = model_drive(&config).expect("read");
        assert_eq!(drive.tuned.speed_mps, Some(1.4));
        assert_eq!(drive.body_mass_kg, Some(150.0));
        assert_eq!(drive.max_payload_kg, Some(300.0));
        assert_eq!(
            (
                drive.support_width_mm,
                drive.deck_height_mm,
                drive.body_cog_height_mm,
                drive.stability_margin
            ),
            (Some(520.0), Some(310.0), Some(240.0), Some(0.6))
        );
        assert_eq!(
            drive.accepts,
            Some(std::collections::BTreeSet::from(["tote".to_owned()]))
        );
        assert_eq!(drive.pairs["tote"].limits.speed_mps, Some(0.9));

        let bad = RobotConfig {
            pair_limits: vec![probe_proto::fleet::PayloadPairLimits {
                payload: "tote".to_owned(),
                declared: Some(speed(0.0)),
            }],
            ..config
        };
        let refused = model_drive(&bad).expect_err("refused").message().to_owned();
        assert!(
            refused.contains("SIM-09") && refused.contains("tote"),
            "{refused}"
        );

        assert_eq!(
            model_drive(&RobotConfig::default()).expect("read"),
            crate::drive_settings::ModelDrive::default()
        );
    }

    /// The declared payloads read off the wire by name, tags written out; a
    /// nameless one or a number the kernel would refuse refuses the catalog.
    #[test]
    fn a_payload_catalog_reads_off_the_wire() {
        let tote = || probe_proto::fleet::PayloadConfig {
            name: "tote".to_owned(),
            weight_kg: Some(20.0),
            length_mm: Some(600),
            width_mm: Some(400),
            height_mm: Some(300),
            pinned: Some(speed(1.0)),
            tags: vec![probe_proto::fleet::PayloadTagPreset {
                name: "fragile".to_owned(),
                declared: Some(speed(0.6)),
                friction: Some(0.3),
            }],
            ..Default::default()
        };
        let catalog = catalog_from_wire(probe_proto::fleet::PayloadCatalog {
            payloads: vec![tote()],
        })
        .expect("read");
        let read = &catalog["tote"];
        assert_eq!(read.weight_kg, Some(20.0));
        assert_eq!(read.pinned.limits.speed_mps, Some(1.0));
        assert_eq!(read.tags[0].name, "fragile");
        assert_eq!(read.tags[0].declared.limits.speed_mps, Some(0.6));
        assert_eq!(read.tags[0].friction, Some(0.3));
        assert_eq!(
            (
                read.length_mm,
                read.width_mm,
                read.height_mm,
                read.cog_height_mm
            ),
            (Some(600.0), Some(400.0), Some(300.0), None)
        );

        let nameless = probe_proto::fleet::PayloadConfig {
            name: String::new(),
            ..tote()
        };
        assert!(
            catalog_from_wire(probe_proto::fleet::PayloadCatalog {
                payloads: vec![nameless],
            })
            .is_err()
        );
        let weightless = probe_proto::fleet::PayloadConfig {
            weight_kg: Some(-5.0),
            ..tote()
        };
        let refused = catalog_from_wire(probe_proto::fleet::PayloadCatalog {
            payloads: vec![weightless],
        })
        .expect_err("refused");
        assert!(refused.message().contains("tote"), "{}", refused.message());
    }

    /// A declared type's exposure limit is read off the wire; a limit of zero
    /// is a mistake and refuses the catalog, naming the type.
    #[test]
    fn a_declared_type_carries_its_exposure_limit_and_zero_is_refused() {
        let limited = |secs| probe_proto::fleet::PayloadCatalog {
            payloads: vec![probe_proto::fleet::PayloadConfig {
                max_exposure_secs: secs,
                name: "tote".to_owned(),
                ..probe_proto::fleet::PayloadConfig::default()
            }],
        };
        let catalog = catalog_from_wire(limited(Some(90))).expect("read");
        assert_eq!(catalog["tote"].max_exposure_secs, Some(90));
        let catalog = catalog_from_wire(limited(None)).expect("read");
        assert_eq!(catalog["tote"].max_exposure_secs, None);
        let refused = catalog_from_wire(limited(Some(0))).expect_err("refused");
        assert!(refused.message().contains("tote"), "{}", refused.message());
    }

    /// What a declared type says of a withdrawal is read off the wire as sent. A word
    /// the fleet does not know refuses no catalog: a Solution a version ahead still
    /// hands over.
    #[test]
    fn a_declared_type_carries_what_becomes_of_a_withdrawal() {
        let says = |word: &str| probe_proto::fleet::PayloadCatalog {
            payloads: vec![probe_proto::fleet::PayloadConfig {
                name: "tote".to_owned(),
                on_cancel: word.to_owned(),
                ..probe_proto::fleet::PayloadConfig::default()
            }],
        };
        for (word, read) in [
            ("", None),
            ("refuse_wait", Some("refuse_wait")),
            ("ask_first", Some("ask_first")),
        ] {
            let catalog = catalog_from_wire(says(word)).expect("read");
            assert_eq!(catalog["tote"].on_cancel.as_deref(), read);
        }
    }

    /// So is what it says of a wrong payload, and of one nobody could read.
    #[test]
    fn a_declared_type_carries_what_becomes_of_a_wrong_or_an_unread_payload() {
        for (word, read, carry_unread) in [
            ("", None, false),
            ("put_away", Some("put_away"), true),
            ("tidy_up", Some("tidy_up"), false),
        ] {
            let catalog = catalog_from_wire(probe_proto::fleet::PayloadCatalog {
                payloads: vec![probe_proto::fleet::PayloadConfig {
                    name: "tote".to_owned(),
                    on_mismatch: word.to_owned(),
                    carry_unread,
                    ..probe_proto::fleet::PayloadConfig::default()
                }],
            })
            .expect("read");
            assert_eq!(catalog["tote"].on_mismatch.as_deref(), read);
            assert_eq!(catalog["tote"].carry_unread, carry_unread);
        }
    }

    /// Whether a type is tracked and how its identifier is read come off the wire as
    /// sent.
    #[test]
    fn a_declared_type_carries_how_it_is_told_apart() {
        for (tracking, rule, read) in [
            (false, "", None),
            (true, "barcode", Some("barcode")),
            (false, "qr", Some("qr")),
        ] {
            let catalog = catalog_from_wire(probe_proto::fleet::PayloadCatalog {
                payloads: vec![probe_proto::fleet::PayloadConfig {
                    name: "tote".to_owned(),
                    instance_tracking: tracking,
                    label_rule: rule.to_owned(),
                    ..probe_proto::fleet::PayloadConfig::default()
                }],
            })
            .expect("read");
            assert_eq!(catalog["tote"].instance_tracking, tracking);
            assert_eq!(catalog["tote"].label_rule.as_deref(), read);
        }
    }

    /// A failed mission's event keeps the English line for old readers and carries the name's
    /// code, values and cause for the console.
    #[test]
    fn a_mission_event_carries_the_name_code_and_the_cause() {
        let spec = MissionSpec::new("Move → P-4").with_name_code(
            "move",
            [("destination".to_owned(), "P-4".to_owned())].into(),
        );
        let mut event = FleetEvent {
            sim_time_ms: 0,
            kind: "MissionFailed".to_owned(),
            category: crate::wire::EventCategory::Mission,
            robot_id: None,
            mission_id: None,
            order_id: None,
            severity: None,
            origin: None,
            detail: Some("no route".to_owned()),
            code: None,
            params: None,
            end_reason: Some("task_failed".to_owned()),
        };
        name_mission_event(&spec, &mut event);
        assert_eq!(event.detail.as_deref(), Some("Move → P-4 — no route"));
        assert_eq!(event.code.as_deref(), Some("move"));
        let params = event.params.as_ref().expect("params");
        assert_eq!(params.get("destination").map(String::as_str), Some("P-4"));
        assert_eq!(params.get("error").map(String::as_str), Some("no route"));
        assert_eq!(event.end_reason.as_deref(), Some("task_failed"));

        // The day's list says why beside the sentence, and of a row with no reason nothing.
        let row = |event: &FleetEvent| {
            let row = index_row_of(event, 1);
            timeline_row(crate::timeline_index::ListedRow { id: 1, row })
        };
        let listed = serde_json::to_value(row(&event)).expect("json");
        assert_eq!(listed["end_reason"], "task_failed");
        assert_eq!(listed["detail"], "Move → P-4 — no route");
        event.end_reason = None;
        let old = serde_json::to_value(row(&event)).expect("json");
        assert!(old.get("end_reason").is_none(), "{old}");
    }
    use probe_router_astar::AstarRouter;
    use probe_scheduler_greedy::GreedyScheduler;
    use probe_traffic_basic::BasicTrafficManager;
    use probe_world::RouteGraph;

    use crate::mission::MissionSpec;
    use crate::task::{Task, TaskDag};

    /// An outcome's ticket is its envelope's `correlation_id`; none, or a value
    /// that is not a UUID, is refused.
    #[test]
    fn an_outcome_names_its_hold_by_the_envelope_ticket() {
        let with = |id: &str| probe_proto::common::MessageEnvelope {
            correlation_id: id.to_owned(),
            ..Default::default()
        };
        let hold = uuid::Uuid::new_v4();
        assert_eq!(
            update_ticket(Some(&with(&hold.to_string()))).ok(),
            Some(hold)
        );
        for refused in [update_ticket(Some(&with(""))), update_ticket(None)] {
            assert_eq!(refused.unwrap_err().code(), tonic::Code::InvalidArgument);
        }
        assert!(update_ticket(Some(&with("hold-1"))).is_err());
    }

    /// The robot id is what every declared fact is kept under, so a roster
    /// naming a robot without one is refused.
    #[test]
    fn a_roster_robot_without_a_robot_id_is_refused() {
        for robot_id in ["", "AMR-1"] {
            let config = RobotConfig {
                robot_id: robot_id.to_string(),
                serial_number: "SIM-01".to_string(),
                ..Default::default()
            };
            let refused = roster_from_configs(vec![config]).expect_err(robot_id);
            assert_eq!(refused.code(), tonic::Code::InvalidArgument);
            assert!(refused.message().contains("SIM-01"), "{refused:?}");
        }
    }

    /// A name two robots share would let an order go to either, and an id declared
    /// twice would mix the facts of the two entries.
    #[test]
    fn a_roster_naming_a_robot_twice_is_refused() {
        let config = |id: uuid::Uuid, serial: &str| RobotConfig {
            robot_id: id.to_string(),
            serial_number: serial.to_string(),
            ..Default::default()
        };
        let (a, b) = (uuid::Uuid::new_v4(), uuid::Uuid::new_v4());
        for (roster, twice) in [
            (vec![config(a, "SIM-01"), config(b, "SIM-01")], "SIM-01"),
            (vec![config(a, "SIM-01"), config(a, "SIM-02")], "SIM-02"),
        ] {
            let refused = roster_from_configs(roster).expect_err(twice);
            assert_eq!(refused.code(), tonic::Code::InvalidArgument);
            assert!(refused.message().contains(twice), "{refused:?}");
        }
        assert!(roster_from_configs(vec![config(a, "SIM-01"), config(b, "SIM-02")]).is_ok());
    }

    /// The declaration carries the model's longer side in metres; a model with no
    /// size (0 on the wire) declares none.
    #[test]
    fn a_roster_declares_the_longer_side_of_the_model() {
        let config = |width_mm, depth_mm| RobotConfig {
            robot_id: uuid::Uuid::new_v4().to_string(),
            serial_number: uuid::Uuid::new_v4().to_string(),
            width_mm,
            depth_mm,
            ..Default::default()
        };
        let sides: Vec<Option<f64>> = roster_from_configs(vec![config(600, 900), config(0, 0)])
            .expect("valid roster")
            .iter()
            .map(|d| d.longer_side_m)
            .collect();
        assert_eq!(sides, vec![Some(0.9), None]);
    }

    /// The declaration carries the model's deviation limits with the heading in
    /// milliradians; a model missing either one (0 on the wire) declares none.
    #[test]
    fn a_roster_declares_the_deviation_limits_of_the_model() {
        let config = |path_deviation_mm, heading_deviation_deg| RobotConfig {
            robot_id: uuid::Uuid::new_v4().to_string(),
            serial_number: uuid::Uuid::new_v4().to_string(),
            path_deviation_mm,
            heading_deviation_deg,
            ..Default::default()
        };
        let limits: Vec<Option<probe_fleet_interface::DeviationLimits>> =
            roster_from_configs(vec![config(500, 45), config(500, 0), config(0, 45)])
                .expect("valid roster")
                .iter()
                .map(|d| d.deviation)
                .collect();
        assert_eq!(
            limits,
            vec![
                Some(probe_fleet_interface::DeviationLimits {
                    path_mm: 500,
                    heading_mrad: 785,
                }),
                None,
                None
            ]
        );
    }

    /// A model's setting outside its limits leaves its group out of the declaration and
    /// is named; the robot keeps the others, and the rest of the roster stands.
    #[test]
    fn a_models_wrong_setting_costs_its_group_and_not_the_roster() {
        use probe_proto::fleet::{PanelSettings, RobotModelSettings, StartWarningSettings};

        let config = |warning_ms| RobotConfig {
            robot_id: uuid::Uuid::new_v4().to_string(),
            serial_number: uuid::Uuid::new_v4().to_string(),
            settings: Some(RobotModelSettings {
                start_warning: Some(StartWarningSettings {
                    standstill_ms: None,
                    warning_ms: Some(warning_ms),
                }),
                panel: Some(PanelSettings {
                    long_press_ms: Some(10_000),
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        let declared: Vec<_> = roster_from_configs(vec![config(0), config(2_000)])
            .expect("the roster stands")
            .into_iter()
            .map(|d| (d.settings.settings.groups(), d.settings.refused))
            .collect();
        assert_eq!(
            declared,
            [
                (
                    vec!["panel"],
                    vec![probe_fleet_interface::SettingRefused::new(
                        "start_warning.warning_ms",
                        "out_of_range"
                    )]
                ),
                (vec!["start_warning", "panel"], Vec::new()),
            ]
        );
    }

    /// The declaration carries the model's body, its depth along the heading,
    /// with its field margins: the default side margin when the Solution sends
    /// none, and the side margin for a front margin it does not send; a model
    /// missing a side (0 on the wire) declares no footprint.
    #[test]
    fn a_roster_declares_the_footprint_and_field_margins_of_the_model() {
        let config =
            |width_mm, depth_mm, field_side_margin_mm, field_front_margin_mm| RobotConfig {
                robot_id: uuid::Uuid::new_v4().to_string(),
                serial_number: uuid::Uuid::new_v4().to_string(),
                width_mm,
                depth_mm,
                field_side_margin_mm,
                field_front_margin_mm,
                ..Default::default()
            };
        let footprints: Vec<Option<crate::node_pairs::Footprint>> = roster_from_configs(vec![
            config(1300, 2100, Some(200), Some(900)),
            config(1300, 2100, Some(200), None),
            config(1300, 2100, None, None),
            config(0, 2100, Some(200), Some(900)),
        ])
        .expect("valid roster")
        .iter()
        .map(|d| d.footprint)
        .collect();
        let carrier = |field_side_margin_m, field_front_margin_m| {
            Some(crate::node_pairs::Footprint {
                length_m: 2.1,
                width_m: 1.3,
                field_side_margin_m,
                field_front_margin_m,
            })
        };
        let default = crate::node_pairs::DEFAULT_FIELD_SIDE_MARGIN_M;
        assert_eq!(
            footprints,
            vec![
                carrier(0.2, 0.9),
                carrier(0.2, 0.2),
                carrier(default, default),
                None
            ]
        );
    }

    #[test]
    fn calendar_day_window_spans_one_local_day() {
        // An explicit day: [midnight, next midnight) in server-local time. Span
        // is ~24h — asserted loosely so a DST day (23h/25h) still passes.
        let (from, to) = calendar_day_window(Some("2025-06-15"));
        assert!(from < to, "window is non-empty");
        let span_h = (to - from) / 3_600_000;
        assert!((23..=25).contains(&span_h), "≈ one day, got {span_h}h");
        // A malformed day falls back to today, still a valid non-empty window.
        let (tf, tt) = calendar_day_window(Some("not-a-date"));
        assert!(tf < tt);
        // Default (today) matches the fallback.
        let (df, dt) = calendar_day_window(None);
        assert_eq!(
            (df, dt),
            (tf, tt),
            "absent day = today = malformed fallback"
        );
    }

    #[test]
    fn a_rolling_throughput_window_ends_just_past_now_and_keeps_to_its_bounds() {
        let now = 10 * 86_400_000;
        assert_eq!(rolling_window(60, now), (now + 1 - 3_600_000, now + 1));
        assert_eq!(rolling_window(1, now).1 - rolling_window(1, now).0, 600_000);
        assert_eq!(
            rolling_window(10_000, now).1 - rolling_window(10_000, now).0,
            86_400_000
        );
        assert_eq!(
            rolling_window(60, 1_000),
            (0, 1_001),
            "no window before the epoch"
        );
    }

    fn runtime() -> FleetRuntime {
        FleetRuntime::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(RouteGraph::default())),
            Box::new(BasicTrafficManager::new()),
        )
    }

    fn a_mission() -> Mission {
        let dag = TaskDag::new(vec![Task::new("navigate")]).unwrap();
        Mission::new(MissionSpec::new("m"), dag)
    }

    #[test]
    fn no_extra_data_parses_to_absence() {
        assert_eq!(order_extra_json("").expect("empty is fine"), None);
    }

    /// An order that names no priority is normal, not the least urgent, and a
    /// number that names no level is refused, not read as the most urgent.
    #[test]
    fn an_order_without_a_priority_is_normal_and_an_unknown_one_is_refused() {
        use probe_proto::order::OrderPriority;

        assert_eq!(u32::from(order_priority(None).expect("normal")), 1);
        for (level, rank) in [
            (OrderPriority::Low, 0),
            (OrderPriority::Normal, 1),
            (OrderPriority::High, 2),
            (OrderPriority::Urgent, 3),
        ] {
            let read = order_priority(Some(level.into())).expect("a level");
            assert_eq!(u32::from(read), rank);
        }
        for unknown in [-1, 4, i32::MAX] {
            let refused = order_priority(Some(unknown)).expect_err("no level");
            assert_eq!(refused.code(), tonic::Code::InvalidArgument);
        }
    }

    /// A capability's parameters reach the robot's declaration as written, and a
    /// roster with one the contract does not read is refused, naming the robot.
    #[test]
    fn capability_params_reach_the_declaration_or_refuse_the_roster() {
        let roster = |id: &str, param: &str| {
            roster_from_configs(vec![RobotConfig {
                robot_id: Uuid::new_v4().to_string(),
                serial_number: "amr-1".to_owned(),
                capabilities: vec!["manipulation".to_owned()],
                capability_params: std::iter::once((id.to_owned(), param.to_owned())).collect(),
                ..Default::default()
            }])
        };
        let taken = roster("manipulation", r#"{"max_reach_mm": 900}"#).expect("taken");
        assert_eq!(
            taken[0].capabilities.param("manipulation"),
            Some(&serde_json::json!({"max_reach_mm": 900}))
        );
        for (id, param) in [
            ("manipulation", "900"),
            ("manipulation", "{"),
            ("manipulation", r#"{"max_reach_mm": "900"}"#),
            ("docking", "{}"),
        ] {
            let refused = roster(id, param).expect_err("refused");
            assert_eq!(refused.code(), tonic::Code::InvalidArgument);
            assert!(refused.message().contains("amr-1"), "{refused}");
        }
    }

    #[test]
    fn well_formed_extra_data_survives_the_boundary() {
        let parsed =
            order_extra_json(r#"{"lift":{"height_mm":350},"lot":"L-1"}"#).expect("valid object");
        assert_eq!(
            parsed,
            Some(serde_json::json!({"lift": {"height_mm": 350}, "lot": "L-1"})),
        );
    }

    #[test]
    fn malformed_extra_data_is_refused_at_the_boundary() {
        let err = order_extra_json("{ not json").expect_err("malformed");
        assert_eq!(err.code(), tonic::Code::InvalidArgument);
    }

    #[test]
    fn extra_data_that_is_not_an_object_is_refused() {
        for raw in ["350", r#""height""#, "[1,2,3]", "null"] {
            let err = order_extra_json(raw).expect_err("non-object");
            assert_eq!(err.code(), tonic::Code::InvalidArgument, "accepted {raw}");
        }
    }

    #[tokio::test]
    async fn submit_then_cancel_over_the_command_channel() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);

        // Submit.
        let (tx, rx) = oneshot::channel();
        handle
            .commands
            .send(ServerCommand::SubmitMission {
                mission: Box::new(a_mission()),
                reply: tx,
            })
            .await
            .unwrap();
        let mission_id = rx.await.unwrap().expect("submit ok");

        // Status reflects the active mission.
        let (tx, rx) = oneshot::channel();
        handle
            .commands
            .send(ServerCommand::Status { reply: tx })
            .await
            .unwrap();
        let status = rx.await.unwrap();
        assert_eq!(status.missions.len(), 1);

        // Cancel it.
        let (tx, rx) = oneshot::channel();
        handle
            .commands
            .send(ServerCommand::CancelMission {
                mission_id,
                reply: tx,
            })
            .await
            .unwrap();
        rx.await.unwrap().expect("cancel ok");

        // Cancelling an unknown mission errors.
        let (tx, rx) = oneshot::channel();
        handle
            .commands
            .send(ServerCommand::CancelMission {
                mission_id: Uuid::new_v4(),
                reply: tx,
            })
            .await
            .unwrap();
        assert!(rx.await.unwrap().is_err());
    }

    /// The loop sleeps to one period after its last deadline, however long the
    /// pass's work took, and starts the count afresh once it falls a period
    /// behind.
    #[test]
    fn the_loop_keeps_its_period_through_its_work_and_restarts_when_behind() {
        let period = Duration::from_millis(200);
        let start = tokio::time::Instant::now();
        let after_work = start + Duration::from_millis(40);
        assert_eq!(next_deadline(start, period, after_work), start + period);
        let far_behind = start + Duration::from_millis(500);
        assert_eq!(next_deadline(start, period, far_behind), far_behind);
    }

    /// Asked to, every pass of the loop times each of its phases, the core's
    /// steps among them.
    #[tokio::test]
    async fn the_loop_times_every_phase_when_asked() {
        use crate::tick_times::{Phase, TickTimes};

        let mut runtime = runtime();
        let times = Arc::new(TickTimes::new(Duration::from_millis(20)));
        runtime.set_tick_times(Arc::clone(&times));
        let _handle = spawn_fleet_loop(runtime, Duration::from_millis(20), None, None, None, None);

        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        while times.summary(Phase::Loop).ticks < 3 {
            assert!(
                tokio::time::Instant::now() < deadline,
                "the loop never passed"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        for phase in Phase::ALL {
            assert!(times.summary(phase).ticks > 0, "{} untimed", phase.name());
        }
    }

    /// A rising order for a test snapshot: the fleet refuses an ordered scope without one.
    fn next_test_order() -> u64 {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    }

    thread_local! {
        /// The session the last [`open_session`] of this test opened: the
        /// request builders below carry it, as a Solution carries its own.
        static TEST_SESSION: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    }

    /// The envelope of a request sent in the session this test opened (none
    /// opened: an empty session id, which the fleet refuses).
    fn test_envelope() -> probe_proto::common::MessageEnvelope {
        in_session(&TEST_SESSION.with(|s| s.borrow().clone()))
    }

    fn sync_request(
        apply_mode: ProtoApplyMode,
        snapshot: Option<ProtoSnapshot>,
    ) -> SyncFleetRequest {
        SyncFleetRequest {
            envelope: Some(test_envelope()),
            fleet_id: "sol-1".to_string(),
            snapshot_hash: "h1".to_string(),
            apply_mode: apply_mode as i32,
            snapshot,
            snapshot_order: next_test_order(),
        }
    }

    /// Declared in the contract, refused out loud. Silently treating it as
    /// DRAIN would tell an operator the fleet had stopped dispatching when it
    /// had not.
    #[tokio::test]
    async fn quiesce_is_refused_rather_than_treated_as_drain() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let grpc = FleetGrpc::new(handle.commands.clone(), None);
        let err = grpc
            .sync_fleet(Request::new(sync_request(
                ProtoApplyMode::ApplyQuiesce,
                Some(ProtoSnapshot::Robots(RobotRoster { robots: Vec::new() })),
            )))
            .await
            .expect_err("quiesce");
        assert_eq!(err.code(), tonic::Code::Unimplemented);
    }

    /// A sync with no scope replaces nothing but looks like it replaced
    /// everything with nothing — the ambiguity is the danger, so it is refused.
    #[tokio::test]
    async fn a_sync_without_a_scope_is_refused() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let grpc = FleetGrpc::new(handle.commands.clone(), None);
        let err = grpc
            .sync_fleet(Request::new(sync_request(ProtoApplyMode::ApplyDrain, None)))
            .await
            .expect_err("no scope");
        assert_eq!(err.code(), tonic::Code::InvalidArgument);
    }

    /// Without an owner the recall has no boundary — an anonymous empty roster
    /// would be indistinguishable from "every solution owns nothing".
    #[tokio::test]
    async fn a_sync_without_an_owner_is_refused() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let grpc = FleetGrpc::new(handle.commands.clone(), None);
        let mut req = sync_request(
            ProtoApplyMode::ApplyDrain,
            Some(ProtoSnapshot::Robots(RobotRoster { robots: Vec::new() })),
        );
        req.fleet_id = String::new();
        let err = grpc
            .sync_fleet(Request::new(req))
            .await
            .expect_err("no owner");
        assert_eq!(err.code(), tonic::Code::InvalidArgument);
    }

    /// The catalogue guard is ADR-038's, and `SyncFleet` must not be a way
    /// around it — a typo and an extension have to stay distinguishable on
    /// every path that carries a declaration.
    #[tokio::test]
    async fn a_sync_declaring_an_unknown_capability_is_refused() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let grpc = FleetGrpc::new(handle.commands.clone(), None);
        start_session(&grpc, "sol-1").await;
        let err = grpc
            .sync_fleet(Request::new(sync_request(
                ProtoApplyMode::ApplyDrain,
                Some(ProtoSnapshot::Robots(RobotRoster {
                    robots: vec![RobotConfig {
                        robot_id: uuid::Uuid::new_v4().to_string(),
                        serial_number: "SIM-01".to_string(),
                        manufacturer: String::new(),
                        capabilities: vec!["navigatoin".to_string()],
                        capability_params: std::collections::HashMap::new(),
                        width_mm: 0,
                        depth_mm: 0,
                        path_deviation_mm: 0,
                        heading_deviation_deg: 0,
                        ..RobotConfig::default()
                    }],
                })),
            )))
            .await
            .expect_err("unknown capability");
        assert_eq!(err.code(), tonic::Code::InvalidArgument);
        assert!(err.message().contains("navigatoin"), "{err:?}");
    }

    // ── The live layer arriving (ADR-068) ────────────────────────────────────
    //
    // The tests below observe only through the contract. Instead of peeking at
    // what the fleet holds, they send the same snapshot again and expect
    // `applied = false` — proof that the first one actually took effect.

    fn override_sync(rows: Vec<(&str, &str, bool)>) -> SyncFleetRequest {
        override_sync_at(rows, 0)
    }

    /// An override snapshot the sender counted as `generation`.
    fn override_sync_at(rows: Vec<(&str, &str, bool)>, generation: u64) -> SyncFleetRequest {
        SyncFleetRequest {
            envelope: Some(test_envelope()),
            fleet_id: "sol-1".to_string(),
            snapshot_hash: String::new(),
            apply_mode: ProtoApplyMode::ApplyDrain as i32,
            snapshot: Some(ProtoSnapshot::Overrides(probe_proto::fleet::OverrideSet {
                overrides: rows
                    .into_iter()
                    .map(
                        |(kind, object_id, enabled)| probe_proto::fleet::ObjectOverride {
                            kind: kind.to_string(),
                            object_id: object_id.to_string(),
                            enabled,
                        },
                    )
                    .collect(),
                generation,
            })),
            snapshot_order: 0,
        }
    }

    fn init_with_overrides(rows: Vec<(&str, &str, bool)>) -> InitFleetRequest {
        InitFleetRequest {
            envelope: Some(test_envelope()),
            solution_id: "sol-1".to_string(),
            world_pack: Vec::new(),
            world_pack_hash: String::new(),
            policy_json: String::new(),
            profile: 0,
            robot_configs: Vec::new(),
            job_templates: Vec::new(),
            payload_catalog: None,
            overrides: rows
                .into_iter()
                .map(
                    |(kind, object_id, enabled)| probe_proto::fleet::ObjectOverride {
                        kind: kind.to_string(),
                        object_id: object_id.to_string(),
                        enabled,
                    },
                )
                .collect(),
            overrides_generation: 0,
        }
    }

    /// The live layer sent with `InitFleet` takes effect as is — **this is the
    /// restart restore.** The fleet may be a fresh process that remembers nothing,
    /// so equipment under repair must come back still under repair.
    #[tokio::test]
    async fn init_fleet_restores_the_live_layer() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let grpc = FleetGrpc::new(handle.commands.clone(), None);
        open_session(&grpc, "sol-1").await;
        let down = uuid::Uuid::new_v4().to_string();
        grpc.init_fleet(Request::new(init_with_overrides(vec![
            ("equipment", "EQ1", false),
            ("robot", &down, false),
        ])))
        .await
        .expect("init ok");

        // Sending the same set again changes nothing, so the first one took effect.
        let echoed = grpc
            .sync_fleet(Request::new(override_sync(vec![
                ("equipment", "EQ1", false),
                ("robot", &down, false),
            ])))
            .await
            .expect("sync ok")
            .into_inner();
        assert!(
            !echoed.applied,
            "InitFleet had already installed the layer, so re-sending it is free"
        );
    }

    /// Sends of the whole live layer can arrive out of order: one older than the
    /// layer in force is answered without being installed, so a link the site
    /// switched off is not switched back on by a late send. A hand-over starts
    /// the count again, and a sender that does not count is always installed.
    #[tokio::test]
    async fn a_late_override_send_does_not_undo_a_later_one() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let grpc = FleetGrpc::new(handle.commands.clone(), None);
        open_session(&grpc, "sol-1").await;
        grpc.init_fleet(Request::new(init_with_overrides(Vec::new())))
            .await
            .expect("init ok");
        let send = |rows: Vec<(&str, &str, bool)>, generation: u64| {
            let grpc = &grpc;
            let request = override_sync_at(rows, generation);
            async move {
                grpc.sync_fleet(Request::new(request))
                    .await
                    .expect("sync ok")
                    .into_inner()
                    .applied
            }
        };
        let off = || vec![("link", "L1", false)];

        assert!(send(off(), 3).await, "the newer layer is installed");
        assert!(!send(Vec::new(), 2).await, "the late, older layer is not");
        assert!(
            !send(off(), 3).await,
            "the newer layer still stands, so re-sending it is free"
        );

        // A hand-over installs whatever it carries and starts the count again.
        open_session(&grpc, "sol-1").await;
        let mut init = init_with_overrides(Vec::new());
        init.overrides_generation = 1;
        grpc.init_fleet(Request::new(init)).await.expect("init ok");
        assert!(send(off(), 2).await, "counted from the hand-over");

        // A sender that does not count is installed as it comes.
        assert!(send(Vec::new(), 0).await);
    }

    // ── The service session (ADR-084) ────────────────────────────────────────

    /// Open a session for `solution`; its id.
    async fn open_session(grpc: &FleetGrpc, solution: &str) -> String {
        let session = grpc
            .open_session(Request::new(OpenSessionRequest {
                envelope: None,
                solution_id: solution.to_owned(),
            }))
            .await
            .expect("session opens")
            .into_inner()
            .session_id;
        TEST_SESSION.with(|s| s.borrow_mut().clone_from(&session));
        session
    }

    /// Open a session for `solution` and finish its `InitFleet`, so syncs are
    /// taken; the session's id.
    async fn start_session(grpc: &FleetGrpc, solution: &str) -> String {
        let session = open_session(grpc, solution).await;
        let mut init = init_with_overrides(Vec::new());
        init.envelope = Some(in_session(&session));
        init.solution_id = solution.to_owned();
        grpc.init_fleet(Request::new(init))
            .await
            .expect("the session's init");
        session
    }

    fn in_session(session: &str) -> probe_proto::common::MessageEnvelope {
        probe_proto::common::MessageEnvelope {
            session_id: session.to_owned(),
            ..Default::default()
        }
    }

    /// `solution`'s `InitFleet` in `session`, carrying `rows` counted as `generation`.
    fn init_in(
        solution: &str,
        session: &str,
        rows: Vec<(&str, &str, bool)>,
        generation: u64,
    ) -> InitFleetRequest {
        let mut init = init_with_overrides(rows);
        init.envelope = Some(in_session(session));
        init.solution_id = solution.to_owned();
        init.overrides_generation = generation;
        init
    }

    /// `solution`'s override `SyncFleet` in `session`.
    fn sync_in(
        solution: &str,
        session: &str,
        rows: Vec<(&str, &str, bool)>,
        generation: u64,
    ) -> SyncFleetRequest {
        let mut sync = override_sync_at(rows, generation);
        sync.envelope = Some(in_session(session));
        sync.fleet_id = solution.to_owned();
        sync
    }

    fn refused_with(status: &Status, token: &str) -> bool {
        status.code() == tonic::Code::FailedPrecondition && status.message().contains(token)
    }

    /// An immediate stop is kept with the person the solution names. A solution that names
    /// nobody, as an older one, leaves it at not known.
    #[tokio::test]
    async fn an_immediate_stop_is_kept_with_who_asked_for_it() {
        use crate::estop_latch::{Person, StoppedBy};
        let person = Person {
            sub: "u-1".to_owned(),
            role: "Manager".to_owned(),
        };
        for asked in [Some(person), None] {
            let handle =
                spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
            let grpc = FleetGrpc::new(handle.commands.clone(), None);
            let session = start_session(&grpc, "sol-1").await;
            grpc.shutdown_fleet(Request::new(ShutdownFleetRequest {
                envelope: Some(in_session(&session)),
                fleet_id: "sol-1".to_owned(),
                mode: probe_proto::fleet::StopMode::Immediate.into(),
                requested_by: asked.clone().map(|by| probe_proto::fleet::Actor {
                    sub: by.sub,
                    role: by.role,
                }),
            }))
            .await
            .expect("the session's stop");
            let state = handle.estop_latch.state();
            assert_eq!(state.stops.len(), 1);
            let by = asked.map_or_else(StoppedBy::unknown, Into::into);
            assert_eq!(state.stops[0].by, by);
        }
    }

    /// A late `InitFleet` of the same session is ordered by generation: it does
    /// not bring back a link a later `SyncFleet` switched off.
    #[tokio::test]
    async fn a_late_init_of_the_same_session_does_not_undo_a_later_sync() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let grpc = FleetGrpc::new(handle.commands.clone(), None);
        let session = open_session(&grpc, "sol-1").await;
        let off = || vec![("link", "L1", false)];

        grpc.init_fleet(Request::new(init_in("sol-1", &session, Vec::new(), 1)))
            .await
            .expect("init ok");
        let newer = grpc
            .sync_fleet(Request::new(sync_in("sol-1", &session, off(), 2)))
            .await
            .expect("sync ok");
        assert!(newer.into_inner().applied, "the newer layer is installed");

        grpc.init_fleet(Request::new(init_in("sol-1", &session, Vec::new(), 1)))
            .await
            .expect("a late init of the session is still answered");
        let echoed = grpc
            .sync_fleet(Request::new(sync_in("sol-1", &session, off(), 2)))
            .await
            .expect("sync ok");
        assert!(
            !echoed.into_inner().applied,
            "the link is still off: the late init did not install its older layer"
        );
    }

    /// After another solution's session opens, the previous session's sends are
    /// refused `stale_session`, whatever their generation, and the new owner's
    /// layer stands.
    #[tokio::test]
    async fn the_previous_sessions_sync_is_refused_and_changes_nothing() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let grpc = FleetGrpc::new(handle.commands.clone(), None);
        let off = || vec![("link", "L1", false)];
        let first = open_session(&grpc, "S1").await;
        grpc.init_fleet(Request::new(init_in("S1", &first, Vec::new(), 100)))
            .await
            .expect("S1 init ok");
        let second = open_session(&grpc, "S2").await;
        grpc.init_fleet(Request::new(init_in("S2", &second, off(), 1)))
            .await
            .expect("S2 init ok");

        let late = grpc
            .sync_fleet(Request::new(sync_in("S1", &first, Vec::new(), 100)))
            .await
            .expect_err("the previous session is over");
        assert!(refused_with(&late, "stale_session"), "{late:?}");
        let same = grpc
            .sync_fleet(Request::new(sync_in("S2", &second, off(), 1)))
            .await
            .expect("S2 sync ok");
        assert!(!same.into_inner().applied, "S2's off layer still stands");
    }

    /// An `InitFleet` or `ShutdownFleet` of a session the fleet has moved on
    /// from is refused before anything of it is applied.
    #[tokio::test]
    async fn the_previous_sessions_init_and_stop_are_refused() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let grpc = FleetGrpc::new(handle.commands.clone(), None);
        let off = || vec![("link", "L1", false)];
        let first = open_session(&grpc, "sol-1").await;
        let second = open_session(&grpc, "sol-1").await;
        grpc.init_fleet(Request::new(init_in("sol-1", &second, off(), 1)))
            .await
            .expect("the current session's init");

        let late = grpc
            .init_fleet(Request::new(init_in("sol-1", &first, Vec::new(), 5)))
            .await
            .expect_err("the previous session's init");
        assert!(refused_with(&late, "stale_session"), "{late:?}");
        let stop = grpc
            .shutdown_fleet(Request::new(ShutdownFleetRequest {
                envelope: Some(in_session(&first)),
                fleet_id: "sol-1".to_owned(),
                mode: 0,
                requested_by: None,
            }))
            .await
            .expect_err("the previous session's stop");
        assert!(refused_with(&stop, "stale_session"), "{stop:?}");

        let same = grpc
            .sync_fleet(Request::new(sync_in("sol-1", &second, off(), 1)))
            .await
            .expect("the current session still serves");
        assert!(!same.into_inner().applied, "the current layer stands");
    }

    /// `owner`'s roster of one robot, hashed `hash`, as a sync in `session`.
    fn roster_in(owner: &str, session: &str, serial: &str, hash: &str) -> SyncFleetRequest {
        SyncFleetRequest {
            envelope: Some(in_session(session)),
            fleet_id: owner.to_owned(),
            snapshot_hash: hash.to_owned(),
            apply_mode: ProtoApplyMode::ApplyDrain as i32,
            snapshot: Some(ProtoSnapshot::Robots(RobotRoster {
                robots: vec![RobotConfig {
                    robot_id: uuid::Uuid::new_v4().to_string(),
                    serial_number: serial.to_owned(),
                    manufacturer: String::new(),
                    capabilities: vec!["navigation".to_owned()],
                    capability_params: std::collections::HashMap::new(),
                    width_mm: 0,
                    depth_mm: 0,
                    path_deviation_mm: 0,
                    heading_deviation_deg: 0,
                    ..RobotConfig::default()
                }],
            })),
            snapshot_order: next_test_order(),
        }
    }

    /// A roster read before another but held up on the network arrives after
    /// it: the fleet keeps the newer one, and says it applied nothing.
    #[tokio::test]
    async fn a_roster_held_up_behind_a_newer_one_does_not_undo_it() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let grpc = FleetGrpc::new(handle.commands.clone(), None);
        let session = start_session(&grpc, "sol-1").await;
        let sync = |serial: &str, hash: &str, order: u64| {
            let mut sync = roster_in("sol-1", &session, serial, hash);
            sync.snapshot_order = order;
            Request::new(sync)
        };
        let newer = grpc
            .sync_fleet(sync("R-B", "hash-b", 6))
            .await
            .expect("newer");
        assert!(newer.into_inner().applied);
        let late = grpc
            .sync_fleet(sync("R-A", "hash-a", 5))
            .await
            .expect("late");
        assert!(!late.into_inner().applied, "the older roster applied");
        let again = grpc
            .sync_fleet(sync("R-B", "hash-b", 7))
            .await
            .expect("again");
        assert!(
            !again.into_inner().applied,
            "the fleet no longer holds the newer roster"
        );

        let unordered = grpc.sync_fleet(sync("R-A", "hash-a", 0)).await;
        assert_eq!(
            unordered.expect_err("no order").code(),
            tonic::Code::InvalidArgument
        );
    }

    /// A snapshot of an ordered scope with no order is refused: an unordered
    /// snapshot held up on the network could undo a newer one.
    #[tokio::test]
    async fn an_ordered_scope_without_a_snapshot_order_is_refused() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let grpc = FleetGrpc::new(handle.commands.clone(), None);
        let session = start_session(&grpc, "sol-1").await;
        let mut request = roster_in("sol-1", &session, "R-A", "hash-a");
        request.snapshot_order = 0;
        let err = grpc
            .sync_fleet(Request::new(request))
            .await
            .expect_err("snapshot_order 0 is not an order");
        assert_eq!(err.code(), tonic::Code::InvalidArgument);
        assert!(
            err.message().contains("snapshot_order"),
            "{}",
            err.message()
        );
    }

    /// The previous solution's stop, sent in its own session after another
    /// solution's session opened, lets it go (its roster is withdrawn) and
    /// leaves the next solution's service, layer and roster as they are. The
    /// same solution's stop from an earlier session is refused: it must not stop
    /// the session that replaced it.
    #[tokio::test]
    async fn a_late_stop_in_the_previous_solutions_session_lets_it_go() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let grpc = FleetGrpc::new(handle.commands.clone(), None);
        let off = || vec![("link", "L1", false)];
        let applied = |request: SyncFleetRequest| {
            let grpc = &grpc;
            async move {
                grpc.sync_fleet(Request::new(request))
                    .await
                    .expect("sync ok")
                    .into_inner()
                    .applied
            }
        };
        let stop = |owner: &str, session: &str| ShutdownFleetRequest {
            envelope: Some(in_session(session)),
            fleet_id: owner.to_owned(),
            mode: 0,
            requested_by: None,
        };

        let first = open_session(&grpc, "sol-a").await;
        grpc.init_fleet(Request::new(init_in("sol-a", &first, Vec::new(), 1)))
            .await
            .expect("sol-a init");
        assert!(applied(roster_in("sol-a", &first, "SIM-A", "ha")).await);
        let second = open_session(&grpc, "sol-b").await;
        grpc.init_fleet(Request::new(init_in("sol-b", &second, off(), 1)))
            .await
            .expect("sol-b init");
        assert!(applied(roster_in("sol-b", &second, "SIM-B", "hb")).await);

        let late = grpc
            .shutdown_fleet(Request::new(stop("sol-a", &first)))
            .await
            .expect("another solution's late stop is answered")
            .into_inner();
        assert!(late.released, "sol-a is let go");
        // sol-a asks for its roster straight at the loop (no session of its own
        // now): the same hash applies again only because the roster was withdrawn.
        let (reply, outcome) = oneshot::channel();
        handle
            .commands
            .send(ServerCommand::SyncRobots {
                owner: "sol-a".to_owned(),
                roster: vec![crate::runtime::RobotDeclaration {
                    serial_number: "SIM-A".to_owned(),
                    robot_id: uuid::Uuid::new_v4(),
                    capabilities: probe_fleet_interface::Capabilities::new(),
                    longer_side_m: None,
                    deviation: None,
                    drive: crate::drive_settings::ModelDrive::default(),
                    settings: crate::robot_settings::DeclaredSettings::default(),
                    slots: Vec::new(),
                    model_id: None,
                    footprint: None,
                }],
                hash: Some("ha".to_owned()),
                reply,
            })
            .await
            .expect("the loop takes it");
        assert!(
            outcome.await.expect("the loop answers").applied,
            "sol-a's roster was withdrawn, so declaring it again applies"
        );
        assert!(
            !applied(roster_in("sol-b", &second, "SIM-B", "hb")).await,
            "sol-b's roster stands, and its session still serves"
        );
        assert!(
            !applied(sync_in("sol-b", &second, off(), 1)).await,
            "sol-b's layer stands"
        );

        let third = open_session(&grpc, "sol-b").await;
        let own = grpc
            .shutdown_fleet(Request::new(stop("sol-b", &second)))
            .await
            .expect_err("the same solution's earlier session");
        assert!(refused_with(&own, "stale_session"), "{own:?}");
        grpc.init_fleet(Request::new(init_in("sol-b", &third, off(), 1)))
            .await
            .expect("the session that replaced it still starts");
    }

    /// A sync is taken only once its session's `InitFleet` has finished.
    #[tokio::test]
    async fn a_sync_before_its_sessions_init_is_refused() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let grpc = FleetGrpc::new(handle.commands.clone(), None);
        let session = open_session(&grpc, "sol-1").await;
        let early = grpc
            .sync_fleet(Request::new(sync_in(
                "sol-1",
                &session,
                vec![("link", "L1", false)],
                1,
            )))
            .await
            .expect_err("before the init");
        assert!(refused_with(&early, "session_not_ready"), "{early:?}");

        grpc.init_fleet(Request::new(init_in("sol-1", &session, Vec::new(), 1)))
            .await
            .expect("init ok");
        let after = grpc
            .sync_fleet(Request::new(sync_in(
                "sol-1",
                &session,
                vec![("link", "L1", false)],
                2,
            )))
            .await
            .expect("after the init");
        assert!(after.into_inner().applied);
    }

    /// A request with no session id is refused out loud, even while a session is
    /// open: it would otherwise skip the fence that keeps a second Solution from
    /// driving the fleet.
    #[tokio::test]
    async fn a_request_without_a_session_is_refused() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let grpc = FleetGrpc::new(handle.commands.clone(), None);
        let session = open_session(&grpc, "sol-1").await;
        grpc.init_fleet(Request::new(init_in("sol-1", &session, Vec::new(), 1)))
            .await
            .expect("init in its session");

        let mut init = init_in("sol-1", &session, Vec::new(), 2);
        init.envelope = None;
        let mut sync = sync_in("sol-1", &session, vec![("link", "L1", false)], 1);
        sync.envelope = None;
        let mut stop = ShutdownFleetRequest {
            envelope: Some(in_session("")),
            fleet_id: "sol-1".to_owned(),
            mode: 0,
            requested_by: None,
        };
        assert_eq!(
            grpc.init_fleet(Request::new(init))
                .await
                .unwrap_err()
                .code(),
            tonic::Code::InvalidArgument
        );
        assert_eq!(
            grpc.sync_fleet(Request::new(sync))
                .await
                .unwrap_err()
                .code(),
            tonic::Code::InvalidArgument
        );
        assert_eq!(
            grpc.shutdown_fleet(Request::new(stop.clone()))
                .await
                .unwrap_err()
                .code(),
            tonic::Code::InvalidArgument
        );
        stop.envelope = None;
        assert_eq!(
            grpc.shutdown_fleet(Request::new(stop))
                .await
                .unwrap_err()
                .code(),
            tonic::Code::InvalidArgument
        );
    }

    /// A software update's outcome is named by its hold ticket, not by a
    /// session: it is answered with no session open and whatever session id it
    /// carries; one with no ticket is refused.
    #[tokio::test]
    async fn a_software_update_outcome_is_not_session_checked() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let grpc = FleetGrpc::new(handle.commands.clone(), None);
        let ticket = uuid::Uuid::new_v4().to_string();
        let envelope = |session: &str, ticket: &str| {
            Some(probe_proto::common::MessageEnvelope {
                session_id: session.to_owned(),
                correlation_id: ticket.to_owned(),
                ..Default::default()
            })
        };
        let robot = uuid::Uuid::new_v4().to_string();
        let installed = |envelope| SoftwareUpdateInstalledRequest {
            envelope,
            robot_id: robot.clone(),
            release_id: "rel-1".to_owned(),
        };
        let answer = grpc
            .software_update_installed(Request::new(installed(envelope("", &ticket))))
            .await
            .expect("answered with no session open");
        assert_eq!(answer.into_inner().reason, "no_held_update");

        let _current = open_session(&grpc, "sol-1").await;
        let stale = uuid::Uuid::new_v4().to_string();
        let answer = grpc
            .software_update_installed(Request::new(installed(envelope(&stale, &ticket))))
            .await
            .expect("answered whatever session it names");
        assert_eq!(answer.into_inner().reason, "no_held_update");
        let settled = |envelope| SoftwareUpdateSettledRequest {
            envelope,
            robot_id: robot.clone(),
            release_id: "rel-1".to_owned(),
            outcome: SoftwareUpdateOutcome::Cancelled as i32,
            reason: String::new(),
        };
        let answer = grpc
            .software_update_settled(Request::new(settled(envelope(&stale, &ticket))))
            .await
            .expect("answered whatever session it names");
        assert_eq!(answer.into_inner().reason, "no_held_update");

        let refused = grpc
            .software_update_installed(Request::new(installed(envelope(&stale, ""))))
            .await
            .expect_err("no ticket");
        assert_eq!(refused.code(), tonic::Code::InvalidArgument);
        let refused = grpc
            .software_update_settled(Request::new(settled(None)))
            .await
            .expect_err("no ticket");
        assert_eq!(refused.code(), tonic::Code::InvalidArgument);

        let by_name = SoftwareUpdateInstalledRequest {
            robot_id: "AMR-1".to_owned(),
            ..installed(envelope("", &ticket))
        };
        let refused = grpc
            .software_update_installed(Request::new(by_name))
            .await
            .expect_err("a name is not a robot id");
        assert_eq!(refused.code(), tonic::Code::InvalidArgument);
        let by_name = SoftwareUpdateSettledRequest {
            robot_id: "AMR-1".to_owned(),
            ..settled(envelope("", &ticket))
        };
        let refused = grpc
            .software_update_settled(Request::new(by_name))
            .await
            .expect_err("a name is not a robot id");
        assert_eq!(refused.code(), tonic::Code::InvalidArgument);
    }

    /// The site's policy rides the hand-over: its payload-hold options are read,
    /// and a known option holding a value outside its vocabulary refuses the
    /// whole hand-over before anything of it is applied (TASK-169).
    #[tokio::test]
    async fn init_fleet_reads_the_site_policy_and_refuses_a_bad_option() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let grpc = FleetGrpc::new(handle.commands.clone(), None);
        open_session(&grpc, "sol-1").await;
        let mut bad = init_with_overrides(vec![("equipment", "EQ1", false)]);
        bad.policy_json = r#"{"payload_hold": {"min_grade": "L9"}}"#.to_owned();
        let refused = grpc
            .init_fleet(Request::new(bad))
            .await
            .expect_err("refused");
        assert_eq!(refused.code(), tonic::Code::InvalidArgument);
        assert!(
            refused.message().contains("policy_json"),
            "{}",
            refused.message()
        );

        let mut good = init_with_overrides(vec![("equipment", "EQ1", false)]);
        good.policy_json =
            r#"{"planner": "x", "payload_hold": {"min_grade": "L3", "on_stop": "wait"}}"#
                .to_owned();
        grpc.init_fleet(Request::new(good)).await.expect("init ok");
        // The refused hand-over applied nothing: the layer arrives only now.
        let echoed = grpc
            .sync_fleet(Request::new(override_sync(vec![(
                "equipment",
                "EQ1",
                false,
            )])))
            .await
            .expect("sync ok")
            .into_inner();
        assert!(!echoed.applied);
    }

    // ── The world InitFleet carries (ADR-039 Amendment 4) ────────────────────

    /// The demo site as a world pack, and the hash it rides under.
    fn demo_pack() -> (Vec<u8>, String) {
        let pack = probe_world::WorldPack {
            manifest: probe_world::WorldPackManifest {
                version: "1.0".to_owned(),
                layout_id: "demo".to_owned(),
                created_at: String::new(),
                description: None,
            },
            world_ir_json: include_str!("../../../deploy/examples/demo-world.ir.json").to_owned(),
            meta_mapping_json: None,
        };
        let hash = pack.compute_hash().0;
        (serde_json::to_vec(&pack).expect("pack"), hash)
    }

    fn init_with_world(world_pack: Vec<u8>, world_pack_hash: String) -> InitFleetRequest {
        InitFleetRequest {
            world_pack,
            world_pack_hash,
            ..init_with_overrides(vec![("equipment", "EQ1", false)])
        }
    }

    async fn world_hash(handle: &FleetServerHandle) -> Option<String> {
        let (tx, rx) = oneshot::channel();
        handle
            .commands
            .send(ServerCommand::WorldStatus { reply: tx })
            .await
            .expect("send");
        rx.await.expect("reply").current
    }

    async fn world_layout(handle: &FleetServerHandle) -> Option<probe_world::BundleRef> {
        let (tx, rx) = oneshot::channel();
        handle
            .commands
            .send(ServerCommand::WorldStatus { reply: tx })
            .await
            .expect("send");
        rx.await.expect("reply").layout
    }

    #[tokio::test]
    async fn init_fleet_installs_the_world_it_carries() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let grpc = FleetGrpc::new(handle.commands.clone(), None);
        open_session(&grpc, "sol-1").await;
        let (pack, hash) = demo_pack();
        grpc.init_fleet(Request::new(init_with_world(pack, hash.clone())))
            .await
            .expect("init ok");
        assert_eq!(world_hash(&handle).await, Some(hash.clone()));
        let layout = world_layout(&handle).await.expect("the world has a layout");
        assert_eq!(
            layout.map, "demo",
            "the map is the pack manifest's layout id"
        );

        // A start without a world keeps the one the fleet runs on.
        grpc.init_fleet(Request::new(init_with_world(Vec::new(), String::new())))
            .await
            .expect("init ok");
        assert_eq!(world_hash(&handle).await, Some(hash));
    }

    /// The roster is in before the world and its chargers: between the two the
    /// fleet ticks, and a robot not yet declared would read as fitted for no
    /// charger.
    #[tokio::test]
    async fn init_fleet_declares_the_robots_before_it_installs_the_world() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        open_session(&FleetGrpc::new(handle.commands.clone(), None), "sol-1").await;

        let (tap, mut tapped) = mpsc::channel(8);
        let (seen, mut order) = mpsc::unbounded_channel();
        let loop_commands = handle.commands.clone();
        tokio::spawn(async move {
            while let Some(command) = tapped.recv().await {
                let step = match &command {
                    ServerCommand::InSession { command, .. } => match **command {
                        ServerCommand::SyncRobots { .. } => Some("roster"),
                        ServerCommand::InstallWorld { .. } => Some("world"),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(step) = step {
                    let _ = seen.send(step);
                }
                let _ = loop_commands.send(command).await;
            }
        });
        let (pack, hash) = demo_pack();
        FleetGrpc::new(tap, None)
            .init_fleet(Request::new(init_with_world(pack, hash)))
            .await
            .expect("init ok");
        assert_eq!(order.recv().await, Some("roster"));
        assert_eq!(order.recv().await, Some("world"));
    }

    /// The receiver judges: a world that does not hash to what it claims is
    /// refused, and nothing else in the hand-over is applied either.
    #[tokio::test]
    async fn a_world_that_does_not_match_its_hash_is_refused_and_nothing_applies() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let grpc = FleetGrpc::new(handle.commands.clone(), None);
        start_session(&grpc, "sol-1").await;
        let (pack, _) = demo_pack();
        let err = grpc
            .init_fleet(Request::new(init_with_world(pack, "0".repeat(64))))
            .await
            .expect_err("tampered");
        assert_eq!(err.code(), tonic::Code::InvalidArgument);
        assert_eq!(world_hash(&handle).await, None);

        // The overrides in the refused hand-over were not installed.
        let echoed = grpc
            .sync_fleet(Request::new(override_sync(vec![(
                "equipment",
                "EQ1",
                false,
            )])))
            .await
            .expect("sync ok")
            .into_inner();
        assert!(echoed.applied, "the refused InitFleet applied nothing");
    }

    // ── Job templates and the payload catalog while running ────────────────────

    fn template_set(target: &str) -> ProtoSnapshot {
        ProtoSnapshot::JobTemplates(probe_proto::fleet::JobTemplateSet {
            templates: vec![JobTemplateConfig {
                template_id: "T1".to_string(),
                steps: vec![probe_proto::order::OrderStep {
                    kind: probe_proto::order::StepKind::StepMove as i32,
                    target: target.to_string(),
                }],
                payload_type: String::new(),
            }],
        })
    }

    fn exposure_catalog(secs: u32) -> probe_proto::fleet::PayloadCatalog {
        probe_proto::fleet::PayloadCatalog {
            payloads: vec![probe_proto::fleet::PayloadConfig {
                name: "chilled".to_string(),
                max_exposure_secs: Some(secs),
                ..probe_proto::fleet::PayloadConfig::default()
            }],
        }
    }

    fn catalog_with_exposure(secs: u32) -> ProtoSnapshot {
        ProtoSnapshot::PayloadCatalog(exposure_catalog(secs))
    }

    async fn applied(grpc: &FleetGrpc, snapshot: ProtoSnapshot) -> bool {
        grpc.sync_fleet(Request::new(sync_request(
            ProtoApplyMode::ApplyDrain,
            Some(snapshot),
        )))
        .await
        .expect("sync ok")
        .into_inner()
        .applied
    }

    /// An edit reaches a running fleet without a restart.
    #[tokio::test]
    async fn job_templates_sync_while_running() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let grpc = FleetGrpc::new(handle.commands.clone(), None);
        start_session(&grpc, "sol-1").await;
        assert!(applied(&grpc, template_set("N-1")).await, "first delivery");
        assert!(
            !applied(&grpc, template_set("N-1")).await,
            "the same set again changes nothing, so the first one took effect"
        );
        assert!(applied(&grpc, template_set("N-2")).await, "an edited step");
    }

    #[tokio::test]
    async fn payload_exposure_limits_sync_while_running() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let grpc = FleetGrpc::new(handle.commands.clone(), None);
        start_session(&grpc, "sol-1").await;
        assert!(
            applied(&grpc, catalog_with_exposure(60)).await,
            "first delivery"
        );
        assert!(
            !applied(&grpc, catalog_with_exposure(60)).await,
            "same set again"
        );
        assert!(
            applied(&grpc, catalog_with_exposure(90)).await,
            "an edited deadline"
        );
    }

    /// A delivered job template with no steps is unusable master data: it is
    /// not installed, so an order naming it is refused `UnknownJobTemplate` at
    /// intake and its id stays free for a resend.
    #[tokio::test]
    async fn an_order_naming_a_template_delivered_without_steps_is_refused() {
        use probe_fleet_interface::{Capabilities, capability};
        use probe_fleet_interface_stub::{StubAdapter, StubAdapterConfig};
        use probe_host_interface::{
            HostOrder, HostOrderState, HostRejectionReason, HostSystem, OrderIntent,
        };

        let node = probe_world::RouteNode {
            enabled: true,
            id: "A".to_owned(),
            label: None,
            position: probe_world::Pose::new(0.0, 0.0, 0.0),
            constraints: vec![],
            service_point: false,
            wait_models: Vec::new(),
            arrival_radius: None,
        };
        let graph = RouteGraph::from_nodes_and_links(vec![node], &[]);
        let mut runtime = runtime().with_world(graph, Vec::new());
        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION);
        runtime.register_robot(crate::session::RobotSession::new(Box::new(
            StubAdapter::new(StubAdapterConfig::new(Uuid::new_v4(), caps, 7)),
        )));
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        runtime.set_host(Box::new(host.clone()));
        let handle = spawn_fleet_loop(runtime, Duration::from_millis(20), None, None, None, None);
        let grpc = FleetGrpc::new(handle.commands.clone(), None);
        start_session(&grpc, "sol-1").await;
        grpc.sync_fleet(Request::new(sync_request(
            ProtoApplyMode::ApplyDrain,
            Some(ProtoSnapshot::JobTemplates(
                probe_proto::fleet::JobTemplateSet {
                    templates: vec![JobTemplateConfig {
                        template_id: "EMPTY".to_string(),
                        steps: Vec::new(),
                        payload_type: String::new(),
                    }],
                },
            )),
        )))
        .await
        .expect("a sync with an empty template is still answered");

        let order = || {
            HostOrder::from_intent(
                "MES-EMPTY",
                OrderIntent::JobTemplate {
                    template_id: "EMPTY".to_owned(),
                    bindings: std::collections::BTreeMap::new(),
                },
            )
        };
        let verdict = |previous: Option<Uuid>| {
            let host = host.clone();
            async move {
                tokio::time::timeout(Duration::from_secs(2), async {
                    loop {
                        if let Some(report) = host.status_of("MES-EMPTY")
                            && Some(report.order_id) != previous
                        {
                            return report;
                        }
                        tokio::time::sleep(Duration::from_millis(10)).await;
                    }
                })
                .await
                .expect("a verdict within 2s")
            }
        };

        host.submit(order());
        let first = verdict(None).await;
        assert_eq!(first.state, HostOrderState::Rejected, "{first:?}");
        assert_eq!(first.reason, Some(HostRejectionReason::UnknownJobTemplate));

        // A refusal frees the id: the resend is judged afresh, not as a duplicate.
        host.submit(order());
        let second = verdict(Some(first.order_id)).await;
        assert_eq!(second.state, HostOrderState::Rejected, "{second:?}");
        assert_eq!(second.reason, Some(HostRejectionReason::UnknownJobTemplate));
    }

    #[test]
    fn a_template_without_steps_is_not_installed() {
        let registry = templates_from_configs(vec![
            JobTemplateConfig {
                template_id: "EMPTY".to_string(),
                steps: Vec::new(),
                payload_type: String::new(),
            },
            JobTemplateConfig {
                template_id: "T1".to_string(),
                steps: vec![probe_proto::order::OrderStep {
                    kind: probe_proto::order::StepKind::StepMove as i32,
                    target: "A".to_string(),
                }],
                payload_type: String::new(),
            },
        ])
        .expect("the set is answered");
        assert_eq!(registry.len(), 1, "only the usable template is held");
    }

    /// The payload type a template says comes over with it, and one sent without, as a
    /// Solution from before the field sends every one, says none.
    #[test]
    fn a_template_is_held_with_the_payload_its_orders_carry() {
        let template = |id: &str, payload_type: &str| JobTemplateConfig {
            template_id: id.to_string(),
            steps: vec![probe_proto::order::OrderStep {
                kind: probe_proto::order::StepKind::StepMove as i32,
                target: "A".to_string(),
            }],
            payload_type: payload_type.to_string(),
        };
        let registry = templates_from_configs(vec![template("T1", "roll"), template("T2", "")])
            .expect("the set is answered");
        assert_eq!(registry.payload_type("T1"), Some("roll"));
        assert_eq!(registry.payload_type("T2"), None);
    }

    /// A half-authored template (a step with no target or no kind) is unusable
    /// like an empty one: it alone is left out, and the rest of the hand-over
    /// still lands. Solution sends every template, declared or not, so refusing
    /// the whole `InitFleet` over one would stop the solution from starting.
    #[tokio::test]
    async fn a_template_with_an_unusable_step_is_left_out_and_init_still_lands() {
        let step =
            |kind: probe_proto::order::StepKind, target: &str| probe_proto::order::OrderStep {
                kind: kind as i32,
                target: target.to_string(),
            };
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let grpc = FleetGrpc::new(handle.commands.clone(), None);
        open_session(&grpc, "sol-1").await;
        let ProtoSnapshot::JobTemplates(good) = template_set("N-1") else {
            unreachable!("built above");
        };
        let mut init = init_with_overrides(Vec::new());
        init.job_templates = good.templates;
        init.job_templates.push(JobTemplateConfig {
            template_id: "NO-TARGET".to_string(),
            steps: vec![step(probe_proto::order::StepKind::StepMove, "")],
            payload_type: String::new(),
        });
        init.job_templates.push(JobTemplateConfig {
            template_id: "NO-KIND".to_string(),
            steps: vec![step(probe_proto::order::StepKind::Unspecified, "A")],
            payload_type: String::new(),
        });
        grpc.init_fleet(Request::new(init))
            .await
            .expect("init lands despite the unusable templates");

        // Only `T1` was installed: syncing it alone changes nothing.
        assert!(!applied(&grpc, template_set("N-1")).await);
    }

    /// `InitFleet` and `SyncFleet` land on one path: what the start delivered is
    /// already in place when the same set is synced.
    #[tokio::test]
    async fn a_sync_repeating_what_init_delivered_is_free() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let grpc = FleetGrpc::new(handle.commands.clone(), None);
        open_session(&grpc, "sol-1").await;
        let mut init = init_with_overrides(Vec::new());
        let ProtoSnapshot::JobTemplates(templates) = template_set("N-1") else {
            unreachable!("built above");
        };
        init.job_templates = templates.templates;
        init.payload_catalog = Some(exposure_catalog(60));
        grpc.init_fleet(Request::new(init)).await.expect("init ok");

        assert!(!applied(&grpc, template_set("N-1")).await);
        assert!(!applied(&grpc, catalog_with_exposure(60)).await);
    }

    // ── Robots connected from their declared channel ───────────

    async fn robot_ids(grpc: &FleetGrpc) -> Vec<uuid::Uuid> {
        let (tx, rx) = oneshot::channel();
        grpc.commands
            .send(ServerCommand::Status { reply: tx })
            .await
            .expect("loop");
        rx.await
            .expect("reply")
            .robots
            .iter()
            .map(|r| r.robot_id)
            .collect()
    }

    fn conduit_roster(robot_id: uuid::Uuid) -> SyncFleetRequest {
        sync_request(
            ProtoApplyMode::ApplyDrain,
            Some(ProtoSnapshot::Robots(RobotRoster {
                robots: vec![RobotConfig {
                    robot_id: robot_id.to_string(),
                    serial_number: "R-7".to_string(),
                    manufacturer: String::new(),
                    capabilities: vec!["conduit".to_string(), "navigation".to_string()],
                    capability_params: std::collections::HashMap::new(),
                    width_mm: 0,
                    depth_mm: 0,
                    path_deviation_mm: 0,
                    heading_deviation_deg: 0,
                    ..RobotConfig::default()
                }],
            })),
        )
    }

    /// A robot that declares `conduit` is connected and registered under its
    /// serial by the roster alone, once, without an env list naming it.
    #[tokio::test]
    async fn a_declared_conduit_robot_is_connected_from_the_roster() {
        use probe_fleet_interface_stub::{StubAdapter, StubAdapterConfig};
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let connector: RobotConnector = Arc::new(|request| {
            Ok(Box::new(StubAdapter::new(StubAdapterConfig::new(
                request.robot_id,
                probe_fleet_interface::Capabilities::new(),
                1,
            )))
                as Box<dyn probe_fleet_interface::FleetInterfacePort>)
        });
        let grpc = FleetGrpc::new(handle.commands.clone(), Some(connector));
        start_session(&grpc, "sol-1").await;
        let id = uuid::Uuid::new_v4();
        assert!(robot_ids(&grpc).await.is_empty());

        grpc.sync_fleet(Request::new(conduit_roster(id)))
            .await
            .expect("sync ok");
        assert_eq!(robot_ids(&grpc).await, [id]);

        let mut again = conduit_roster(id);
        again.snapshot_hash = "h2".to_string();
        grpc.sync_fleet(Request::new(again)).await.expect("sync ok");
        assert_eq!(robot_ids(&grpc).await, [id], "connected once, not per sync");
    }

    /// Two rosters that overlap while a conduit channel is still opening open
    /// it once: the second waits for the first and then finds the robot there.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn overlapping_rosters_open_a_conduit_channel_once() {
        use probe_fleet_interface_stub::{StubAdapter, StubAdapterConfig};
        use std::sync::atomic::{AtomicUsize, Ordering};
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let calls = Arc::new(AtomicUsize::new(0));
        let (release, gate) = std::sync::mpsc::channel::<()>();
        let gate = std::sync::Mutex::new(gate);
        let counted = Arc::clone(&calls);
        let connector: RobotConnector = Arc::new(move |request| {
            counted.fetch_add(1, Ordering::SeqCst);
            gate.lock().expect("gate").recv().expect("released");
            Ok(Box::new(StubAdapter::new(StubAdapterConfig::new(
                request.robot_id,
                probe_fleet_interface::Capabilities::new(),
                1,
            )))
                as Box<dyn probe_fleet_interface::FleetInterfacePort>)
        });
        let grpc = Arc::new(FleetGrpc::new(handle.commands.clone(), Some(connector)));
        start_session(&grpc, "sol-1").await;
        let id = uuid::Uuid::new_v4();
        let sync = |hash: &str| {
            let grpc = Arc::clone(&grpc);
            let mut roster = conduit_roster(id);
            roster.snapshot_hash = hash.to_string();
            tokio::spawn(async move { grpc.sync_fleet(Request::new(roster)).await.map(drop) })
        };

        let first = sync("h1");
        tokio::time::timeout(Duration::from_secs(5), async {
            while calls.load(Ordering::SeqCst) == 0 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("the first roster reaches the connector");
        let second = sync("h2");
        // Room for the second roster to reach the connector if nothing holds it.
        tokio::time::sleep(Duration::from_millis(200)).await;
        release.send(()).expect("gate open");
        release.send(()).expect("gate open");

        first.await.expect("join").expect("first sync ok");
        second.await.expect("join").expect("second sync ok");
        assert_eq!(calls.load(Ordering::SeqCst), 1, "the channel opened once");
        assert_eq!(robot_ids(&grpc).await, [id]);
    }

    /// Without a conduit broker the declaration stands but nothing connects.
    #[tokio::test]
    async fn a_conduit_robot_waits_when_the_fleet_has_no_broker() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let grpc = FleetGrpc::new(handle.commands.clone(), None);
        start_session(&grpc, "sol-1").await;
        grpc.sync_fleet(Request::new(conduit_roster(uuid::Uuid::new_v4())))
            .await
            .expect("the roster is still accepted");
        assert!(robot_ids(&grpc).await.is_empty());
    }

    /// A roster of `ids`, every robot on the conduit channel.
    fn conduit_fleet(ids: &[uuid::Uuid], hash: &str) -> SyncFleetRequest {
        let mut request = sync_request(
            ProtoApplyMode::ApplyDrain,
            Some(ProtoSnapshot::Robots(RobotRoster {
                robots: ids
                    .iter()
                    .enumerate()
                    .map(|(i, id)| RobotConfig {
                        robot_id: id.to_string(),
                        serial_number: format!("R-{i:03}"),
                        capabilities: vec!["conduit".to_string(), "navigation".to_string()],
                        ..RobotConfig::default()
                    })
                    .collect(),
            })),
        );
        request.snapshot_hash = hash.to_string();
        request
    }

    fn stub_conduit(robot_id: uuid::Uuid) -> Box<dyn probe_fleet_interface::FleetInterfacePort> {
        use probe_fleet_interface_stub::{StubAdapter, StubAdapterConfig};
        Box::new(StubAdapter::new(StubAdapterConfig::new(
            robot_id,
            probe_fleet_interface::Capabilities::new(),
            1,
        )))
    }

    /// A roster's robots are registered together: connecting them takes a few
    /// ticks however many there are, not one tick per robot.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_roster_of_conduit_robots_connects_in_a_few_ticks_not_one_per_robot() {
        const ROBOTS: usize = 30;
        let tick = Duration::from_millis(100);
        let handle = spawn_fleet_loop(runtime(), tick, None, None, None, None);
        let connector: RobotConnector = Arc::new(|request| Ok(stub_conduit(request.robot_id)));
        let grpc = FleetGrpc::new(handle.commands.clone(), Some(connector));
        start_session(&grpc, "sol-1").await;
        let ids: Vec<_> = (0..ROBOTS).map(|_| uuid::Uuid::new_v4()).collect();

        let started = std::time::Instant::now();
        grpc.sync_fleet(Request::new(conduit_fleet(&ids, "h1")))
            .await
            .expect("sync ok");
        let took = started.elapsed();

        assert_eq!(robot_ids(&grpc).await.len(), ROBOTS);
        assert!(
            took < tick * 10,
            "{ROBOTS} robots took {took:?}, about one {tick:?} tick each"
        );
    }

    /// A roster call cut off while its channels are opening leaves nothing in the
    /// way: the next roster connects every robot still unconnected, once each.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_roster_cut_off_while_connecting_leaves_the_rest_to_the_next() {
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
        const ROBOTS: usize = 12;
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let ids: Vec<_> = (0..ROBOTS).map(|_| uuid::Uuid::new_v4()).collect();
        let slow = ids[ROBOTS - 1];
        let reached = Arc::new(AtomicBool::new(false));
        let calls = Arc::new(AtomicUsize::new(0));
        let (release, gate) = std::sync::mpsc::channel::<()>();
        let gate = std::sync::Mutex::new(gate);
        let (seen, counted) = (Arc::clone(&reached), Arc::clone(&calls));
        let connector: RobotConnector = Arc::new(move |request| {
            counted.fetch_add(1, Ordering::SeqCst);
            if request.robot_id == slow && !seen.swap(true, Ordering::SeqCst) {
                gate.lock().expect("gate").recv().expect("released");
            }
            Ok(stub_conduit(request.robot_id))
        });
        let grpc = Arc::new(FleetGrpc::new(handle.commands.clone(), Some(connector)));
        start_session(&grpc, "sol-1").await;

        let first = {
            let grpc = Arc::clone(&grpc);
            let roster = conduit_fleet(&ids, "h1");
            tokio::spawn(async move { grpc.sync_fleet(Request::new(roster)).await.map(drop) })
        };
        tokio::time::timeout(Duration::from_secs(5), async {
            while !reached.load(Ordering::SeqCst) {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("the first roster reaches the slow robot");
        first.abort();
        assert!(first.await.is_err_and(|e| e.is_cancelled()));
        release.send(()).expect("gate open");

        tokio::time::timeout(
            Duration::from_secs(5),
            grpc.sync_fleet(Request::new(conduit_fleet(&ids, "h2"))),
        )
        .await
        .expect("the next roster is not held by the one cut off")
        .expect("sync ok");

        let mut connected = robot_ids(&grpc).await;
        connected.sort();
        let mut want = ids.clone();
        want.sort();
        assert_eq!(connected, want, "every robot connected, once");
        assert!(calls.load(Ordering::SeqCst) <= 2 * ROBOTS);
    }

    /// A snapshot replacement, not a delta: a row missing from the list is
    /// **removed**, and removing it returns the object to its design value (which
    /// is why there is no separate "revert" verb).
    #[tokio::test]
    async fn the_overrides_scope_reports_what_it_changed() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let grpc = FleetGrpc::new(handle.commands.clone(), None);
        start_session(&grpc, "sol-1").await;

        let first = grpc
            .sync_fleet(Request::new(override_sync(vec![
                ("link", "L1", false),
                ("node", "N1", false),
            ])))
            .await
            .expect("sync ok")
            .into_inner();
        assert!(first.applied);
        assert_eq!(first.added, 2);
        // An override cannot recall an order already published, so nothing is deferred.
        assert_eq!(first.deferred, 0);

        // Re-enable L1 and drop N1 from the list.
        let second = grpc
            .sync_fleet(Request::new(override_sync(vec![("link", "L1", true)])))
            .await
            .expect("sync ok")
            .into_inner();
        assert!(second.applied);
        assert_eq!(second.updated, 1, "L1 flipped");
        assert_eq!(second.removed, 1, "N1 is back on its design value");
        assert_eq!(second.added, 0);

        // An empty list means "back to the design values", not "nothing said".
        let cleared = grpc
            .sync_fleet(Request::new(override_sync(Vec::new())))
            .await
            .expect("sync ok")
            .into_inner();
        assert!(cleared.applied);
        assert_eq!(cleared.removed, 1);
    }

    /// An unknown kind drops only its own row. Refusing the whole push over one
    /// row would turn a forward-compatible extension into an outage; the known rows
    /// beside it must still take effect.
    #[tokio::test]
    async fn an_unknown_override_kind_does_not_take_the_push_down() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let grpc = FleetGrpc::new(handle.commands.clone(), None);
        start_session(&grpc, "sol-1").await;
        let applied = grpc
            .sync_fleet(Request::new(override_sync(vec![
                ("aisle", "A1", false),
                ("port", "P1", false),
            ])))
            .await
            .expect("sync ok")
            .into_inner();
        assert!(applied.applied);
        assert_eq!(applied.added, 1, "only the known row landed");

        // Re-sending only the known row changes nothing, so the unknown row never stayed.
        let echoed = grpc
            .sync_fleet(Request::new(override_sync(vec![("port", "P1", false)])))
            .await
            .expect("sync ok")
            .into_inner();
        assert!(!echoed.applied);
    }

    /// A robot row naming no id says a robot is off and not which one. The set is
    /// refused whole, so the sender does not count it as delivered, and the layer
    /// in force stands.
    #[tokio::test]
    async fn a_robot_override_naming_no_id_refuses_the_set() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let grpc = FleetGrpc::new(handle.commands.clone(), None);
        let down = uuid::Uuid::new_v4().to_string();
        let good = || vec![("robot", down.as_str(), false)];
        let by_serial = || vec![("link", "L1", false), ("robot", "AMR-1", false)];

        open_session(&grpc, "sol-1").await;
        let refused = grpc
            .init_fleet(Request::new(init_with_overrides(by_serial())))
            .await
            .expect_err("the hand-over is refused");
        assert_eq!(refused.code(), tonic::Code::InvalidArgument);
        assert!(refused.message().contains("AMR-1"), "{refused:?}");

        open_session(&grpc, "sol-1").await;
        grpc.init_fleet(Request::new(init_with_overrides(good())))
            .await
            .expect("init ok");
        let refused = grpc
            .sync_fleet(Request::new(override_sync(by_serial())))
            .await
            .expect_err("the sync is refused");
        assert_eq!(refused.code(), tonic::Code::InvalidArgument);
        let echoed = grpc
            .sync_fleet(Request::new(override_sync(good())))
            .await
            .expect("sync ok")
            .into_inner();
        assert!(!echoed.applied, "the layer in force stood");
    }

    /// QUIESCE is refused out loud for this scope too. An override exists to take
    /// effect at once, so it is no place for deferral machinery.
    #[tokio::test]
    async fn quiesce_is_refused_for_the_overrides_scope_too() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let grpc = FleetGrpc::new(handle.commands.clone(), None);
        let mut req = override_sync(vec![("link", "L1", false)]);
        req.apply_mode = ProtoApplyMode::ApplyQuiesce as i32;
        let err = grpc
            .sync_fleet(Request::new(req))
            .await
            .expect_err("quiesce");
        assert_eq!(err.code(), tonic::Code::Unimplemented);
    }

    /// Re-sending an unchanged roster costs a round trip and nothing else —
    /// that is what lets a master-data save push without working out which
    /// fleets it touched.
    #[tokio::test]
    async fn the_same_hash_twice_reports_no_op() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let grpc = FleetGrpc::new(handle.commands.clone(), None);
        start_session(&grpc, "sol-1").await;
        let robot_id = uuid::Uuid::new_v4().to_string();
        let request = || {
            Request::new(sync_request(
                ProtoApplyMode::ApplyDrain,
                Some(ProtoSnapshot::Robots(RobotRoster {
                    robots: vec![RobotConfig {
                        robot_id: robot_id.clone(),
                        serial_number: "SIM-01".to_string(),
                        manufacturer: String::new(),
                        capabilities: vec!["navigation".to_string()],
                        capability_params: std::collections::HashMap::new(),
                        width_mm: 0,
                        depth_mm: 0,
                        path_deviation_mm: 0,
                        heading_deviation_deg: 0,
                        ..RobotConfig::default()
                    }],
                })),
            ))
        };
        let first = grpc
            .sync_fleet(request())
            .await
            .expect("first")
            .into_inner();
        assert!(first.applied);
        assert_eq!(first.added, 1);

        let again = grpc
            .sync_fleet(request())
            .await
            .expect("again")
            .into_inner();
        assert!(!again.applied);
        assert_eq!(again.added, 0);
    }

    #[tokio::test]
    async fn fanout_broadcasts_updates() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);
        let mut rx = handle.updates.subscribe();
        // A tick should broadcast within a few periods.
        let update = tokio::time::timeout(Duration::from_secs(2), rx.recv())
            .await
            .expect("an update within 2s")
            .expect("broadcast ok");
        assert!(update.sim_time_ms > 0);
    }

    /// The console reads the fanout, so the fanout — not the client — must be
    /// where a robot's roster status and its master-data join key come from. A
    /// registered-but-silent robot is Offline, and its serial rides along so
    /// `/fleet?robot=<serial>` can actually match.
    #[tokio::test]
    async fn fanout_carries_roster_status_and_serial() {
        use probe_fleet_interface::{Capabilities, capability};
        use probe_fleet_interface_stub::{StubAdapter, StubAdapterConfig};

        let mut runtime = runtime();
        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION);
        let config = StubAdapterConfig::new(Uuid::new_v4(), caps, 7);
        runtime.register_robot(
            crate::session::RobotSession::new(Box::new(StubAdapter::new(config)))
                .with_serial_number("AMR-042"),
        );

        let handle = spawn_fleet_loop(runtime, Duration::from_millis(20), None, None, None, None);
        let mut rx = handle.updates.subscribe();
        let update = tokio::time::timeout(Duration::from_secs(2), rx.recv())
            .await
            .expect("an update within 2s")
            .expect("broadcast ok");

        let robot = update.robots.first().expect("one registered robot");
        assert_eq!(robot.serial_number.as_deref(), Some("AMR-042"));
        assert!(
            matches!(
                robot.status,
                crate::wire::RobotStatus::Offline | crate::wire::RobotStatus::Ready
            ),
            "an idle sim robot is Offline until its first report, then Ready; got {:?}",
            robot.status
        );
    }

    /// Active missions ride the same frame as robots and events — the console's
    /// mission lane has no other channel to read.
    #[tokio::test]
    async fn fanout_carries_active_missions() {
        let handle = spawn_fleet_loop(runtime(), Duration::from_millis(20), None, None, None, None);

        let (tx, rx) = oneshot::channel();
        handle
            .commands
            .send(ServerCommand::SubmitMission {
                mission: Box::new(a_mission()),
                reply: tx,
            })
            .await
            .unwrap();
        rx.await.unwrap().expect("submit ok");

        let mut updates = handle.updates.subscribe();
        let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        loop {
            assert!(
                tokio::time::Instant::now() < deadline,
                "no update carried the submitted mission"
            );
            let update = tokio::time::timeout(Duration::from_secs(2), updates.recv())
                .await
                .expect("an update within 2s")
                .expect("broadcast ok");
            if let Some(mission) = update.missions.first() {
                assert_eq!(mission.total_tasks, 1);
                break;
            }
        }
    }

    #[tokio::test]
    async fn fresh_events_publish_to_the_stream() {
        use probe_event_stream::MemoryStream;

        let stream = Arc::new(MemoryStream::new());
        let handle = spawn_fleet_loop(
            runtime(),
            Duration::from_millis(20),
            Some(stream.clone() as Arc<dyn EventStream>),
            None,
            None,
            None,
        );

        // Submit a mission so the fleet emits a MissionStarted event.
        let (tx, rx) = oneshot::channel();
        handle
            .commands
            .send(ServerCommand::SubmitMission {
                mission: Box::new(a_mission()),
                reply: tx,
            })
            .await
            .unwrap();
        rx.await.unwrap().expect("submit ok");

        // The decoupled publisher should land the event within a few ticks.
        let deadline = Duration::from_secs(2);
        let started = tokio::time::timeout(deadline, async {
            loop {
                if stream.snapshot().iter().any(|e| e.kind == "MissionStarted") {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await;
        assert!(started.is_ok(), "MissionStarted should reach the stream");

        // The published payload is the event's JSON (Live Rewind read-back).
        // Frame entries ride the same stream with a `FleetUpdate` payload.
        let rewind = stream.read_range(0, 0, u64::MAX, 0).await.unwrap();
        assert!(
            rewind
                .iter()
                .filter(|e| e.kind != crate::wire::REWIND_FRAME_KIND)
                .all(|e| e.payload.contains("\"type\""))
        );
    }

    /// Wait up to two seconds for a frame whose standing alarms `holds` or not.
    async fn wait_for_alarm(
        updates: &mut broadcast::Receiver<FleetUpdate>,
        code: &str,
        holds: bool,
    ) -> bool {
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if let Ok(update) = updates.recv().await
                    && update.alarms.iter().any(|a| a.code == code) == holds
                {
                    return;
                }
            }
        })
        .await
        .is_ok()
    }

    /// A stream that refuses writes stands as an alarm on the fleet, not only a
    /// log line, and the alarm clears once the stream takes writes again.
    #[tokio::test]
    async fn a_refusing_event_stream_raises_its_alarm_until_it_takes_writes() {
        use probe_event_stream::MemoryStream;

        let stream = Arc::new(MemoryStream::new());
        stream.set_unavailable(true);
        let handle = spawn_fleet_loop(
            runtime(),
            Duration::from_millis(20),
            Some(stream.clone() as Arc<dyn EventStream>),
            None,
            None,
            None,
        );
        let mut updates = handle.updates.subscribe();
        let code = HistorySink::RewindTail.code();

        assert!(
            wait_for_alarm(&mut updates, code, true).await,
            "a refused publish raises the rewind tail alarm"
        );
        stream.set_unavailable(false);
        assert!(
            wait_for_alarm(&mut updates, code, false).await,
            "the alarm clears once the stream takes writes again"
        );
    }

    /// A stream whose first publish is held until released and then fails, and
    /// whose later publishes go through.
    #[derive(Default)]
    struct FailsFirstWhenReleased {
        inner: probe_event_stream::MemoryStream,
        calls: std::sync::atomic::AtomicUsize,
        first_held: tokio::sync::Notify,
        release: tokio::sync::Notify,
    }

    #[async_trait::async_trait]
    impl EventStream for FailsFirstWhenReleased {
        async fn publish(
            &self,
            events: &[StreamEvent],
        ) -> Result<(), probe_event_stream::EventStreamError> {
            if self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
                self.first_held.notify_one();
                self.release.notified().await;
                return Err(probe_event_stream::EventStreamError::Transport(
                    "refused".to_owned(),
                ));
            }
            self.inner.publish(events).await
        }

        async fn clock_ms(&self) -> Result<u64, probe_event_stream::EventStreamError> {
            self.inner.clock_ms().await
        }

        async fn read_range(
            &self,
            since_wall_ms: u64,
            from_ms: u64,
            to_ms: u64,
            limit: usize,
        ) -> Result<Vec<StreamEvent>, probe_event_stream::EventStreamError> {
            self.inner
                .read_range(since_wall_ms, from_ms, to_ms, limit)
                .await
        }
    }

    /// A publish that fails and the next that goes through, both finished
    /// between two ticks, still raise the rewind tail alarm: the tick reads
    /// that a write was missed, not only how the last one went.
    #[tokio::test]
    async fn a_failed_publish_then_one_that_goes_through_between_ticks_raises_the_alarm() {
        let stream = Arc::new(FailsFirstWhenReleased::default());
        let handle = spawn_fleet_loop(
            runtime(),
            Duration::from_millis(20),
            Some(stream.clone() as Arc<dyn EventStream>),
            None,
            None,
            None,
        );
        let mut updates = handle.updates.subscribe();
        let code = HistorySink::RewindTail.code();

        stream.first_held.notified().await;
        // Ticks go on queueing batches behind the held one.
        for _ in 0..3 {
            let _ = updates.recv().await;
        }
        stream.release.notify_one();
        let went_through = tokio::time::timeout(Duration::from_secs(2), async {
            while stream.inner.is_empty() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await;
        assert!(went_through.is_ok(), "a later publish goes through");
        assert!(
            wait_for_alarm(&mut updates, code, true).await,
            "the missed batch raises the rewind tail alarm"
        );
    }

    /// A failed write read after a later one went through is still a miss, once;
    /// a sink whose last write failed is not whole until one goes through.
    #[test]
    fn a_write_missed_between_two_reads_is_read_once() {
        let health = WriteHealth::default();
        let mut seen = 0;
        assert!(health.whole_since(&mut seen), "no writes, nothing missed");
        assert!(!health.record(false));
        assert!(health.record(true), "the write before had failed");
        assert!(!health.whole_since(&mut seen), "the miss is read");
        assert!(health.whole_since(&mut seen), "and only once");
        health.record(false);
        assert!(!health.whole_since(&mut seen));
        assert!(
            !health.whole_since(&mut seen),
            "still failing with no write since"
        );
        health.record(true);
        assert!(health.whole_since(&mut seen));
    }

    #[test]
    fn a_sink_stalls_on_its_first_miss() {
        let mut watch = SinkWatch::default();
        let t0 = Instant::now();
        assert_eq!(watch.observe(true, t0), None, "a whole sink stays quiet");
        assert_eq!(watch.observe(false, t0), Some(true));
        assert_eq!(
            watch.observe(false, t0),
            None,
            "raised once, not every pass"
        );
    }

    #[test]
    fn a_stalled_sink_is_whole_only_after_a_clean_window() {
        let mut watch = SinkWatch::default();
        let t0 = Instant::now();
        watch.observe(false, t0);
        assert_eq!(watch.observe(true, t0), None);
        let short = t0 + SINK_CLEAR_AFTER / 2;
        assert_eq!(watch.observe(true, short), None, "too soon to clear");
        // A miss inside the window starts it over.
        assert_eq!(watch.observe(false, short), None);
        assert_eq!(watch.observe(true, short), None);
        assert_eq!(watch.observe(true, short + SINK_CLEAR_AFTER / 2), None);
        assert_eq!(watch.observe(true, short + SINK_CLEAR_AFTER), Some(false));
    }

    /// Order events never go from the tick to the stream: they reach it only
    /// as copies of committed ledger rows. The frame still shows them.
    #[tokio::test]
    async fn order_events_stay_off_the_tick_stream() {
        use probe_event_stream::MemoryStream;

        let stream = Arc::new(MemoryStream::new());
        let handle = spawn_fleet_loop(
            runtime(),
            Duration::from_millis(20),
            Some(stream.clone() as Arc<dyn EventStream>),
            None,
            None,
            None,
        );
        let order_id = Uuid::new_v4();
        let (tx, rx) = oneshot::channel();
        handle
            .commands
            .send(ServerCommand::SubmitOrder {
                order: Box::new(
                    probe_host_interface::HostOrder::new("stream-order", "A", "B", "tote")
                        .with_order_id(order_id),
                ),
                reply: tx,
            })
            .await
            .unwrap();
        rx.await.unwrap();

        let shown = tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if stream.snapshot().iter().any(|e| {
                    e.kind == crate::wire::REWIND_FRAME_KIND
                        && e.payload.contains(&order_id.to_string())
                }) {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await;
        assert!(shown.is_ok(), "a frame should show the order's event");
        let kinds: Vec<String> = stream.snapshot().into_iter().map(|e| e.kind).collect();
        assert!(
            kinds.iter().all(|k| !k.starts_with("Order")),
            "order events reached the stream from the tick: {kinds:?}"
        );
    }

    /// Every tick also lands one full `FleetUpdate` frame on the stream — the
    /// Live-Rewind read replays exactly what the fanout broadcast.
    #[tokio::test]
    async fn every_tick_publishes_a_rewind_frame() {
        use probe_event_stream::MemoryStream;

        let stream = Arc::new(MemoryStream::new());
        let _handle = spawn_fleet_loop(
            runtime(),
            Duration::from_millis(20),
            Some(stream.clone() as Arc<dyn EventStream>),
            None,
            None,
            None,
        );

        let frames = tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                let frames: Vec<_> = stream
                    .snapshot()
                    .into_iter()
                    .filter(|e| e.kind == crate::wire::REWIND_FRAME_KIND)
                    .collect();
                if frames.len() >= 3 {
                    return frames;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("rewind frames should reach the stream");

        // Each frame parses as a FleetUpdate of that instant, and the sequence
        // is non-decreasing in sim time (the stream id invariant).
        let mut last = 0;
        for frame in &frames {
            let update: serde_json::Value =
                serde_json::from_str(&frame.payload).expect("frame payload is FleetUpdate JSON");
            assert!(update.get("robots").is_some(), "frame carries the roster");
            assert!(frame.sim_time_ms >= last, "sim time must not decrease");
            last = frame.sim_time_ms;
        }
    }

    /// Mission and task events carry the material for an operator sentence
    /// instead of UUIDs: the mission name, the robot running it, and "what work →
    /// where to".
    #[tokio::test]
    async fn events_carry_substance_not_uuids() {
        use probe_fleet_interface::{Capabilities, capability};
        use probe_fleet_interface_stub::{StubAdapter, StubAdapterConfig};

        use crate::session::RobotSession;

        let mut rt = runtime();
        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION);
        let config = StubAdapterConfig::new(Uuid::new_v4(), caps, 7)
            .with_position(0.0, 0.0, 0.0)
            .with_max_velocity(10.0);
        rt.register_robot(RobotSession::new(Box::new(StubAdapter::new(config))));

        let handle = spawn_fleet_loop(rt, Duration::from_millis(20), None, None, None, None);
        let mut updates = handle.updates.subscribe();

        let task = crate::task::Task::new("navigate")
            .with_capability(capability::NAVIGATION)
            .with_target("goal")
            .with_param("target_x", serde_json::json!(0.5))
            .with_param("target_y", serde_json::json!(0.0));
        let mission = Mission::new(
            MissionSpec::new("morning pickup"),
            TaskDag::new(vec![task]).unwrap(),
        );
        let (tx, rx) = oneshot::channel();
        handle
            .commands
            .send(ServerCommand::SubmitMission {
                mission: Box::new(mission),
                reply: tx,
            })
            .await
            .unwrap();
        rx.await.unwrap().expect("submit ok");

        let mut seen: Vec<FleetEvent> = Vec::new();
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                let update = updates.recv().await.expect("broadcast ok");
                seen.extend(update.events);
                if seen.iter().any(|e| e.kind == "MissionCompleted") {
                    break;
                }
            }
        })
        .await
        .expect("mission should complete within 2s");

        let started = seen.iter().find(|e| e.kind == "MissionStarted").unwrap();
        assert_eq!(started.detail.as_deref(), Some("morning pickup"));

        let task_started = seen.iter().find(|e| e.kind == "TaskStarted").unwrap();
        assert_eq!(task_started.detail.as_deref(), Some("navigate → goal"));

        let completed = seen.iter().find(|e| e.kind == "MissionCompleted").unwrap();
        assert_eq!(completed.detail.as_deref(), Some("morning pickup"));
        assert!(
            completed.robot_id.is_some(),
            "a completed mission names the robot that ran it"
        );
    }
}

#[cfg(test)]
mod counters_tests {
    use super::*;
    use prost::Message as _;

    /// A copy's row kind comes back to the robot as the kind it went out as.
    #[test]
    fn a_row_kind_reads_back_as_the_fleet_spells_it() {
        use probe_fleet_interface::CounterRowKind;
        for kind in [
            CounterRowKind::Report,
            CounterRowKind::PartReplaced,
            CounterRowKind::Baseline,
            CounterRowKind::Restored,
            CounterRowKind::Other(9),
        ] {
            assert_eq!(counter_row_kind(&kind.as_str()), kind);
        }
    }

    fn grpc(intake: crate::ledger::Intake) -> FleetGrpc {
        let (commands, _) = mpsc::channel(1);
        FleetGrpc::new(commands, None).with_counters(intake)
    }

    async fn list(grpc: &FleetGrpc, ids: &[&str]) -> Result<ListRobotCountersResponse, Status> {
        grpc.list_robot_counters(Request::new(ListRobotCountersRequest {
            envelope: None,
            robot_ids: ids.iter().map(|s| (*s).to_owned()).collect(),
            ..Default::default()
        }))
        .await
        .map(Response::into_inner)
    }

    /// A fleet whose loop answers its first counters command with `answer`.
    fn answering(answer: crate::runtime::CountersReply) -> FleetGrpc {
        let (commands, mut taken) = mpsc::channel(1);
        let mut answer = Some(answer);
        tokio::spawn(async move {
            while let Some(command) = taken.recv().await {
                if let ServerCommand::CountersCommand { reply, .. } = command
                    && let Some(answer) = answer.take()
                {
                    let _ = reply.send(answer);
                }
            }
        });
        FleetGrpc::new(commands, None)
    }

    async fn after(grpc: &FleetGrpc, robot: &str) -> Result<RobotCountersAfterResponse, Status> {
        grpc.robot_counters_after(Request::new(RobotCountersAfterRequest {
            envelope: None,
            robot_id: robot.to_owned(),
            after_seq: 1,
            limit: 0,
        }))
        .await
        .map(Response::into_inner)
    }

    /// The robot's rows are relayed as it sent them, kept by no one, and each
    /// way it can fail to answer is named.
    #[tokio::test]
    async fn a_counters_command_relays_the_robots_answer() {
        use probe_fleet_interface::{AdapterError, CounterRowKind, CountersAnswer, RobotCounters};
        let robot = Uuid::new_v4();
        let rows = vec![RobotCounters {
            robot_id: robot,
            seq: 2,
            kind: CounterRowKind::PartReplaced,
            body: vec![1, 2],
            hash: vec![3; 32],
        }];
        let done = after(
            &answering(Ok(CountersAnswer::Done { rows, more: true })),
            &robot.to_string(),
        )
        .await
        .expect("an answer");
        assert_eq!(done.outcome(), RobotCountersOutcome::Done);
        assert!(done.more);
        let row = &done.rows[0];
        assert_eq!(
            (
                row.robot_id.as_str(),
                row.seq,
                row.kind.as_str(),
                row.fleet_received_at_ms
            ),
            (robot.to_string().as_str(), 2, "part_replaced", 0)
        );

        for (answer, outcome) in [
            (
                Ok(CountersAnswer::Unsupported("old".into())),
                RobotCountersOutcome::Unsupported,
            ),
            (
                Ok(CountersAnswer::Failed("store".into())),
                RobotCountersOutcome::Failed,
            ),
            (
                Err(AdapterError::NotConnected("gone".into())),
                RobotCountersOutcome::NotConnected,
            ),
        ] {
            let got = after(&answering(answer), &robot.to_string())
                .await
                .expect("an answer");
            assert_eq!(got.outcome(), outcome);
            assert!(!got.reason.is_empty());
            assert!(got.rows.is_empty());
        }

        let status = after(
            &answering(Ok(CountersAnswer::Failed(String::new()))),
            "nope",
        )
        .await
        .expect_err("not a UUID");
        assert_eq!(status.code(), tonic::Code::InvalidArgument);
    }

    /// A restore reaches the robot with everything Solution named: the copy, its
    /// chain's first row's hash and identity, the identity the restored chain
    /// goes on under, and the controller it is meant for.
    #[tokio::test]
    async fn a_restore_relays_the_copy_and_its_chain_s_identity() {
        use probe_fleet_interface::{CounterRowKind, CountersAnswer, CountersCommand};
        let robot = Uuid::new_v4();
        let (commands, mut taken) = mpsc::channel(1);
        let (seen_tx, seen) = oneshot::channel();
        tokio::spawn(async move {
            if let Some(ServerCommand::CountersCommand { command, reply, .. }) = taken.recv().await
            {
                let _ = seen_tx.send(command);
                let _ = reply.send(Ok(CountersAnswer::Done {
                    rows: Vec::new(),
                    more: false,
                }));
            }
        });
        let grpc = FleetGrpc::new(commands, None);
        let chain_id = "6d1f0c2e-0000-4000-8000-000000000008";
        grpc.restore_robot_counters(Request::new(
            probe_proto::fleet::RestoreRobotCountersRequest {
                envelope: None,
                robot_id: robot.to_string(),
                request_id: Uuid::new_v4().to_string(),
                head: Some(probe_proto::fleet::RobotCountersRow {
                    robot_id: robot.to_string(),
                    seq: 3,
                    kind: "report".to_owned(),
                    body: vec![1, 2],
                    hash: vec![3; 32],
                    fleet_received_at_ms: 0,
                }),
                first_hash: Some(vec![1; 32]),
                copy_chain_id: chain_id.to_owned(),
                continue_chain_id: "continued".to_owned(),
                target: Some(probe_proto::fleet::RobotCountersTarget {
                    chain_id: "y".to_owned(),
                    host_id: "a".to_owned(),
                }),
            },
        ))
        .await
        .expect("relayed");
        let Ok(CountersCommand::Restore {
            head,
            first_hash,
            copy_chain_id: relayed,
            continue_chain_id,
            target,
            ..
        }) = seen.await
        else {
            panic!("the robot is asked to restore");
        };
        assert_eq!(
            (head.seq, head.kind, head.hash),
            (3, CounterRowKind::Report, vec![3; 32])
        );
        assert_eq!(first_hash, Some(vec![1; 32]));
        assert_eq!(relayed, chain_id);
        assert_eq!(continue_chain_id, "continued");
        assert_eq!(
            (target.chain_id.as_str(), target.host_id.as_str()),
            ("y", "a")
        );
    }

    /// The robot's answer that the write is another controller's goes back as
    /// such, naming the controller that answered: never as a refusal of the
    /// write itself, which would settle it.
    #[tokio::test]
    async fn a_wrong_controller_answer_is_relayed_with_who_answered() {
        use probe_fleet_interface::CountersAnswer;
        let robot = Uuid::new_v4();
        let (commands, mut taken) = mpsc::channel(1);
        tokio::spawn(async move {
            if let Some(ServerCommand::CountersCommand { reply, .. }) = taken.recv().await {
                let _ = reply.send(Ok(CountersAnswer::WrongController {
                    reason: "another controller's".to_owned(),
                    chain_id: "z".to_owned(),
                    host_id: "b".to_owned(),
                }));
            }
        });
        let grpc = FleetGrpc::new(commands, None);
        let answer = grpc
            .set_robot_baseline(Request::new(probe_proto::fleet::SetRobotBaselineRequest {
                envelope: None,
                robot_id: robot.to_string(),
                request_id: Uuid::new_v4().to_string(),
                target: None,
            }))
            .await
            .expect("relayed")
            .into_inner();
        assert_eq!(answer.outcome(), RobotCountersOutcome::WrongController);
        assert_eq!(
            (
                answer.answered_chain_id.as_str(),
                answer.answered_host_id.as_str()
            ),
            ("z", "b")
        );
    }

    #[tokio::test]
    async fn a_fleet_without_a_ledger_keeps_no_counters_to_answer() {
        let answer = list(&grpc(crate::ledger::Intake::Volatile), &[])
            .await
            .expect("a volatile fleet answers");
        assert!(answer.rows.is_empty());
    }

    #[tokio::test]
    async fn counters_wait_for_the_ledger() {
        let unattached = FleetGrpc::new(mpsc::channel(1).0, None);
        let (_keep, connecting) = watch::channel(None);
        for grpc in [
            unattached,
            grpc(crate::ledger::Intake::Unavailable),
            grpc(crate::ledger::Intake::Connecting(connecting)),
        ] {
            let status = list(&grpc, &[]).await.expect_err("no ledger yet");
            assert_eq!(status.code(), tonic::Code::Unavailable);
        }
    }

    #[tokio::test]
    async fn a_robot_id_that_is_not_a_uuid_is_refused() {
        let status = list(&grpc(crate::ledger::Intake::Volatile), &["robot-1"])
            .await
            .expect_err("not a uuid");
        assert_eq!(status.code(), tonic::Code::InvalidArgument);
    }

    type Values = Vec<(String, f64, String, String)>;

    /// The robot contract's counters body and the copy in `fleet.proto` that
    /// Solution decodes with must stay wire-identical: every field the robot
    /// encodes comes back the same.
    #[test]
    fn the_counters_body_reads_the_same_in_both_contracts() {
        use probe_fleet_interface_conduit::pb as conduit;
        use probe_proto::fleet;
        let value = |item: &str, value: f64, unit: &str, source: &str| conduit::CounterValue {
            item: item.to_owned(),
            value,
            unit: unit.to_owned(),
            source: source.to_owned(),
        };
        let robot_side = conduit::CountersBody {
            seq: 7,
            prev_hash: vec![0xab; 32],
            robot_id: "0b6c1a52-0000-4000-8000-000000000001".to_owned(),
            taken_ms: 1_765_000_000_123,
            robot: vec![
                value("odometer", 1234.5, "m", "commanded"),
                value("power_on", 3600.0, "s", "clock"),
            ],
            parts: vec![
                conduit::PartCounters {
                    name: "battery".to_owned(),
                    serial: Some("BMS-42".to_owned()),
                    values: vec![value("charge", 88.25, "Ah", "bms")],
                },
                conduit::PartCounters {
                    name: "lift".to_owned(),
                    serial: None,
                    values: vec![value("strokes", 12.0, "count", "robot")],
                },
            ],
            request_id: "3f1c9a20-0000-4000-8000-000000000007".to_owned(),
            chain_id: "6d1f0c2e-0000-4000-8000-000000000008".to_owned(),
            host_id: String::new(),
        };
        let read = fleet::CountersBody::decode(robot_side.encode_to_vec().as_slice())
            .expect("the robot's bytes decode");
        assert_eq!(read.seq, robot_side.seq);
        assert_eq!(read.prev_hash, robot_side.prev_hash);
        assert_eq!(read.robot_id, robot_side.robot_id);
        assert_eq!(read.taken_ms, robot_side.taken_ms);
        assert_eq!(read.request_id, robot_side.request_id);
        assert_eq!(read.chain_id, robot_side.chain_id);
        let read_values = |v: &[fleet::CounterValue]| -> Values {
            v.iter()
                .map(|c| (c.item.clone(), c.value, c.unit.clone(), c.source.clone()))
                .collect()
        };
        let sent_values = |v: &[conduit::CounterValue]| -> Values {
            v.iter()
                .map(|c| (c.item.clone(), c.value, c.unit.clone(), c.source.clone()))
                .collect()
        };
        assert_eq!(read_values(&read.robot), sent_values(&robot_side.robot));
        assert_eq!(read.parts.len(), robot_side.parts.len());
        for (part, sent) in read.parts.iter().zip(&robot_side.parts) {
            assert_eq!(part.name, sent.name);
            assert_eq!(part.serial, sent.serial);
            assert_eq!(read_values(&part.values), sent_values(&sent.values));
        }
        // And back: the copy encodes to the robot's very bytes.
        assert_eq!(read.encode_to_vec(), robot_side.encode_to_vec());
    }
}
