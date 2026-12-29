//! The fleet link over the fleet's MQTT broker: the conduit topics of the
//! robot's tenant, protobuf payloads, mutual TLS when the robot holds a
//! certificate. See ADR-053.
//!
//! On every connection — the first, and each one after the broker dropped or the
//! fleet's standby took over — the robot subscribes again, announces this boot
//! and reports its state, both retained so a fleet that subscribes later still
//! reads them. A state frame goes out whenever what the robot does changes and at
//! least every [`STATE_HEARTBEAT`]: the fleet takes a robot it no longer hears for
//! lost. A frame that cannot go out at once is dropped, not queued; the next one
//! says what holds then. Off the broker no frame is queued at all, so the first
//! the fleet hears again is what holds then; the alarms raised meanwhile ride it,
//! and the doors left open that the frames of the last moments before the link
//! was found down carried are carried again.
//!
//! What the fleet sends is handled one message at a time, in the order it came,
//! and a task's path is started there, so an interrupt reaches the runtime after
//! the path it acts on. An answer or an ending waits for the request queue, and
//! goes out after the state frame it follows.
//!
//! A layout the fleet names is fetched from the fleet's bundle listener on a task
//! of its own, so the link keeps answering meanwhile. A failed fetch is tried
//! again, resuming after the bytes that arrived, for as long as the fleet's
//! latest notice still names the bundle; a robot on a weak wireless link gets
//! there in the end.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use probe_fleet_interface::CountersCommand;
use probe_fleet_interface::equipment::{
    DoorFailure, DoorLeftOpen, DoorPlace, EquipmentStep, HandshakeFailure,
};
use probe_fleet_interface::types::LoadAboard;
use probe_fleet_interface::{
    CANCELLED, CHARGE_STOPPED, EMERGENCY_STOP, HANDSHAKE, PATH_DROPPED, PATH_FAILED, PATH_REFUSED,
};
use probe_fleet_interface_conduit::{
    STATE_HEARTBEAT, ack_topic, announce_topic, chain_fetch_limit, chain_reply, cmd_topic,
    command_filters, counters_cmd_topic, counters_command_from_pb, counters_reply_topic,
    counters_topic, event_topic, failed_event, failed_reply, init_topic, interrupt_ack_topic,
    interrupt_topic, load_aboard_from_pb, pb, read_before_the_end, refused_reply,
    robot_mqtt_options, route_report_event, settings_topic, state_topic, sync_topic,
    unsupported_reply, written_reply, wrong_controller_reply,
};

use crate::counters::{ChainWrite, RestoreCopy, WriteAnswer};
use probe_robot::path_follower::NODE_PRECISE_M;
use probe_robot::runtime::RuntimeEvent;
use probe_robot::self_check::SelfCheck;
use probe_robot::{ActiveAlarms, Pose, RobotFaultState};
use probe_runtime::attachment_runtime::AttachmentEnds;
use probe_runtime::control_thread::{ControlCommand, DutySample, MotionSample};
use probe_runtime::pio_binding::{PioCommand, PioHandle};
use probe_runtime::safety_thread::WorkFault;
use probe_runtime::{ChargeContactor, ControlSender, IdentifierReader};
use probe_world::BundleRef;
use prost::Message as _;
use rumqttc::{AsyncClient, Event, Outgoing, Packet, QoS};
use tokio::sync::{broadcast, mpsc, watch};
use tracing::Instrument as _;
use uuid::Uuid;

use super::{
    Dispatch, DoorLeg, Handover, Job, Link, Observed, Orders, RobotOrder, Run, Stance, bundle_ref,
    interrupt_ack,
};
use crate::bundle_fetch;
use crate::deck::Deck;
use crate::dock_marker::DockMarker;
use crate::door_work::{self, DoorRobot, Passed, Stands, in_the_way};
use crate::factory::{DoorSetUp, PortSetUp};
use crate::kept_frontier::Unsettled;
use crate::layout_store::Dock;
use crate::payload_scan;
use crate::port_work::{self, AboutToLeave, ChargeStop, LeftInDock, Robot, StaysInDock};

/// Slower than this the robot does not move: its wheels read it at rest.
const MOVING_MPS: f64 = 0.01;
const MOVING_RADPS: f64 = 0.01;

/// How often the link looks for a change worth a state frame of its own.
const CHANGE_POLL: Duration = Duration::from_millis(100);

/// How long the link rests before dialling again when no broker answers.
const REDIAL_PAUSE: Duration = Duration::from_millis(500);

/// How far back a state frame that went out may still be lost when the link is
/// found off its broker: a link that falls silent is found so only after up to
/// two keep-alive periods of the broker connection, and the frames of that time
/// leave with the session.
const UNCONFIRMED: Duration = Duration::from_secs(15);

/// How long the robot may stay off its fleet's broker before it raises
/// `FLEET_LINK_LOST`: long enough to ride through a reconnect after a roam between
/// access points, which takes a [`REDIAL_PAUSE`] and a handshake, so a link that
/// drops often and briefly does not keep slowing the robot.
const LINK_LOST_AFTER: Duration = Duration::from_secs(3);

/// How long a failed fetch rests before the first try again; the rest doubles
/// on every failure up to [`FETCH_PAUSE_MAX`], which bounds how late a fetch
/// tries again once the fleet's bundle listener answers.
const FETCH_PAUSE: Duration = Duration::from_secs(1);
const FETCH_PAUSE_MAX: Duration = Duration::from_secs(10);

/// Where the fleet's brokers are and how to reach them.
#[derive(Debug, Clone)]
pub struct Brokers {
    /// `host:port` of each broker, tried in turn: a redundant fleet pair's two,
    /// of which only the active one opens its broker.
    pub addrs: Vec<(String, u16)>,
    /// The robot's mutual TLS; `None` speaks plaintext, which a fleet's broker
    /// takes only in a test build.
    pub tls: Option<Arc<rustls::ClientConfig>>,
}

impl Brokers {
    /// `CONDUIT_BROKER_ADDRS` (`host:port`, a redundant pair's two separated by
    /// commas), else `CONDUIT_BROKER_HOST` and `CONDUIT_BROKER_PORT` (default
    /// `127.0.0.1:1883`); mutual TLS from `PROBE_TLS_CA`, `PROBE_TLS_CLIENT_CERT`
    /// and `PROBE_TLS_CLIENT_KEY` when they are set. The conduit stand-in robot
    /// reads the same variables.
    ///
    /// # Errors
    /// An address that is not `host:port`, a list naming no broker, or TLS
    /// material that cannot be read.
    pub fn from_env() -> Result<Self, String> {
        let addrs = if let Ok(list) = std::env::var("CONDUIT_BROKER_ADDRS") {
            let addrs = list
                .split(',')
                .map(str::trim)
                .filter(|a| !a.is_empty())
                .map(|a| parse_addr("CONDUIT_BROKER_ADDRS", a))
                .collect::<Result<Vec<_>, _>>()?;
            if addrs.is_empty() {
                return Err("CONDUIT_BROKER_ADDRS names no broker".to_owned());
            }
            addrs
        } else {
            let host =
                std::env::var("CONDUIT_BROKER_HOST").unwrap_or_else(|_| "127.0.0.1".to_owned());
            let port = std::env::var("CONDUIT_BROKER_PORT")
                .unwrap_or_else(|_| "1883".to_owned())
                .parse()
                .map_err(|e| format!("CONDUIT_BROKER_PORT: {e}"))?;
            vec![(host, port)]
        };
        let tls = probe_tls::client_material()
            .map_err(|e| format!("fleet link TLS material: {e}"))?
            .map(|material| {
                probe_tls::rustls_client_config(&material)
                    .map_err(|e| format!("fleet link TLS client config: {e}"))
            })
            .transpose()?;
        Ok(Self { addrs, tls })
    }
}

fn parse_addr(var: &str, addr: &str) -> Result<(String, u16), String> {
    let (host, port) = addr
        .rsplit_once(':')
        .ok_or_else(|| format!("{var} `{addr}`: expected host:port"))?;
    let port = port.parse().map_err(|e| format!("{var} `{addr}`: {e}"))?;
    Ok((host.to_owned(), port))
}

/// What the link reads off the running robot, and its way to command it.
#[derive(Debug)]
pub struct RobotFeed {
    pub motion: watch::Receiver<MotionSample>,
    pub duty: watch::Receiver<DutySample>,
    pub alarms: watch::Receiver<ActiveAlarms>,
    /// The start-up check, which stands until a check after a charge starts.
    pub self_check: watch::Receiver<SelfCheck>,
    /// The runtime's events, for a task's path ending and the system resets the
    /// robot refuses.
    pub events: broadcast::Receiver<RuntimeEvent>,
    pub control: ControlSender,
    /// Changes what the robot's loops judge it by, as the model's settings have it;
    /// `None` leaves that to the start's.
    pub judge: Option<Mutex<probe_runtime::Judge>>,
    /// The slots it carries payloads in, each with its transfer device.
    pub deck: Deck,
    /// How the robot works at equipment; `None` on a robot with neither a PIO module
    /// nor a transfer device.
    pub port: Option<Arc<PortTools>>,
    /// The dock marker, which a path the fleet sent driven to its end removes;
    /// `None` when the robot has no data directory.
    pub dock_marker: Option<DockMarker>,
    /// Writes what the robot reports of its work that must outlive the program;
    /// `None` when the robot has no data directory.
    pub kept: Option<Arc<crate::kept_frontier::FrontierKeeper>>,
    /// Writes the settings the fleet set; `None` when the robot has no data directory.
    pub kept_settings: Option<Arc<crate::kept_settings::SettingsKeeper>>,
    /// The lifetime counters, which count the tasks done and the transfers; `None`
    /// when the robot keeps none.
    pub counters: Option<Arc<crate::counters::CounterBook>>,
    /// The robot's wireless link as something reads it; `None` reports none.
    /// See ADR-110.
    pub link: Option<watch::Receiver<Option<pb::LinkReport>>>,
    /// Works out what the robot drives by from the drive settings the fleet set
    /// and its load. See ADR-099.
    pub drive: Mutex<probe_robot::payload_limits::DriveComposer>,
    /// The report of the drive limits the runtime applies, which the state frame
    /// carries with what the robot drove by beside them.
    pub drive_report: watch::Receiver<Option<Arc<probe_robot::payload_limits::DriveLimitsReport>>>,
    /// The scanner's field sets, whose reach while the robot slows to stand the
    /// state frame reports; `None` for a robot without them. See ADR-105.
    pub field_sets: Option<probe_robot::FieldSetConfig>,
    /// The params of the raised alarms, which the state frame carries with them.
    pub alarm_params: crate::alarm_params::AlarmParams,
    /// The work the link holds, published as it reports, on the broker or off it,
    /// for the host's last check before it takes the robot down. See
    /// [`Link::work`](crate::fleet_link::Link::work).
    pub work: watch::Sender<Option<String>>,
    /// Set once the robot takes a system reset and its process ends for it, by
    /// what ends the process: a reset that finds a stop already under way, such
    /// as an update's, is not why the robot goes silent. Every state frame from
    /// then on says so, best effort: a frame lost with the end leaves the fleet
    /// raising the robot's lost link, as it would without it.
    pub ending_for_system_reset: Arc<std::sync::atomic::AtomicBool>,
}

/// Counts into `book` a handshake at `step` that `ended` as a transfer when it ended
/// well and moved a payload: a charge has no payload direction. A transfer done is
/// counted even if the task was left after it, as the payload moved all the same.
fn count_transfer(
    book: &crate::counters::CounterBook,
    step: &EquipmentStep,
    ended: &Result<(), Ending>,
) {
    if ended.is_ok() && step.direction.is_some() {
        book.add(crate::counters::items::TRANSFERS, 1.0);
    }
}

impl RobotFeed {
    /// What the robot makes of its load from the transfer device's load sensor:
    /// unknown without one, or while it cannot tell.
    fn load(&self) -> probe_robot::Load {
        self.deck.load()
    }

    /// What the robot checks of itself now: the check after the latest charge once
    /// one has started, the start-up check before that. Each stands, finished, until
    /// the next starts; a new process starts with its own start-up check. See ADR-090.
    fn self_check(&self) -> SelfCheck {
        self.port
            .as_ref()
            .and_then(|port| *port.after_charge.borrow())
            .unwrap_or_else(|| *self.self_check.borrow())
    }

    /// The alarms a state frame carries now: those standing, as the bridge passed
    /// them on and as the loops hold them since, with those of `unsent`, the ones the
    /// loops raised since the last frame went out, gathered into it here, though they
    /// may be down again.
    fn reported_alarms(&self, unsent: &mut ActiveAlarms) -> ActiveAlarms {
        unsent.union(&self.control.take_raised_since());
        let mut alarms = *self.alarms.borrow();
        alarms.union(&self.control.standing_now());
        alarms.union(unsent);
        alarms
    }

    /// The state frame for what holds now, carrying `alarms`.
    fn frame(&self, link: &Link, alarms: &ActiveAlarms) -> pb::RobotState {
        let check = super::self_check::reported(&self.self_check(), |place| {
            self.control.device_name(place)
        });
        let motion = *self.motion.borrow();
        let drive = motion.drive.onto(self.drive_report.borrow().as_deref());
        let field_stand_reach_m = self
            .field_sets
            .as_ref()
            .and_then(|sets| sets.stand_reach_m(lock(&self.drive).empty_decel()?));
        let link_now = self.link.as_ref().and_then(|link| link.borrow().clone());
        let slot_loads = self.deck.slot_loads();
        let seen = Observed {
            pose: motion.pose,
            velocity: motion.velocity,
            duty: *self.duty.borrow(),
            alarms,
            load: self.load().reported(),
            slot_loads: &slot_loads,
            utc_offset_s: crate::boot::local_offset().local_minus_utc(),
            self_check: Some(&check),
            drive: drive.as_ref(),
            field_stand_reach_m,
            counters_revision: self.counters.as_ref().and_then(|book| book.head_seq()),
            alarm_params: Some(&self.alarm_params),
            link: link_now.as_ref(),
            ending_for_system_reset: self
                .ending_for_system_reset
                .load(std::sync::atomic::Ordering::Acquire),
        };
        link.state(&seen, wall_ms())
    }
}

/// How the robot works at equipment.
pub struct PortTools {
    /// The PIO module, when the robot has one. Held by one handshake at a time
    /// either way: a robot works one port at a time.
    pub pio: tokio::sync::Mutex<Option<PioHandle>>,
    /// On a simulated robot, puts the equipment of a task's port in front of it
    /// before the handshake.
    pub set_up: Option<PortSetUp>,
    /// On a simulated robot, puts a door on the task's route in front of it before
    /// the robot runs the door's protocol.
    pub set_up_door: Option<DoorSetUp>,
    /// The charge contactor, on a robot that charges over its own PIO module.
    pub charge: Option<ChargeContactor>,
    /// Its payload sensors, for a transfer without signals.
    pub sensing: port_work::TransferSensing,
    /// Its reader of payload identifiers, held by one reading at a time.
    pub reader: Option<tokio::sync::Mutex<IdentifierReader>>,
    /// The check after the latest charge; `None` before the first.
    pub after_charge: watch::Sender<Option<SelfCheck>>,
    /// The dock the robot's last pick or drop ended in, failed, and what that work knew of
    /// the port; `None` once other work there has run or the robot sets off. Work that
    /// could not begin moved nothing, and leaves it as it was.
    pub in_dock: Mutex<Option<LeftInDock>>,
    /// How many handshakes at a port have ended.
    pub ended: std::sync::atomic::AtomicU64,
}

impl std::fmt::Debug for PortTools {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PortTools")
            .field("simulated", &self.set_up.is_some())
            .finish_non_exhaustive()
    }
}

/// Tells once that something of a handshake has come; dropped untold, it never did.
type Tell = tokio::sync::oneshot::Sender<()>;

/// How a task the robot carried out ended, when not done: the error and, when
/// its handshake failed, how.
struct Ending {
    error: String,
    handshake: Option<HandshakeFailure>,
    door: Option<DoorFailure>,
    /// A person moved the robot from in front of the dock before it drove in: nothing
    /// was done there, and the work can be begun anew.
    turned_back: bool,
}

impl Ending {
    fn of(error: impl Into<String>) -> Self {
        Self {
            error: error.into(),
            handshake: None,
            door: None,
            turned_back: false,
        }
    }
}

/// What starts `job`'s path on the runtime, in order: out of a dock, the undocking
/// stage ahead of the path it covers, so the robot leaves on the dock's own safety
/// fields; for a rejoin, the start warning ahead of the path it warns, which drives
/// off the network however briefly the robot stood (ADR-107); the path with the
/// dispatch's release on it, so the robot drives no farther from its first cycle;
/// nothing for work without a path.
pub(super) fn path_commands(job: &Job) -> [Option<ControlCommand>; 2] {
    if job.path.is_empty() {
        return [None, None];
    }
    // A rejoin never starts in a dock: its node is the only one on its route.
    let ahead = if job.rejoin {
        Some(ControlCommand::WarnNextStart)
    } else {
        job.undocks.then_some(ControlCommand::SetWorkStage(Some(
            probe_robot::WorkStage::Undocking,
        )))
    };
    [
        ahead,
        Some(ControlCommand::StartNavigation {
            task_id: job.path_id,
            waypoints: job.path.clone(),
            released: job
                .released
                .map(|until| super::released_count(&job.route_of, until)),
        }),
    ]
}

/// A row of the counters' report chain as conduit carries it: the body as stored,
/// the bytes its hash covers.
fn chain_row_to_pb(row: &probe_recording::ChainRow) -> pb::CounterChainRow {
    use probe_maintenance_sqlite::{KIND_BASELINE, KIND_PART_REPLACED, KIND_REPORT, KIND_RESTORED};
    let kind = match row.kind.as_str() {
        KIND_REPORT => pb::CounterRowKind::Report,
        KIND_PART_REPLACED => pb::CounterRowKind::PartReplaced,
        KIND_BASELINE => pb::CounterRowKind::Baseline,
        KIND_RESTORED => pb::CounterRowKind::Restored,
        _ => pb::CounterRowKind::Unspecified,
    };
    pb::CounterChainRow {
        seq: row.seq,
        kind: kind.into(),
        body: row.body.clone(),
        hash: row.hash.to_vec(),
    }
}

/// Logs a handover of this boot taken, with the fleet's word on whether it gives
/// the robot work: a robot standing with nothing to do says why on its own log, in
/// the fleet's reason codes, as the console and the fleet's alarms do.
///
/// Logged as information, not a warning: nearly every boot takes its handover
/// with a reason standing, the layout that handover itself brings, which clears
/// once the robot switches it on. What needs a person the fleet raises as an
/// alarm of its own.
fn log_readiness(not_ready: &[String]) {
    if not_ready.is_empty() {
        tracing::info!("fleet link: took the handover of this boot; the fleet gives it work");
    } else {
        tracing::info!(
            "fleet link: took the handover of this boot; the fleet gives it no work yet: {}",
            not_ready.join(", ")
        );
    }
}

/// The robot's wall clock, Unix ms, UTC.
fn wall_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// The link and the client it speaks through, shared by the tasks that serve it.
struct Seat {
    /// This boot's id as a handover names it, kept apart from the link: a
    /// handover's emergency stop is told from another boot's as it is received,
    /// without waiting on whoever holds the link.
    boot_id: String,
    link: Mutex<Link>,
    client: AsyncClient,
    feed: RobotFeed,
    /// The robot's mutual TLS, for the bundle listener as for the broker.
    tls: Option<Arc<rustls::ClientConfig>>,
    /// The alarms the state frames answer for beyond those standing.
    alarms: Mutex<FrameAlarms>,
    /// The number of the counters' report chain row published last on this
    /// connection.
    counters_sent: Mutex<Option<u64>>,
    /// The report on the robot's settings published last.
    settings_sent: Mutex<Option<pb::RobotSettingsReport>>,
    /// The chain this connection last announced the counters store goes on.
    announced_chain: Mutex<String>,
    /// How the robot drives as this connection last announced it.
    announced_drive: Mutex<Option<pb::AnnouncedDrive>>,
    /// The robot has introduced itself on this connection: before that it is not
    /// subscribed yet, and the handover an announcement is answered with would be lost.
    introduced: std::sync::atomic::AtomicBool,
    /// Held while an announcement is made and queued, so the last one queued, which the
    /// broker keeps, is the newest.
    announcing: tokio::sync::Mutex<()>,
    /// The state frame that last went out, by whichever report sent it: a look
    /// for a change compares with it, so a frame an answer sent at once counts as
    /// the fleet's last word as much as one the look sent itself.
    last_sent: Mutex<Option<pb::RobotState>>,
    /// Whether the link is on its broker: while it is not, no state frame is
    /// queued.
    up: watch::Receiver<bool>,
    /// Set once the program asked the link to leave its broker as it ends: the
    /// link no longer dials again.
    closing: std::sync::atomic::AtomicBool,
    /// Held while the fleet's cancel, stop or handover verdict is decided and its
    /// commands go to the runtime, and while a task's worker decides to start a
    /// path and starts it: a cancel decided first keeps the path from starting,
    /// and one decided after finds it driving and stops it.
    order: tokio::sync::Mutex<()>,
}

/// The alarms the state frames answer for beyond those standing, which reach the
/// link through the control loop and the bridge cycles after the safety loop
/// raised them.
#[derive(Debug, Default)]
struct FrameAlarms {
    /// Raised since the last state frame went out, which the next one carries: one
    /// that stood a moment between two frames is reported once.
    unsent: ActiveAlarms,
    /// The ones the last state frame that went out carried.
    sent: ActiveAlarms,
    /// The `unsent` alarms that the frames of the last [`UNCONFIRMED`] carried, by
    /// when each frame went out. A link found down may have lost those frames, so
    /// these go back into `unsent` and are reported once more: an alarm that stood
    /// only while the link was down, such as the link's own, is lowered before
    /// any frame could stand for it.
    ///
    /// The standing alarms a lost frame carried are not carried again: a frame's
    /// alarms are the set standing as it goes out, so the next frame reports those
    /// that still stand, and one long down, carried again, would read as standing
    /// now.
    unsent_sent: VecDeque<(Instant, ActiveAlarms)>,
    /// The doors left open that the frames of the last [`UNCONFIRMED`] carried,
    /// by when each frame went out. A link found down may have lost those frames,
    /// so the doors are carried again.
    doors_sent: VecDeque<(Instant, Vec<DoorLeftOpen>)>,
}

impl Seat {
    fn link(&self) -> MutexGuard<'_, Link> {
        lock(&self.link)
    }

    /// Hands the runtime the limits the robot drives by when its drive settings
    /// or its load changed since they were last worked out, and logs what they
    /// were worked out from: the load the fleet named, the load sensor's reading,
    /// and the mass the limits take for it, a named payload's known one or the
    /// rated payload where which payload is not known.
    async fn drive_by(&self) {
        let load = self.feed.load();
        let (composed, aboard) = {
            let mut drive = lock(&self.feed.drive);
            let untold = self.feed.deck.carries_untold(drive.aboard());
            (drive.compose_with(load, untold), drive.aboard().clone())
        };
        match composed {
            None => {}
            Some(Ok(limits)) => {
                tracing::info!(
                    "fleet link: driving by {aboard:?} aboard, the load sensor reading \
                     {load:?}: load mass {:?}",
                    limits.limits.load_mass
                );
                let command = ControlCommand::SetDriveLimits(Box::new(limits));
                if self.feed.control.send(command).await.is_err() {
                    tracing::error!("fleet link: the robot's runtime is gone");
                }
            }
            Some(Err(e)) => {
                tracing::warn!("fleet link: the robot cannot drive by its drive settings: {e}");
            }
        }
    }

    /// Has `link` take what the load sensor of each slot reads now.
    fn sense_loads(&self, link: &mut Link) {
        for (slot, load) in self.feed.deck.loads() {
            link.sense_load(slot, load.reported());
        }
    }

    /// Has the alarms a transfer of the slot `slot` may raise name it, for people to see to
    /// that one; a robot that carries one payload names none.
    fn alarms_name(&self, slot: Option<&str>) {
        let named = slot.map(|slot| ("slot".to_owned(), slot.to_owned()));
        let params: BTreeMap<String, String> = named.into_iter().collect();
        for fault in [
            WorkFault::LoadMismatch,
            WorkFault::HaltedInDock,
            WorkFault::LiftShort,
        ] {
            self.feed.alarm_params.set(fault.code(), params.clone());
        }
    }

    /// Looks for what changed since the last look: takes the load as it reads now, and
    /// tells the fleet what is no longer as the robot told it last.
    async fn look(self: &Arc<Self>) {
        self.drive_by().await;
        let raised = self.answered_alarms();
        {
            let mut link = self.link();
            self.sense_loads(&mut link);
            link.sense_alarms(&raised);
        }
        self.watch_dock_left();
        // A payload taken aboard or set down since, and what that let the robot dock by.
        self.keep_settings();
        self.judge_by_model();
        self.announce_if_drive_changed();
        self.publish_settings(false);
        self.publish_counters(false);
        self.report_change();
    }

    /// Has the robot's loops judge it as its model does now, where that changed.
    fn judge_by_model(&self) {
        let Some(judge) = &self.feed.judge else {
            return;
        };
        // Held across the reading: another task's older one must not come after it.
        let mut judge = lock(judge);
        let by = self.link().judged_by();
        if let Some(by) = by {
            judge.judge_by(by);
        }
    }

    /// The state frame for what holds now, keeping the alarms it carries for the
    /// frame that goes out.
    fn frame(&self) -> pb::RobotState {
        let link = self.link();
        let alarms = self.feed.reported_alarms(&mut lock(&self.alarms).unsent);
        self.feed.frame(&link, &alarms)
    }

    /// The alarms a dispatch is judged on: those the frame going out now carries,
    /// with those the last one that went out did. The robot takes no work the
    /// fleet has just been told it refuses, though the safety loop has not raised
    /// the alarm again since that frame took it and the standing alarms have not
    /// caught up yet.
    fn answered_alarms(&self) -> ActiveAlarms {
        let mut held = lock(&self.alarms);
        let mut alarms = self.feed.reported_alarms(&mut held.unsent);
        alarms.union(&held.sent);
        alarms
    }

    fn robot(&self) -> Uuid {
        self.link().robot_id()
    }

    /// Publishes `msg` on `topic`, queued behind what went before: an answer or
    /// an ending must reach the fleet, and after the state it follows.
    async fn send(&self, topic: String, msg: &impl prost::Message) {
        let _ = self
            .client
            .publish(topic, QoS::AtLeastOnce, false, msg.encode_to_vec())
            .await;
    }

    /// Tells the host what work `link` holds, for its last check before it takes
    /// the robot down.
    fn tell_work(&self, link: &Link) {
        let work = link.work();
        self.feed.work.send_if_modified(|held| {
            let changed = *held != work;
            if changed {
                held.clone_from(&work);
            }
            changed
        });
    }

    /// Hands what of `link`'s report on its work must outlive the program to its
    /// writer, when the robot keeps it.
    fn keep(&self, link: &Link) {
        if let Some(keeper) = &self.feed.kept {
            keeper.keep(link.kept());
        }
    }

    /// Hands the settings the fleet set, and how the robot docks with what it carries, to
    /// their writer, when the robot keeps them.
    fn keep_settings(&self) {
        if let Some(keeper) = &self.feed.kept_settings {
            keeper.keep(self.link().kept_settings());
        }
    }

    /// Counts a task's worker the writer waits for at a stop, when the robot keeps
    /// its work.
    fn unsettled(&self) -> Option<Unsettled> {
        self.feed.kept.as_ref().map(|keeper| keeper.unsettled())
    }

    /// Announces this boot and reports the state: what the robot does on every
    /// connection.
    async fn introduce(&self) {
        let robot = self.robot();
        let _ = self
            .client
            .subscribe_many(command_filters(robot).to_vec())
            .await;
        self.announce().await;
        self.introduced
            .store(true, std::sync::atomic::Ordering::Release);
        self.report();
        self.publish_settings(true);
        self.publish_counters(true);
        if let Some(book) = &self.feed.counters {
            book.ask_report();
        }
    }

    /// Announces this boot, retained, with the chain the counters store goes on
    /// now: on every connection, and again when that chain or how the robot drives
    /// changes, so the fleet always holds the robot as it is now. The fleet answers each
    /// with a handover, which leaves a task the robot is on and any pause as they are.
    /// See ADR-091 and ADR-094.
    async fn announce(&self) {
        let _turn = self.announcing.lock().await;
        let mut announcement = self.link().announcement(wall_ms());
        announcement.software_features = self.software_features();
        if let Some(book) = &self.feed.counters {
            announcement.counters_chain_id = book.chain_id().await.unwrap_or_default();
            announcement.host_id = book.host_id().to_owned();
        }
        lock(&self.announced_chain).clone_from(&announcement.counters_chain_id);
        lock(&self.announced_drive).clone_from(&announcement.drive);
        let _ = self
            .client
            .publish(
                announce_topic(self.robot()),
                QoS::AtLeastOnce,
                true,
                announcement.encode_to_vec(),
            )
            .await;
    }

    /// Announces again, on a task of its own, when the robot no longer drives as it last
    /// announced: its model's faces or departure angle were set anew. A robot off its
    /// broker announces as it comes back.
    fn announce_if_drive_changed(self: &Arc<Self>) {
        if !self.introduced.load(std::sync::atomic::Ordering::Acquire) {
            return;
        }
        let drive = self.link().announced_drive();
        if *lock(&self.announced_drive) == drive {
            return;
        }
        // Noted now, so the next look does not announce it once more meanwhile.
        *lock(&self.announced_drive) = drive;
        let seat = Arc::clone(self);
        tokio::spawn(async move { seat.announce().await });
    }

    /// Announces again when the chain the counters store goes on is no longer the
    /// one this connection announced, as after a restore.
    async fn announce_if_chain_moved(&self) {
        let Some(book) = &self.feed.counters else {
            return;
        };
        let now = book.chain_id().await.unwrap_or_default();
        let moved = now != *lock(&self.announced_chain);
        if moved {
            self.announce().await;
        }
    }

    /// What the robot's software answers for, as it announces it: the model's settings
    /// where it runs by a model file, the counters commands while it keeps a report
    /// chain to answer them from, and where it has a device to move payloads with,
    /// finishing a transfer from midway, staying docked for the next unless that device is
    /// a fork, working by slots where its model names them, and reading what it picks up
    /// where it has a reader too.
    fn software_features(&self) -> Vec<String> {
        use probe_fleet_interface::handover::features;
        let mut answers = Vec::new();
        if self.link().takes_model_settings() {
            answers.push(features::SETTINGS_MODEL);
        }
        let keeps_chain = self
            .feed
            .counters
            .as_ref()
            .is_some_and(|book| book.chain().is_some());
        if keeps_chain {
            answers.extend([
                features::COUNTERS_CHAIN_AFTER,
                features::COUNTERS_REPLACE_PART,
                features::COUNTERS_SET_BASELINE,
                features::COUNTERS_RESTORE_TARGET,
            ]);
        }
        if let Some(port) = self
            .feed
            .port
            .as_ref()
            .filter(|_| self.feed.deck.is_fitted())
        {
            answers.push(features::TRANSFER_MIDWAY);
            let link = self.link();
            if link.docking_of(None).follows_on() {
                answers.push(features::TRANSFER_STAY_DOCKED);
            }
            if link.names_slots() {
                answers.push(features::PAYLOAD_SLOTS);
            }
            drop(link);
            if port.reader.is_some() {
                answers.push(features::PAYLOAD_SCAN);
            }
        }
        answers.into_iter().map(str::to_owned).collect()
    }

    /// Takes a command on the lifetime counters and answers it on a task of its
    /// own: reading the store must not hold back the dispatches and interrupts
    /// that come after it, and a command only reads, so its order against them
    /// does not matter. The fleet asks one command at a time; the store's writer
    /// carries writes out one by one, and a request id it carried out before is
    /// answered from its rows, so a command the broker delivers twice gets the
    /// same answer twice. See ADR-091.
    fn on_counters(self: &Arc<Self>, payload: &[u8]) {
        let Ok(msg) = pb::CountersCommand::decode(payload) else {
            tracing::warn!("fleet link: unreadable counters command");
            return;
        };
        let seat = Arc::clone(self);
        tokio::spawn(async move {
            let reply = seat.answer_counters(&msg).await;
            seat.send(counters_reply_topic(seat.robot()), &reply).await;
        });
    }

    /// The reply to the counters command `msg`. A robot without a report chain,
    /// and any command this build does not know, is answered as unsupported, so
    /// the asker learns the command was not carried out rather than waiting it
    /// out as if the robot were gone.
    async fn answer_counters(&self, msg: &pb::CountersCommand) -> pb::CountersReply {
        let request_id = msg.request_id.clone();
        let Some(book) = self.feed.counters.as_ref() else {
            return unsupported_reply(request_id, "this robot keeps no lifetime counters");
        };
        let Some(store) = book.chain() else {
            return unsupported_reply(request_id, "this robot keeps no lifetime counters");
        };
        let (target, write) = match counters_command_from_pb(msg) {
            Some(CountersCommand::ReplacePart {
                target,
                name,
                serial,
                ..
            }) => (target, ChainWrite::ReplacePart { name, serial }),
            Some(CountersCommand::SetBaseline { target, .. }) => (target, ChainWrite::SetBaseline),
            Some(CountersCommand::Restore {
                target,
                head,
                first_hash,
                copy_chain_id,
                continue_chain_id,
                ..
            }) => (
                target,
                ChainWrite::Restore(RestoreCopy {
                    seq: head.seq,
                    body: head.body,
                    hash: head.hash,
                    first_hash,
                    copy_chain_id,
                    continue_chain_id,
                }),
            ),
            Some(CountersCommand::ChainAfter { seq, limit }) => {
                return match store.chain_after(seq, chain_fetch_limit(limit)).await {
                    Ok(rows) => chain_reply(
                        request_id,
                        rows.iter().map(chain_row_to_pb).collect(),
                        limit,
                    ),
                    Err(probe_recording::MaintenanceError::Unsupported) => {
                        unsupported_reply(request_id, "this robot's store keeps no report chain")
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "lifetime counters: reading the report chain failed");
                        failed_reply(request_id, e.to_string())
                    }
                };
            }
            None => return unsupported_reply(request_id, "unknown counters command"),
        };
        match book.write(request_id.clone(), target, write).await {
            WriteAnswer::Done(rows) => {
                self.announce_if_chain_moved().await;
                written_reply(request_id, rows.iter().map(chain_row_to_pb).collect())
            }
            WriteAnswer::WrongController {
                why,
                chain_id,
                host_id,
            } => {
                tracing::info!(reason = %why, "lifetime counters: a command for another controller refused");
                wrong_controller_reply(request_id, why, chain_id, host_id)
            }
            WriteAnswer::Refused(why) => refused_reply(request_id, why),
            WriteAnswer::Failed(why) => {
                tracing::warn!(reason = %why, "lifetime counters: a command that writes failed");
                failed_reply(request_id, why)
            }
            WriteAnswer::Unsupported(why) => unsupported_reply(request_id, why),
        }
    }

    /// Publishes the newest row of the lifetime counters' report chain, retained,
    /// unless it is the one this connection published last or `again` asks for it
    /// again: the fleet holds the robot's counters by it. Nothing on a robot that
    /// keeps none or has no row yet. See ADR-091.
    ///
    /// It never waits on the request queue: the task that beats the state frames
    /// calls it, and waiting there on a queue the link down keeps full would stop
    /// the frames and what the robot drives by with them. A row that cannot go out
    /// now, or off the broker, goes out on a later call, and every connection
    /// publishes the newest again.
    fn publish_counters(&self, again: bool) {
        let Some((seq, counters)) = self.counters_head() else {
            return;
        };
        let mut sent = lock(&self.counters_sent);
        if (!again && *sent == Some(seq)) || !*self.up.borrow() {
            return;
        }
        let published = self.client.try_publish(
            counters_topic(self.robot()),
            QoS::AtLeastOnce,
            true,
            counters,
        );
        if published.is_ok() {
            *sent = Some(seq);
        }
    }

    /// Publishes what the robot makes of the settings the fleet handed it, retained,
    /// unless it is what was published last or `again` asks for it again. Like
    /// [`Self::publish_counters`] it never waits on the request queue: a report that
    /// cannot go out now goes out on a later call.
    fn publish_settings(&self, again: bool) {
        let report = self.link().settings_report();
        let mut sent = lock(&self.settings_sent);
        if (!again && sent.as_ref() == Some(&report)) || !*self.up.borrow() {
            return;
        }
        let published = self.client.try_publish(
            settings_topic(self.robot()),
            QoS::AtLeastOnce,
            true,
            report.encode_to_vec(),
        );
        if published.is_ok() {
            *sent = Some(report);
        }
    }

    /// The counters' newest report row, numbered and encoded as it is published;
    /// `None` when the robot keeps no counters or has no row yet.
    fn counters_head(&self) -> Option<(u64, Vec<u8>)> {
        let row = self
            .feed
            .counters
            .as_ref()
            .and_then(|book| book.head().borrow().clone())?;
        let counters = pb::RobotCounters {
            robot_id: self.robot().to_string(),
            head: Some(chain_row_to_pb(&row)),
        };
        Some((row.seq, counters.encode_to_vec()))
    }

    /// Sends the state as the robot ends, waiting for room in the request queue
    /// rather than dropping it as [`Self::report`] does: the fleet's last frame,
    /// the one that says the robot ends for a system reset. Says whether it was
    /// queued.
    async fn report_ending(&self) -> bool {
        let (topic, frame) = {
            let link = self.link();
            let mut held = lock(&self.alarms);
            let alarms = self.feed.reported_alarms(&mut held.unsent);
            (
                state_topic(link.robot_id()),
                self.feed.frame(&link, &alarms).encode_to_vec(),
            )
        };
        self.client
            .publish(topic, QoS::AtLeastOnce, true, frame)
            .await
            .is_ok()
    }

    /// Reports the state when it says something the frame that last went out did
    /// not. One that could not go out leaves the last as it was, so the next look
    /// tries again.
    fn report_change(&self) {
        let now = self.frame();
        let new = lock(&self.last_sent)
            .as_ref()
            .is_none_or(|last| changed(last, &now));
        if new {
            self.report();
        }
    }

    /// Reports the state now, without waiting on a full request queue. The alarms
    /// raised meanwhile are reported with it, and a later frame carries them only
    /// if they still stand, this one could not go out, or the link is found off its
    /// broker before this one is known to have arrived.
    ///
    /// Off the broker the frame is not queued: queued, it would reach the fleet
    /// after the link came back and ahead of the frames that say what holds then.
    /// The connection's first frame carries what this one would have.
    ///
    /// The frame that goes out is kept as the last one sent, which the next look
    /// for a change compares with.
    fn report(&self) {
        let mut link = self.link();
        let mut held = lock(&self.alarms);
        let alarms = self.feed.reported_alarms(&mut held.unsent);
        let frame = self.feed.frame(&link, &alarms);
        self.tell_work(&link);
        self.keep(&link);
        if let Some(on) = link.layout_switched() {
            tracing::info!(
                "fleet link: robot {} switched layout {} ({}) on",
                link.robot_id(),
                on.hash,
                on.map
            );
        }
        // Read as held until the frame is queued, so the link does not read as down in
        // between: see `drop_late_frames`.
        let up = self.up.borrow();
        let sent = *up
            && self
                .client
                .try_publish(
                    state_topic(link.robot_id()),
                    QoS::AtLeastOnce,
                    true,
                    frame.encode_to_vec(),
                )
                .is_ok();
        drop(up);
        if sent {
            let now = Instant::now();
            let unsent = std::mem::replace(&mut held.unsent, ActiveAlarms::NONE);
            held.sent = alarms;
            forget_confirmed(&mut held.unsent_sent, now);
            if !unsent.is_empty() {
                held.unsent_sent.push_back((now, unsent));
            }
            let doors = link.doors_left_open_sent(frame.doors_left_open.len());
            forget_confirmed(&mut held.doors_sent, now);
            if !doors.is_empty() {
                held.doors_sent.push_back((now, doors));
            }
            link.system_reset_refusals_sent(frame.system_reset_refusals.len());
            *lock(&self.last_sent) = Some(frame);
        }
    }

    /// The link was found off its broker: what the frames of the last
    /// [`UNCONFIRMED`] carried once only, the alarms raised between frames and the
    /// doors left open, is carried again, as the session that took those frames is
    /// gone and with it what it had not yet passed on. `now` is when the link was
    /// found off: the frames confirmed by then are judged from it, however late
    /// the drop is handled.
    ///
    /// The frame that last went out is forgotten too: the broker the link comes
    /// back on has heard none of the old session's, so a look for a change sends
    /// the state again until a frame of the new session goes out.
    fn link_dropped(&self, now: Instant) {
        *lock(&self.last_sent) = None;
        let mut link = self.link();
        link.connection_lost();
        let mut held = lock(&self.alarms);
        forget_confirmed(&mut held.unsent_sent, now);
        for (_, alarms) in std::mem::take(&mut held.unsent_sent) {
            held.unsent.union(&alarms);
        }
        let doors = std::mem::take(&mut held.doors_sent)
            .into_iter()
            .flat_map(|(_, doors)| doors)
            .collect();
        link.doors_left_open_again(doors);
    }

    /// Takes in what the runtime reports that the state frames carry as it comes:
    /// a system reset the robot refused.
    fn heard(&self, event: &RuntimeEvent) {
        if let RuntimeEvent::SystemResetRefused { reason } = event {
            self.link().refused_system_reset(*reason);
        }
    }

    fn stance(&self) -> Stance {
        let motion = *self.feed.motion.borrow();
        let duty = *self.feed.duty.borrow();
        let v = motion.velocity;
        Stance {
            pose: motion.pose,
            localized: duty.localized,
            stopped_by: duty.stopped_by,
            moving: motion.speed.abs() > 0.0
                || v.vx.hypot(v.vy) > MOVING_MPS
                || v.omega.abs() > MOVING_RADPS,
        }
    }

    /// Raises an emergency stop the fleet sent on the safety inputs as the link
    /// receives it.
    ///
    /// What the fleet sends is handled one message after another, and a handler
    /// may wait on the runtime's command queue or on the order lock, a path past
    /// a door holding it while its start waits for room: a stop left to its
    /// handler would brake only once those let go. Its handler still takes it in
    /// turn, ending the task and sending the stop's command on. A stop in a
    /// handover counts for this boot only, as [`Link::take_init`] takes it; one
    /// in an interrupt always does. See ADR-102.
    fn stop_on_receipt(&self, topics: &Topics, topic: &str, payload: &[u8]) {
        let stops = if topic == topics.interrupt {
            pb::InterruptRequest::decode(payload).is_ok_and(|req| {
                pb::InterruptKind::try_from(req.kind) == Ok(pb::InterruptKind::EmergencyStop)
            })
        } else if topic == topics.init {
            pb::InitRobot::decode(payload)
                .is_ok_and(|init| init.emergency_stop && init.boot_id == self.boot_id)
        } else {
            false
        };
        if stops {
            self.feed.control.raise_estop();
        }
    }

    /// Carries out what the fleet asked, reports the state that follows, then
    /// the task it ended, if any.
    async fn carry_out(self: &Arc<Self>, orders: Orders) {
        // Whatever is ordered: settings the robot refused order nothing, and are kept
        // all the same.
        self.keep_settings();
        if let Some(settings) = &orders.settings {
            tracing::info!(
                deviation = ?settings.deviation,
                payloads = settings.drive.as_ref().map(|drive| drive.loads.len()),
                model = ?settings.model.groups(),
                "fleet link: the fleet set the robot's settings"
            );
            lock(&self.feed.drive).set_settings(settings.drive.as_deref());
            self.drive_by().await;
        }
        for order in orders.robot {
            let command = match order {
                RobotOrder::CancelTask => ControlCommand::CancelTask,
                RobotOrder::EmergencyStop => ControlCommand::EmergencyStop,
                RobotOrder::ReleaseStop => ControlCommand::ReleaseStop { through: None },
                RobotOrder::Hold(held) => ControlCommand::Hold(held),
                RobotOrder::SetPose(place) => ControlCommand::SetPose(place),
                RobotOrder::SetDeviation(limits) => {
                    ControlCommand::SetLegDeviation(limits.map(super::leg_deviation))
                }
                RobotOrder::SetStartWarning(config) => ControlCommand::SetStartWarning(config),
                RobotOrder::SetBlockedDanger(ms) => ControlCommand::SetBlockedDanger(ms),
                RobotOrder::SetLongPress(ms) => ControlCommand::SetLongPress(ms),
                RobotOrder::Release { path, count } => ControlCommand::ReleasePath {
                    task_id: path,
                    count,
                },
                RobotOrder::SpeedCap { take, cap_mmps } => {
                    ControlCommand::SpeedCap { take, cap_mmps }
                }
            };
            if self.feed.control.send(command).await.is_err() {
                tracing::error!("fleet link: the robot's runtime is gone");
            }
        }
        for notice in &orders.fetch {
            if notice.url.is_empty() {
                tracing::warn!(
                    "fleet link: layout {} ({}) is wanted, and the fleet serves no bundles",
                    notice.hash,
                    notice.map
                );
            } else if self.link().start_fetch(notice) {
                tokio::spawn(Arc::clone(self).fetch(bundle_ref(notice)));
            }
        }
        self.report();
        if let Some(ended) = orders.ended {
            self.send(event_topic(self.robot()), &failed_event(ended))
                .await;
        }
        if let Some(report) = orders.report {
            // Drills read this line to tell that the fleet asked, and for which task.
            tracing::info!(
                "fleet link: said the route held for task {} ({} nodes)",
                report.task_id,
                report.nodes.len()
            );
            self.send(event_topic(self.robot()), &route_report_event(*report))
                .await;
        }
    }

    async fn on_init(self: &Arc<Self>, payload: &[u8]) {
        let _order = self.order.lock().await;
        let taken = match pb::InitRobot::decode(payload) {
            Ok(init) => {
                let mut link = self.link();
                let taken = link.take_init(&init);
                if matches!(taken, Handover::Taken(_)) {
                    log_readiness(link.not_ready());
                }
                taken
            }
            Err(e) => Handover::Unreadable(e.to_string()),
        };
        match taken {
            Handover::Taken(orders) => {
                self.carry_out(orders).await;
            }
            Handover::OtherBoot => tracing::debug!("fleet link: left a handover of another boot"),
            Handover::Unreadable(e) => tracing::warn!("fleet link: unreadable handover: {e}"),
        }
    }

    async fn on_sync(self: &Arc<Self>, payload: &[u8]) {
        let taken = pb::SyncRobot::decode(payload)
            .ok()
            .and_then(|sync| self.link().take_sync(&sync));
        if let Some(orders) = taken {
            self.carry_out(orders).await;
        } else {
            tracing::debug!(
                "fleet link: left an update that is late, of another fleet run or unreadable"
            );
        }
    }

    async fn on_dispatch(self: &Arc<Self>, payload: &[u8]) {
        let Ok(msg) = pb::DispatchRequest::decode(payload) else {
            tracing::warn!("fleet link: unreadable dispatch");
            return;
        };
        let duty = *self.feed.duty.borrow();
        let answer = {
            let left = (self.feed.port.as_ref()).and_then(|port| self.left_in_this_dock(port));
            let stays = left
                .as_ref()
                .and_then(|left| self.stays_in_dock(left, &msg));
            let (stays, astray) = stays.unzip();
            let moving = self.feed.deck.moving();
            let mut link = self.link();
            let alarms = self.answered_alarms();
            self.sense_loads(&mut link);
            link.sense_pose(self.feed.motion.borrow().pose);
            link.sense_dock(stays);
            link.sense_device(moving.is_some());
            link.sense_left_docked(left.as_ref().is_some_and(LeftInDock::follows));
            let answer = link.take_dispatch(&msg, &duty, &alarms);
            // The robot stands there with work it was given: it says why.
            if let Dispatch::Refuse(reason) = &answer
                && let Some(stays) = StaysInDock::ALL
                    .into_iter()
                    .find(|stays| *reason == stays.to_string())
            {
                let moves = moving.filter(|_| stays == StaysInDock::DeviceMoves);
                let slot = moves.map_or(astray.flatten(), |slot| slot.name.as_deref());
                self.alarms_name(slot);
                self.feed.control.report_work_fault(match stays {
                    StaysInDock::DeviceMoves => WorkFault::HaltedInDock,
                    StaysInDock::LiftBetween => WorkFault::LiftShort,
                    StaysInDock::PayloadBetween => WorkFault::LoadMismatch,
                });
            }
            // Before the fleet hears the task taken: from then the robot is on it,
            // though its path has yet to start and its runtime still reads idle.
            self.tell_work(&link);
            self.keep(&link);
            answer
        };
        let (accepted, reason) = match &answer {
            Dispatch::Held | Dispatch::Take(_) => (true, String::new()),
            Dispatch::Refuse(reason) => {
                tracing::info!("fleet link: refused task {}: {reason}", msg.task_id);
                (false, reason.clone())
            }
        };
        self.send(
            ack_topic(self.robot()),
            &pb::DispatchAck {
                accepted,
                reason,
                task_id: msg.task_id.clone(),
            },
        )
        .await;
        if let Dispatch::Take(job) = answer {
            // Drills read the mission off this line to tell which order a task is of.
            tracing::info!(
                "fleet link: took task {} ({}) of mission {}",
                job.task_id,
                msg.task_type,
                msg.mission_id
            );
            // Before the path, so a load the fleet names holds the robot from its
            // first metre. See ADR-099.
            lock(&self.feed.drive).set_aboard(load_aboard_from_pb(msg.load.as_ref()));
            self.drive_by().await;
            // Subscribed before the path starts: a path the runtime ends at once
            // ends before the worker first looks.
            let events = self.feed.events.resubscribe();
            // Started here, in the order of what the fleet sends, so an interrupt
            // that follows reaches the runtime after the path it acts on.
            // On what the task was judged by: the loops' share first.
            self.judge_by_model();
            let strays = ControlCommand::SetLegDeviation(job.deviation.map(super::leg_deviation));
            let _ = self.feed.control.send(strays).await;
            let tuning = ControlCommand::SetLegTuning(job.tuning);
            let mut started = self.feed.control.send(tuning).await.is_ok();
            for command in path_commands(&job).into_iter().flatten() {
                let path = matches!(command, ControlCommand::StartNavigation { .. });
                let sent = self.feed.control.send(command).await.is_ok();
                if path {
                    started = sent;
                }
            }
            self.report();
            // Held before the worker first runs: a stop asked for meanwhile waits
            // for the path's end it is to read.
            let unsettled = self.unsettled();
            tokio::spawn(Arc::clone(self).run(*job, started, events, unsettled));
        }
    }

    /// Why the robot may not take up the drive `msg` asks for in the dock its last work
    /// `left` it in, and the slot that keeps it there; `None` when it may. A robot started
    /// since that work ended does not know of it.
    ///
    /// A payload in another slot than that work was for keeps it only where that slot's sensor
    /// reads otherwise than the fleet says: a fleet that does not know what a slot holds
    /// sends a robot on all the same.
    fn stays_in_dock<'a>(
        &'a self,
        left: &'a LeftInDock,
        msg: &pb::DispatchRequest,
    ) -> Option<(StaysInDock, Option<&'a str>)> {
        let port = self.feed.port.as_ref()?;
        let slot = self.feed.deck.slot(left.slot());
        let ends = slot.map(|slot| &slot.ends);
        let told = load_aboard_from_pb(msg.load.as_ref());
        let beside = self.feed.deck.astray_beside(left.slot(), &told);
        let own = left.stays(&AboutToLeave {
            device: ends.map(AttachmentEnds::mode),
            lift_mm: ends.and_then(|ends| ends.snapshot().lift_height_mm),
            own_load: slot.and_then(|slot| slot.load().reported()),
            // Held by a handshake still under way, the module tells nothing here.
            pio: port
                .pio
                .try_lock()
                .ok()
                .and_then(|mut pio| pio.as_mut().map(PioHandle::heard))
                .unwrap_or_default(),
            told,
        });
        own.map(|stays| (stays, left.slot()))
            .or_else(|| beside.map(|slot| (StaysInDock::PayloadBetween, slot.name.as_deref())))
    }

    /// What the robot's last work at `port` left it with in the dock it stands in; `None`
    /// when it stands in none that work ended in.
    fn left_in_this_dock(&self, port: &PortTools) -> Option<LeftInDock> {
        let at = self.feed.motion.borrow().pose;
        lock(&port.in_dock)
            .as_ref()
            .filter(|left| left.holds(at))
            .cloned()
    }

    /// Forgets the dock the robot's last work ended in once people have driven it out, as
    /// what hung there is theirs to have seen to: they may drive it on by another dock as
    /// near. While it stands there, notes that they had it, or an emergency stop did.
    fn watch_dock_left(&self) {
        let duty = *self.feed.duty.borrow();
        let Some(port) = self.feed.port.as_ref() else {
            return;
        };
        if (duty.mode.is_taken_over() || duty.fault == RobotFaultState::EmergencyStop)
            && let Some(left) = lock(&port.in_dock).as_mut()
        {
            left.interrupted();
        }
        if duty.mode.is_taken_over()
            && duty.localized
            && lock(&port.in_dock).is_some()
            && self.left_in_this_dock(port).is_none()
        {
            self.leave_dock();
        }
    }

    /// The robot's drive from `from` has ended, `completed` or not: the dock its last work
    /// ended in is behind it once it is out. One that stopped on its way out, or drove to
    /// where it stands, stands in the dock still, no more where that work left it.
    fn drove(&self, from: Pose, completed: bool) {
        let at = self.feed.motion.borrow().pose;
        let Some(port) = &self.feed.port else {
            return;
        };
        if self.left_in_this_dock(port).is_none() {
            return self.leave_dock();
        }
        if let Some(left) = lock(&port.in_dock).as_mut() {
            if (at.x - from.x).hypot(at.y - from.y) > NODE_PRECISE_M {
                left.set_off();
            } else if completed {
                left.interrupted();
            }
        }
    }

    /// The robot is out of the dock its last work ended in, if it stood in one still:
    /// nothing of the port is listened to any more. A module that talks to other equipment by
    /// then is not the port's: the lines a robot failed in a door with stay up.
    fn leave_dock(&self) {
        let Some(port) = &self.feed.port else {
            return;
        };
        let left = lock(&port.in_dock).take();
        if left.is_some_and(|left| !left.is_unheard())
            && let Ok(mut pio) = port.pio.try_lock()
            && let Some(pio) = pio.as_mut()
        {
            pio.command(PioCommand::default());
        }
    }

    /// Hands what the fleet sent on `topic` to its handler.
    async fn on_publish(self: &Arc<Self>, topics: &Topics, topic: &str, payload: &[u8]) {
        if topic == topics.cmd {
            self.on_dispatch(payload).await;
        } else if topic == topics.interrupt {
            self.on_interrupt(payload).await;
        } else if topic == topics.init {
            self.on_init(payload).await;
        } else if topic == topics.sync {
            self.on_sync(payload).await;
        } else if topic == topics.counters_cmd {
            self.on_counters(payload);
        }
    }

    async fn on_interrupt(self: &Arc<Self>, payload: &[u8]) {
        let Ok(req) = pb::InterruptRequest::decode(payload) else {
            tracing::warn!("fleet link: unreadable interrupt");
            return;
        };
        let order = self.order.lock().await;
        let stance = self.stance();
        let taken = self.link().answer(&req, stance);
        let refused = match taken {
            Ok(orders) => {
                self.carry_out(orders).await;
                None
            }
            Err(refusal) => Some(refusal),
        };
        let ack = interrupt_ack(req.request_id, refused);
        drop(order);
        self.send(interrupt_ack_topic(self.robot()), &ack).await;
    }

    /// Fetches `bundle` until the robot receives it or no longer wants it, from
    /// where the fleet's latest notice of it says, and reports the state once it
    /// is received.
    async fn fetch(self: Arc<Self>, bundle: BundleRef) {
        let mut bytes = Vec::new();
        let mut pause = FETCH_PAUSE;
        let mut failed = false;
        loop {
            if failed {
                tokio::time::sleep(pause).await;
                pause = (pause * 2).min(FETCH_PAUSE_MAX);
            }
            let Some(notice) = self.link().fetch_next(&bundle) else {
                return;
            };
            let fetched =
                bundle_fetch::fetch(self.tls.as_ref(), &notice.url, notice.size, &mut bytes).await;
            failed = true;
            if let Err(e) = fetched {
                tracing::warn!("fleet link: fetching layout {}: {e}", bundle.hash);
                continue;
            }
            // Checked before the link is taken: hashing and decoding a whole bundle
            // under it would hold up the state frames and a handover's stop.
            let received = match Link::check_layout(&notice, &bytes) {
                Ok(checked) => {
                    let mut link = self.link();
                    // Checked again under the lock: a notice meanwhile may have let
                    // the bundle go, and one received then would be kept for nothing.
                    if link.fetch_next(&bundle).is_none() {
                        return;
                    }
                    Ok(link.keep_layout(&notice, checked))
                }
                Err(e) => Err(e),
            };
            match received {
                Ok(_) => {
                    tracing::info!(
                        "fleet link: robot {} received layout {} ({})",
                        self.robot(),
                        bundle.hash,
                        bundle.map
                    );
                    self.report();
                    failed = false;
                }
                Err(e) => {
                    tracing::warn!("fleet link: layout {} fetched: {e}", bundle.hash);
                    bytes.clear();
                }
            }
        }
    }

    /// Carries task `job` out to its end, unless the robot leaves it first: its
    /// path, `started` already if any and watched from `events`, then the
    /// handshake at its end.
    ///
    /// `unsettled` is held while the worker reads what the runtime says of a path
    /// and acts on its end, so a stop asked for keeps that end on disk; it is let
    /// go before a door, a wait for the route's release or a handshake.
    async fn run(
        self: Arc<Self>,
        job: Job,
        started: bool,
        events: broadcast::Receiver<RuntimeEvent>,
        mut unsettled: Option<Unsettled>,
    ) {
        let run = job.run;
        let from = self.feed.motion.borrow().pose;
        let mut completed = false;
        let driven = if !started {
            Err(Ending::of(PATH_REFUSED))
        } else if job.path.is_empty() {
            // One that begins at a door goes on through it.
            completed = job.drives();
            Ok(())
        } else {
            let marker = self.feed.dock_marker.as_ref();
            match watch_path(
                &self.link,
                &self.feed.duty,
                events,
                run,
                job.path_id,
                marker,
                &mut unsettled,
            )
            .await
            {
                Ok(Driven::Completed { marker_writes }) => {
                    completed = true;
                    self.link().path_driven(run);
                    if let (Some(marker), Some(writes)) = (marker, marker_writes) {
                        port_work::unmark_left(
                            marker,
                            writes,
                            job.leaves.as_deref(),
                            &self.feed.control,
                        )
                        .await;
                    }
                    Ok(())
                }
                Ok(Driven::Left) => Ok(()),
                Err(e) => Err(Ending::of(e)),
            }
        };
        self.drove(from, completed);
        let mut place =
            Place::end_of(&job.path).unwrap_or_else(|| Place::at(self.feed.motion.borrow().pose));
        let driven = match driven {
            Ok(()) if !job.doors.is_empty() => {
                self.by_doors(from, &job, &mut place, &mut unsettled).await
            }
            driven => driven,
        };
        let ended = match (driven, job.equipment.as_ref().zip(job.dock.as_ref())) {
            // A robot that left the take while it waited has no work to do there.
            (Ok(()), Some(_)) if self.link().called_off(run) => Err(Ending::of(CANCELLED)),
            (Ok(()), Some((step, dock))) => {
                unsettled = None;
                self.work_from(place, &job, step, dock).await
            }
            (driven, _) => driven,
        };
        // The take's work is over and its flow cap with it, lifted before the
        // fleet can read the task ended and send the next: a cap left behind
        // would slow a drive that is not the fleet's traffic.
        let lift = take_end_lift(run);
        if self.feed.control.send(lift).await.is_err() {
            tracing::error!("fleet link: the robot's runtime is gone");
        }
        match ended {
            Ok(()) => {
                // A take the robot left while it waited (a cancel, an E-Stop) is
                // not done: neither reported nor counted.
                if self.link().completed(run) {
                    tracing::info!("fleet link: task {} done", job.task_id);
                    if let Some(book) = &self.feed.counters {
                        book.add(crate::counters::items::TASKS_DONE, 1.0);
                    }
                }
                self.report();
            }
            Err(ending) => {
                if ending_level(&ending.error) == tracing::Level::INFO {
                    tracing::info!("fleet link: task {} cancelled", job.task_id);
                } else {
                    tracing::warn!(
                        "fleet link: task {} failed: {}{}",
                        job.task_id,
                        ending.error,
                        ending
                            .handshake
                            .as_ref()
                            .map_or(String::new(), |h| format!(" ({h:?})"))
                    );
                }
                let ended = self.link().failed(
                    run,
                    &ending.error,
                    ending.handshake.as_ref(),
                    ending.door.as_ref(),
                );
                if let Some(ended) = ended {
                    self.report();
                    drop(unsettled);
                    self.send(event_topic(self.robot()), &failed_event(ended))
                        .await;
                }
            }
        }
    }

    /// Waits, standing between two drives of take `run`, until it may go on: its route
    /// released up to `node`, if one is named, and the robot on automatic at `place`,
    /// where the last drive left it. A door's stages and a dock's handshake begin only
    /// then, so no stage times out while traffic holds the robot short of them. See
    /// ADR-103.
    ///
    /// No path is on the runtime meanwhile to judge a robot a person moved by: sent
    /// on from elsewhere it would cross the floor to the next drive's first node. It
    /// says so instead, for the fleet to give it a route, and goes on by itself only
    /// from `place`. Returns `false` once the robot left the take. See ADR-018.
    ///
    /// # Errors
    /// The fleet cancelled the take before the robot was known to stand here.
    async fn wait_to_go_on(
        &self,
        run: Run,
        node: Option<u32>,
        place: Place,
    ) -> Result<bool, Ending> {
        if self.link().stands_between_drives(run) {
            return Err(Ending::of(CANCELLED));
        }
        let mut cycle = tokio::time::interval(DRIVE_CYCLE);
        loop {
            // Off automatic a person has it: where they leave it is what counts. Nor
            // is one that does not know its pose anywhere.
            let placed = self.on_automatic() && self.feed.duty.borrow().localized;
            let away = placed.then(|| self.is_away(place));
            let (on, news, released) = {
                let mut link = self.link();
                (
                    link.on(run),
                    away.is_some_and(|away| link.moved_away(run, away)),
                    node.is_none_or(|node| link.released_through(node)),
                )
            };
            if !on {
                return Ok(false);
            }
            if news {
                self.report();
            }
            if released && away == Some(false) {
                return Ok(true);
            }
            cycle.tick().await;
        }
    }

    /// Works the port at the end of `job`'s route once the robot may go on from
    /// `place`, in front of its dock: begun anew each time a person moves the robot
    /// from there before it drives in. Returns `Ok` once the robot left the take.
    async fn work_from(
        &self,
        place: Place,
        job: &Job,
        step: &EquipmentStep,
        dock: &Dock,
    ) -> Result<(), Ending> {
        while self
            .wait_to_go_on(job.run, Some(job.last_node), place)
            .await?
        {
            let ended = self.work_at_port(job, step, dock).await;
            if !ended.as_ref().is_err_and(|e| e.turned_back) {
                return ended;
            }
        }
        Ok(())
    }

    /// Whether the robot stands elsewhere than at `place`.
    fn is_away(&self, place: Place) -> bool {
        place.is_far_from(self.feed.motion.borrow().pose)
    }

    /// Drives `job`'s route on from its first door, as [`Self::pass_doors`] does, the robot's
    /// drive having begun at `from`.
    async fn by_doors(
        self: &Arc<Self>,
        from: Pose,
        job: &Job,
        place: &mut Place,
        unsettled: &mut Option<Unsettled>,
    ) -> Result<(), Ending> {
        let passed = self.pass_doors(job.run, job, place, unsettled).await;
        self.drove(from, passed.is_ok());
        passed
    }

    /// Passes the doors on take `run`'s route in turn, driving the route on from
    /// each. A door left open behind the robot is named on the next state frame and
    /// the robot drives on; a pass called off ends the task as cancelled once the
    /// robot stands clear of the door; one that fails ends it with the door's
    /// failure. Returns `Ok` early when the robot left the take. See ADR-102.
    async fn pass_doors(
        self: &Arc<Self>,
        run: Run,
        job: &Job,
        place: &mut Place,
        unsettled: &mut Option<Unsettled>,
    ) -> Result<(), Ending> {
        let mut legs = job.doors.iter().peekable();
        while let Some(&leg) = legs.peek() {
            if self.link().called_off(run) {
                return Err(Ending::of(CANCELLED));
            }
            *unsettled = None;
            if !self.wait_to_go_on(run, Some(leg.after), *place).await? {
                return Ok(());
            }
            let Some(port) = &self.feed.port else {
                return Err(Ending::of(
                    "a door on the route needs the robot's PIO module",
                ));
            };
            let mut pio = port.pio.lock().await;
            let Some(handle) = pio.as_mut() else {
                return Err(Ending::of(
                    "a door on the route needs the robot's PIO module",
                ));
            };
            if let Some(set_up) = &port.set_up_door {
                set_up(&leg.door).map_err(Ending::of)?;
            }
            let Some(call_off) = self.link().begin_door(run) else {
                return Ok(());
            };
            let path = Uuid::new_v4();
            self.link().piece(run, path, leg.through_route_of.clone());
            self.report();
            let ended = self
                .work_door(run, (port, handle), (leg, path), *place, &call_off)
                .await;
            drop(pio);
            if let Ok(Passed {
                result: Ok(()),
                turned_back: true,
            }) = &ended
            {
                self.link().end_door(run);
                // The same door again, once the robot stands in front of it.
                if call_off.load(std::sync::atomic::Ordering::Acquire) {
                    return Err(Ending::of(CANCELLED));
                }
                continue;
            }
            let ended = ended.map(|e| e.result);
            let passed = matches!(&ended, Ok(Ok(())))
                || matches!(&ended, Ok(Err(failure)) if failure.place == DoorPlace::After);
            let drives_on = if passed {
                self.link().door_passed(run)
            } else {
                self.link().end_door(run);
                false
            };
            match ended {
                Err(reason) => return Err(Ending::of(reason)),
                Ok(Ok(())) => {}
                Ok(Err(failure)) if failure.place == DoorPlace::After => {
                    self.says_left_open(run, &failure);
                }
                Ok(Err(failure)) => {
                    if failure.place == DoorPlace::Inside {
                        self.lower_after_reset();
                    }
                    return Err(Ending {
                        error: HANDSHAKE.to_owned(),
                        handshake: None,
                        door: Some(failure),
                        turned_back: false,
                    });
                }
            }
            if call_off.load(std::sync::atomic::Ordering::Acquire) {
                return Err(Ending::of(CANCELLED));
            }
            *place = Place::end_of(&leg.through).unwrap_or(*place);
            if !drives_on
                || (!leg.then.is_empty()
                    && !self.drive_past_door(run, leg, *place, unsettled).await?)
            {
                return Ok(());
            }
            *place = Place::end_of(&leg.then).unwrap_or(*place);
            legs.next();
        }
        Ok(())
    }

    /// Works the door of `leg` for take `run` over `pio`, the robot standing at `before` and
    /// driving through as `path`. In front of a dock the module is back to its port after.
    async fn work_door(
        &self,
        run: Run,
        (port, pio): (&PortTools, &mut PioHandle),
        (leg, path): (&DoorLeg, Uuid),
        before: Place,
        call_off: &std::sync::atomic::AtomicBool,
    ) -> Result<Passed, String> {
        let on_task = || lock(&self.link).on(run);
        let stands = || before.stands(self.feed.motion.borrow().pose, &leg.through);
        if let Some(left) = lock(&port.in_dock).as_mut() {
            left.heard_elsewhere();
        }
        let robot = DoorRobot {
            control: self.feed.control.clone(),
            duty: &self.feed.duty,
            events: self.feed.events.resubscribe(),
            pio: &mut *pio,
            call_off,
            on_task: &on_task,
            stands: &stands,
        };
        let ended = door_work::run(robot, &leg.door, leg.through.clone(), path).await;
        // Inside the door its lines stay up until people reset the robot.
        let inside = |passed: &Passed| {
            let failure = passed.result.as_ref().err();
            failure.is_some_and(|failure| failure.place == DoorPlace::Inside)
        };
        if !ended.as_ref().is_ok_and(inside) {
            self.listen_to_dock(port, Some(pio));
        }
        ended
    }

    /// Take `run` passed its door, and `failure` left it open behind the robot: the
    /// next state frame names it.
    fn says_left_open(&self, run: Run, failure: &DoorFailure) {
        tracing::warn!(
            "door {}: left open behind the robot, its stage {} failed",
            failure.equipment_id,
            failure.stage
        );
        self.link()
            .left_door_open(run, &failure.equipment_id, failure.stage);
        self.report();
    }

    /// Whether the robot is on automatic: off it the runtime refuses every path.
    fn on_automatic(&self) -> bool {
        self.feed.duty.borrow().mode.is_automatic()
    }

    /// Drives take `run` along the route past the door of `leg`, once the robot is on
    /// automatic at `place`, where the door left it: a switch turned away ends no work,
    /// and one moved elsewhere waits for a route. Returns whether the robot drove it
    /// to its end; `false` once it left the take on the way. Holds `unsettled` while the
    /// path is out, for the path's end the worker is to act on. See ADR-018.
    async fn drive_past_door(
        &self,
        run: Run,
        leg: &DoorLeg,
        place: Place,
        unsettled: &mut Option<Unsettled>,
    ) -> Result<bool, Ending> {
        loop {
            if !self.on_automatic() || self.is_away(place) {
                *unsettled = None;
                if !self.wait_to_go_on(run, None, place).await? {
                    return Ok(false);
                }
            }
            match self.send_past_door(run, leg, unsettled).await {
                Ok(Driven::Completed { .. }) => {
                    self.link().path_driven(run);
                    return Ok(true);
                }
                Ok(Driven::Left) => return Ok(false),
                // Refused for the switch, turned as the path went out.
                Err(PATH_REFUSED) if !self.on_automatic() => {
                    if self.link().stands_between_drives(run) {
                        return Err(Ending::of(CANCELLED));
                    }
                }
                Err(e) => return Err(Ending::of(e)),
            }
        }
    }

    /// Sends the route past the door of `leg` as one path for take `run` and watches it
    /// to its end.
    async fn send_past_door(
        &self,
        run: Run,
        leg: &DoorLeg,
        unsettled: &mut Option<Unsettled>,
    ) -> Result<Driven, &'static str> {
        let path = Uuid::new_v4();
        *unsettled = self.unsettled();
        let order = self.order.lock().await;
        let released = {
            let mut link = self.link();
            // A cancel taken once the door was passed ended the task with the robot
            // standing: nothing is left to drive.
            if !link.on(run) {
                return Ok(Driven::Left);
            }
            link.piece(run, path, leg.then_route_of.clone());
            link.released_of(&leg.then_route_of)
        };
        // Subscribed before the path starts: a path the runtime ends at once ends
        // before the watcher first looks.
        let events = self.feed.events.resubscribe();
        let start = ControlCommand::StartNavigation {
            task_id: path,
            waypoints: leg.then.clone(),
            released,
        };
        if self.feed.control.send(start).await.is_err() {
            return Err(PATH_REFUSED);
        }
        drop(order);
        self.report();
        let marker = self.feed.dock_marker.as_ref();
        watch_path(
            &self.link,
            &self.feed.duty,
            events,
            run,
            path,
            marker,
            unsettled,
        )
        .await
    }

    /// Drops the PIO lines a door pass left up inside the door, or work at a port that
    /// ended with the robot in the dock, once a person has reset the robot: the halt stops
    /// the robot first, and the reset lets it go. A handshake that holds the module
    /// meanwhile is let finish first.
    ///
    /// In a dock the module goes on listening to the port of the work that left the robot
    /// there: the equipment tells whether it still sees the payload before the robot drives
    /// out. One people have driven out by then listens to nobody.
    fn lower_after_reset(&self) {
        let Some(port) = self.feed.port.clone() else {
            return;
        };
        let mut duty = self.feed.duty.clone();
        let ended = port.ended.load(std::sync::atomic::Ordering::Acquire);
        tokio::spawn(async move {
            let stopped = |d: &DutySample| d.fault == probe_robot::RobotFaultState::EmergencyStop;
            if duty.wait_for(stopped).await.is_err()
                || duty.wait_for(|d| !stopped(d)).await.is_err()
            {
                return;
            }
            let mut pio = port.pio.lock().await;
            // Work begun since has the lines, down or up, as it means them.
            if port.ended.load(std::sync::atomic::Ordering::Acquire) != ended {
                return;
            }
            if let Some(pio) = pio.as_mut() {
                let mut left = lock(&port.in_dock);
                let peer = left.as_ref().and_then(LeftInDock::peer);
                pio.command(PioCommand { peer, lines: 0 });
                pio.set_transferring(false);
                if let Some(left) = left.as_mut() {
                    left.heard_again();
                }
            }
        });
    }

    /// Has the module, its lines down, back to the port the robot's last work in the dock was
    /// at, where a payload may hang, if it has talked to other equipment since.
    fn listen_to_dock(&self, port: &PortTools, pio: Option<&mut PioHandle>) {
        let at = self.feed.motion.borrow().pose;
        if let Some(pio) = pio
            && let Some(left) = lock(&port.in_dock).as_mut()
            && left.is_unheard()
            && left.holds(at)
        {
            let peer = left.peer();
            pio.command(PioCommand { peer, lines: 0 });
            left.heard_again();
        }
    }

    /// Runs the handshake `step` asks for at the end of `job`'s path, and reads the
    /// payload a pick takes on, where the job asks for it. Returns `Ok` without either
    /// when the robot left the take first.
    ///
    /// The reading starts as the payload lands and goes on beside the handshake: the
    /// drive out of the dock and the signals to the equipment never wait for it, as the
    /// equipment is held until the robot is out. A pick done waits for the reading to
    /// end, so the fleet knows what is aboard before it sends the robot on; one that
    /// failed does not. See ADR-115.
    async fn work_at_port(
        &self,
        job: &Job,
        step: &EquipmentStep,
        dock: &Dock,
    ) -> Result<(), Ending> {
        let run = job.run;
        let Some(port) = &self.feed.port else {
            return Err(Ending::of(
                "equipment work needs the robot's transfer device or PIO module",
            ));
        };
        // Waits out a handshake an emergency stop left running; the task can
        // still be cancelled meanwhile.
        let mut pio = port.pio.lock().await;
        let (charge_stop, docked) = {
            let mut link = self.link();
            if !link.begin_handshake(run) {
                return Ok(());
            }
            (
                step.direction.is_none().then(|| link.charge_stop()),
                link.docked(run),
            )
        };
        // A pick or drop moves the payload once its transfer begins, not as the
        // robot drives into the dock: from then, finished or not, the fleet's word
        // on the load no longer holds until its next task. One that ends before,
        // failed or cancelled, moved nothing, and the word stands.
        let (tell, told) = tokio::sync::oneshot::channel();
        let once_moved = async {
            if step.direction.is_some() && told.await.is_ok() {
                self.link().transfer_begins(step.slot.as_deref());
                lock(&self.feed.drive).set_aboard(LoadAboard::Unknown);
                self.drive_by().await;
            }
        };
        let (landed, seated) = tokio::sync::oneshot::channel();
        let mut reading = Box::pin(self.read_payload(port.reader.as_ref(), job, seated));
        let mut read = false;
        let on_task = || lock(&self.link).on(run);
        let handshake = self
            .handshake(
                port,
                pio.as_mut(),
                (step, dock),
                (charge_stop, docked, tell, landed),
                (job.told.clone(), job.stays, &on_task),
            )
            .instrument(tracing::info_span!("port", robot = %self.robot(), task = %run.task));
        let ended = {
            let mut worked = Box::pin(async { tokio::join!(handshake, once_moved).0 });
            loop {
                tokio::select! {
                    ended = &mut worked => break ended,
                    () = &mut reading, if !read => read = true,
                }
            }
        };
        drop(pio);
        if let (Ok(()), Some(direction)) = (&ended, step.direction) {
            self.link().transferred(step.slot.as_deref(), direction);
        }
        if let Some(book) = &self.feed.counters {
            count_transfer(book, step, &ended);
        }
        if ended.is_ok() && !read {
            reading.await;
        }
        self.link().end_handshake(run);
        ended
    }

    /// Reads the payload `job` takes on with `reader`, once `seated` tells that it is on
    /// the robot, and reports what became of it. Reads nothing when the job does not ask
    /// for it or the payload never comes.
    async fn read_payload(
        &self,
        reader: Option<&tokio::sync::Mutex<IdentifierReader>>,
        job: &Job,
        seated: tokio::sync::oneshot::Receiver<()>,
    ) {
        let Some(asked) = &job.scan else {
            return;
        };
        if seated.await.is_err() {
            return;
        }
        let mut reader = match reader {
            Some(reader) => Some(reader.lock().await),
            None => None,
        };
        let on_task = || self.link().on(job.run);
        let Some(read) = payload_scan::read(reader.as_deref_mut(), asked, on_task).await else {
            return;
        };
        if let Some(id) = &read.id {
            tracing::info!(
                "fleet link: task {} took on payload `{id}`, read on try {}",
                job.task_id,
                read.tries
            );
        } else {
            tracing::warn!(
                "fleet link: the payload task {} took on was not read in {} tries",
                job.task_id,
                read.tries
            );
        }
        let slot = job.equipment.as_ref().and_then(|step| step.slot.clone());
        let kept = self.link().scanned(job.run, slot, read);
        if kept {
            self.report();
        }
    }

    /// The checks the robot runs after the charge `step` asks for: the model's, when
    /// this charge is one it checks after among those it has begun. The lifetime
    /// count takes in a charge only once its current has flowed, so this one is added
    /// to it.
    fn after_charge_checks(
        &self,
        step: &EquipmentStep,
    ) -> Option<probe_runtime::BehaviorCheckSection> {
        if step.direction.is_some() {
            return None;
        }
        let checks = self.link().behavior_check().cloned()?;
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a count of charges, whole and far below 2^53"
        )]
        let charges = self
            .feed
            .counters
            .as_ref()
            .map(|book| book.value(crate::counters::items::CHARGES).max(0.0) as u64 + 1);
        checks.due_after(charges).then_some(checks)
    }

    async fn handshake(
        &self,
        port: &PortTools,
        mut pio: Option<&mut PioHandle>,
        (step, dock): (&EquipmentStep, &Dock),
        (charge_stop, docked, payload_moves, payload_landed): (
            Option<Arc<std::sync::atomic::AtomicBool>>,
            Option<Arc<std::sync::atomic::AtomicBool>>,
            Tell,
            Tell,
        ),
        (told, stays, on_task): (LoadAboard, bool, &(dyn Fn() -> bool + Send + Sync)),
    ) -> Result<(), Ending> {
        if let Some(set_up) = &port.set_up {
            set_up(step).map_err(Ending::of)?;
        }
        let checks = self.after_charge_checks(step);
        let docking = self.link().docking_of(step.slot.as_deref());
        // One table for the whole handshake: it changes only while the robot has no work.
        let table = self.feed.control.judged().now().alarm_table;
        let slot = self.feed.deck.slot(step.slot.as_deref());
        let left = self.left_in_this_dock(port);
        let left = left.and_then(|left| self.feed.deck.slot(left.slot()));
        self.alarms_name(step.slot.as_deref());
        let robot = Robot {
            control: self.feed.control.clone(),
            motion: &self.feed.motion,
            duty: &self.feed.duty,
            events: self.feed.events.resubscribe(),
            pio: pio.as_deref_mut(),
            transfer: slot.map(|slot| &slot.ends),
            senses_load: slot.is_some_and(|slot| slot.senses_load),
            sensing: port.sensing.clone(),
            charge: port.charge.clone(),
            stop: charge_stop,
            dock_marker: self.feed.dock_marker.clone(),
            alarms: Some((&self.feed.alarms, &table)),
            stays,
            checks_contactor: checks
                .as_ref()
                .is_some_and(probe_runtime::BehaviorCheckSection::checks_contactor),
            checks_steer: checks
                .as_ref()
                .and_then(probe_runtime::BehaviorCheckSection::steer_check)
                .map(|spec| spec.limit_ms()),
            after_charge: Some(&port.after_charge),
            docked,
            payload_moves: Some(payload_moves),
            payload_landed: Some(payload_landed),
            in_dock: Some(&port.in_dock),
            left,
            deck: Some((&self.feed.deck, step.slot.as_deref())),
            told,
            on_task: Some(on_task),
        };
        let ended = port_work::run(robot, step, dock, &docking).await;
        port.ended.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        match ended {
            // A charge stopped early, by the fleet or by people, ends as cancelled.
            Ok(Some(ended)) => {
                if !ended.halted {
                    self.listen_to_dock(port, pio);
                }
                if let Some(left) = &ended.in_dock
                    && ended.result.is_err()
                    && (step.direction.is_some() || left.is_unheard())
                {
                    self.lower_after_reset();
                }
                if ended.moved_off {
                    tracing::warn!("charge: the robot was pulled off the charger while charging");
                }
                match (ended.result, ended.stopped) {
                    (Ok(()), Some(ChargeStop::Robot(code))) => {
                        tracing::warn!("charge: stopped by the robot on {}", code.name());
                        Err(Ending::of(CHARGE_STOPPED))
                    }
                    (Ok(()), Some(ChargeStop::Fleet | ChargeStop::Person)) => {
                        Err(Ending::of(CANCELLED))
                    }
                    (Ok(()), None) => Ok(()),
                    (Err(failure), _) => Err(Ending {
                        error: HANDSHAKE.to_owned(),
                        handshake: Some(failure),
                        door: None,
                        turned_back: ended.turned_back,
                    }),
                }
            }
            Ok(None) => Err(Ending::of("equipment.protocol: none for the robot to run")),
            Err(e) => Err(Ending::of(e)),
        }
    }
}

/// What the seat locks is plain data, valid after a panic elsewhere.
fn lock<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Drops the entries of frames that went out more than [`UNCONFIRMED`] before
/// `now`: a link still up since has passed them on.
fn forget_confirmed<T>(sent: &mut VecDeque<(Instant, T)>, now: Instant) {
    while sent
        .front()
        .is_some_and(|(at, _)| now.duration_since(*at) > UNCONFIRMED)
    {
        sent.pop_front();
    }
}

/// Where a drive of a take left the robot, for the next to go on from.
#[derive(Debug, Clone, Copy)]
pub(super) struct Place {
    x: f64,
    y: f64,
    /// How far from there the robot still stands at it, m: the node's arrival
    /// distance, which every drive ends within.
    within: f64,
}

impl Place {
    /// The end of `path`; `None` for no path.
    pub(super) fn end_of(path: &[probe_robot::types::Waypoint]) -> Option<Self> {
        path.last().map(|end| Self {
            x: end.x,
            y: end.y,
            within: end
                .arrival_m
                .unwrap_or(0.0)
                .max(probe_world::DEFAULT_NODE_ARRIVAL_RADIUS_M),
        })
    }

    /// Where a robot with nothing to drive first stands as its take begins.
    pub(super) fn at(pose: probe_robot::types::Pose) -> Self {
        Self {
            x: pose.x,
            y: pose.y,
            within: probe_world::DEFAULT_NODE_ARRIVAL_RADIUS_M,
        }
    }

    /// Where a robot at `pose` stands that waits here for a door it passes along `through`.
    fn stands(
        self,
        pose: probe_robot::types::Pose,
        through: &[probe_robot::types::Waypoint],
    ) -> Stands {
        if !self.is_far_from(pose) {
            Stands::InFront
        } else if in_the_way((pose.x, pose.y), (self.x, self.y), self.within, through) {
            Stands::InTheWay
        } else {
            Stands::Elsewhere
        }
    }

    fn is_far_from(self, pose: probe_robot::types::Pose) -> bool {
        (pose.x - self.x).hypot(pose.y - self.y) > self.within
    }
}

/// How a path the robot did not fail ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Driven {
    /// The runtime drove it to its end, with the dock marker's writes begun by
    /// then; `None` without a marker, or once a later take has begun, whose
    /// docking the marker may already be.
    Completed { marker_writes: Option<u64> },
    /// The robot left its take first, whose ending is already told and whose path
    /// its order dropped.
    Left,
}

/// The dock `marker`'s writes begun so far, for removing it once take `run`'s path
/// ended; `None` once a later take has begun on `link`. Read under the lock that
/// guards `link`: see [`watch_path`].
pub(super) fn marker_writes(link: &Link, run: Run, marker: Option<&DockMarker>) -> Option<u64> {
    marker.filter(|_| link.latest(run)).map(DockMarker::writes)
}

/// Watches path `path` of take `run` to its end, reading the runtime's `events`
/// from before the path started. Returns how it ended.
///
/// A path the runtime let go for a stop ends as the robot's emergency stop when it
/// was one, and as dropped otherwise. The event says which stop: a person may have
/// reset it by the time it is read, and the fleet may hear of it later still. A path
/// seen in the runtime and then gone, with no event of its end within
/// [`ENDING_GRACE`], as when this reader fell too far behind the events, ends the
/// same way, by the stop that stands as it goes.
///
/// A path not yet taken up is waited for, however long: the runtime refuses a path
/// it will not drive with an event, and a command held behind a full ring is not
/// lost, so a path not taken up is only late. A runtime that stops ticking is
/// stopped by its supervisor, which ends the process and this wait with it.
///
/// The marker's writes are counted under the link's lock, while no later take has
/// begun: a take begins only under that lock, and its docking writes the marker
/// after, so the count cannot be that docking's. Counted after the lock is let go,
/// a stalled watcher could read the next docking's count and remove its marker.
///
/// Once the runtime is gone and every event it sent is read, the path neither ends
/// nor fails: the process is stopping. The watch lets `unsettled` go and waits on
/// nothing until the process ends, so no failure is made up and kept as the
/// robot's last.
pub(super) async fn watch_path(
    link: &Mutex<Link>,
    duty: &watch::Receiver<DutySample>,
    mut events: broadcast::Receiver<RuntimeEvent>,
    run: Run,
    path: Uuid,
    marker: Option<&DockMarker>,
    unsettled: &mut Option<Unsettled>,
) -> Result<Driven, &'static str> {
    let started = Instant::now();
    let mut taken_up = false;
    let mut late_logged = false;
    // Once the path left the runtime: since when, and under an emergency stop.
    let mut gone = None;
    let mut cycle = tokio::time::interval(DRIVE_CYCLE);
    loop {
        cycle.tick().await;
        if !lock(link).on(run) {
            return Ok(Driven::Left);
        }
        loop {
            match events.try_recv() {
                Ok(RuntimeEvent::NavigationCompleted { task_id }) if task_id == path => {
                    return Ok(Driven::Completed {
                        marker_writes: marker_writes(&lock(link), run, marker),
                    });
                }
                Ok(RuntimeEvent::NavigationRefused { task_id }) if task_id == path => {
                    return Err(PATH_REFUSED);
                }
                Ok(RuntimeEvent::NavigationFailed { task_id, .. }) if task_id == path => {
                    return Err(PATH_FAILED);
                }
                // The fleet's cancel, taken by the runtime once the robot stands.
                Ok(RuntimeEvent::NavigationCancelled { task_id }) if task_id == path => {
                    return Err(CANCELLED);
                }
                Ok(RuntimeEvent::NavigationDropped { task_id, stop }) if task_id == path => {
                    return Err(if stop == probe_robot::RobotFaultState::EmergencyStop {
                        EMERGENCY_STOP
                    } else {
                        PATH_DROPPED
                    });
                }
                Ok(_) | Err(broadcast::error::TryRecvError::Lagged(_)) => {}
                Err(broadcast::error::TryRecvError::Closed) => {
                    *unsettled = None;
                    return std::future::pending().await;
                }
                Err(broadcast::error::TryRecvError::Empty) => break,
            }
        }
        let (on_it, stopped) = {
            let duty = duty.borrow();
            (
                duty.task == Some(path),
                duty.fault == probe_robot::RobotFaultState::EmergencyStop,
            )
        };
        if on_it {
            taken_up = true;
            gone = None;
        } else if taken_up {
            // The ending event may trail the duty sample by a bridge drain.
            let (since, under_stop) = gone.get_or_insert_with(|| (Instant::now(), false));
            *under_stop |= stopped;
            if since.elapsed() >= ENDING_GRACE {
                return Err(if *under_stop {
                    EMERGENCY_STOP
                } else {
                    PATH_DROPPED
                });
            }
        } else if !late_logged && started.elapsed() >= TAKE_UP {
            late_logged = true;
            tracing::warn!(
                "fleet link: path {path} not taken up by the runtime within {} ms, still waiting",
                TAKE_UP.as_millis()
            );
        }
    }
}

/// The runtime command that lifts the flow cap as take `run` ends. A cap the
/// link took for `run` before it ended can reach the runtime after this lift,
/// its cap order queued behind it, and is refused there. The lift itself can
/// come late too: a take left on an emergency stop ends at the link before its
/// route worker does, and the next take's cap may reach the runtime first, which
/// the lift then leaves in place.
pub(super) const fn take_end_lift(run: Run) -> ControlCommand {
    ControlCommand::SpeedCapEnd { take: run.number }
}

/// The level a task that ended with `error` is logged at: a cancel the fleet asked
/// for is no failure and is told at info, and every other ending is a failure, told
/// as a warning for the people who look.
fn ending_level(error: &str) -> tracing::Level {
    if error == CANCELLED {
        tracing::Level::INFO
    } else {
        tracing::Level::WARN
    }
}

/// How often a task's drive is watched.
const DRIVE_CYCLE: Duration = Duration::from_millis(20);
/// How long the runtime takes a path up within on a host that keeps up; past it the
/// wait is logged, not ended.
const TAKE_UP: Duration = Duration::from_secs(1);
/// How long a path may be gone from the runtime before its ending is missed.
const ENDING_GRACE: Duration = Duration::from_millis(500);

/// What the program asks of the fleet link as it ends.
pub struct LinkEnding {
    seat: Arc<Seat>,
    /// How far the link got in leaving its broker.
    leaving: watch::Receiver<Leaving>,
}

/// How far the fleet link got in leaving its broker as the program ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Leaving {
    /// Not asked to leave, or still on its way.
    Not,
    /// The broker acknowledged the subscribe sent after the last word: it
    /// acknowledges one connection's packets in order, so it had acknowledged
    /// the two publishes before it.
    Heard,
    /// The leave went out.
    Left,
    /// The connection failed while the link was leaving.
    Failed,
}

impl LinkEnding {
    /// Sends the state as the robot ends and the counters' newest row, then
    /// leaves the broker, and says whether the broker has them, within `within`.
    /// A broker acknowledges one connection's packets in order: its answer to a
    /// subscribe sent after the two says it acknowledged them, as a write to the
    /// socket alone would not on a link that is going. The subscribe is one the
    /// robot already holds, inside its own topics: a broker answers every
    /// subscribe it allows, and not an unsubscribe from a filter never held.
    ///
    /// From the call on, the link sends nothing else and hands on nothing it
    /// hears: the runtime has ended, and an answer now could accept work.
    ///
    /// The process has stopped the robot and committed its counters before this:
    /// nothing here waits on the robot, only on the connection. Off its broker
    /// the link sends nothing and says no; the row stays committed in the store,
    /// and the store's next connection sends its newest row again.
    pub async fn close(&self, within: Duration) -> bool {
        let seat = &self.seat;
        seat.closing
            .store(true, std::sync::atomic::Ordering::Release);
        if !*seat.up.borrow() {
            return false;
        }
        let reached = |want: Leaving| {
            let mut leaving = self.leaving.clone();
            async move {
                matches!(
                    leaving
                        .wait_for(|l| *l == want || *l == Leaving::Failed)
                        .await
                        .map(|l| *l),
                    Ok(l) if l == want
                )
            }
        };
        let leave = async {
            if !seat.report_ending().await {
                return false;
            }
            if let Some((_, counters)) = seat.counters_head()
                && seat
                    .client
                    .publish(
                        counters_topic(seat.robot()),
                        QoS::AtLeastOnce,
                        true,
                        counters,
                    )
                    .await
                    .is_err()
            {
                return false;
            }
            if seat
                .client
                .subscribe(counters_cmd_topic(seat.robot()), QoS::AtLeastOnce)
                .await
                .is_err()
                || !reached(Leaving::Heard).await
            {
                return false;
            }
            seat.client.disconnect().await.is_ok() && reached(Leaving::Left).await
        };
        tokio::time::timeout(within, leave).await.unwrap_or(false)
    }
}

/// Starts the link: it dials the first broker and keeps the robot connected
/// for as long as the process runs, until the program asks it to leave as it
/// ends ([`LinkEnding::close`]).
///
/// # Errors
/// `brokers` names no broker.
pub fn spawn(link: Link, feed: RobotFeed, brokers: Brokers) -> Result<LinkEnding, String> {
    let robot = link.robot_id();
    let tls = brokers.tls.clone();
    let options = move |addr: &(String, u16)| robot_mqtt_options(robot, addr, tls.as_ref());
    let first = brokers
        .addrs
        .first()
        .ok_or_else(|| "the fleet link names no broker".to_owned())?;
    let (client, mut eventloop) = AsyncClient::new(options(first), 32);
    let (up, up_seen) = watch::channel(false);
    let seat = Arc::new(Seat {
        boot_id: link.boot.id.to_string(),
        link: Mutex::new(link),
        client,
        feed,
        tls: brokers.tls.clone(),
        alarms: Mutex::new(FrameAlarms::default()),
        counters_sent: Mutex::new(None),
        settings_sent: Mutex::new(None),
        announced_chain: Mutex::new(String::new()),
        announced_drive: Mutex::new(None),
        introduced: std::sync::atomic::AtomicBool::new(false),
        announcing: tokio::sync::Mutex::new(()),
        last_sent: Mutex::new(None),
        up: up_seen.clone(),
        closing: std::sync::atomic::AtomicBool::new(false),
        order: tokio::sync::Mutex::new(()),
    });
    let (leaving, left) = watch::channel(Leaving::Not);

    let beating = Arc::clone(&seat);
    tokio::spawn(async move {
        let mut beat = tokio::time::interval(STATE_HEARTBEAT);
        let mut poll = tokio::time::interval(CHANGE_POLL);
        loop {
            if beating.closing.load(std::sync::atomic::Ordering::Acquire) {
                return;
            }
            tokio::select! {
                _ = beat.tick() => beating.report(),
                _ = poll.tick() => beating.look().await,
            }
        }
    });

    tokio::spawn(hear(Arc::clone(&seat), seat.feed.events.resubscribe()));

    let (inbox, incoming) = mpsc::unbounded_channel::<Inbound>();
    tokio::spawn(handle(Arc::clone(&seat), incoming));

    tokio::spawn(watch_link(up_seen, seat.feed.control.clone()));

    let addrs = brokers.addrs;
    let receiving = Arc::clone(&seat);
    tokio::spawn(async move {
        let (topics, state) = (Topics::of(robot), state_topic(robot));
        let received = |p: rumqttc::Publish| {
            receiving.stop_on_receipt(&topics, &p.topic, &p.payload);
            let _ = inbox.send(Inbound::Publish(p.topic, p.payload.to_vec()));
        };
        let mut next = 1 % addrs.len();
        loop {
            let polled = eventloop.poll().await;
            let closing = receiving.closing.load(std::sync::atomic::Ordering::Acquire);
            if note_leaving(&polled, closing, &leaving) {
                return;
            }
            match polled {
                Ok(Event::Incoming(Packet::ConnAck(_))) => {
                    tracing::info!("fleet link: connected");
                    up.send_replace(true);
                    let _ = inbox.send(Inbound::Connected);
                }
                Ok(Event::Incoming(Packet::Publish(_))) if closing => {}
                Ok(Event::Incoming(Packet::Publish(p))) => received(p),
                Ok(_) => {}
                Err(e) => {
                    tracing::debug!("fleet link: broker unreachable: {e}");
                    // From here on no state frame is queued: a report queues its frame
                    // with the link still read as up, or not at all.
                    let dropped = up.send_replace(false);
                    if dropped {
                        drop_late_frames(&mut eventloop, &receiving.client, &state);
                    }
                    // Ahead of the drop, as they came.
                    read_before_the_end(&mut eventloop)
                        .into_iter()
                        .for_each(received);
                    receiving
                        .introduced
                        .store(false, std::sync::atomic::Ordering::Release);
                    if dropped {
                        let _ = inbox.send(Inbound::Dropped(Instant::now()));
                    }
                    if addrs.len() > 1 {
                        eventloop.mqtt_options = options(&addrs[next]);
                        next = (next + 1) % addrs.len();
                    }
                    tokio::time::sleep(REDIAL_PAUSE).await;
                }
            }
        }
    });
    Ok(LinkEnding {
        seat,
        leaving: left,
    })
}

/// Takes back out of the queue the frames on `state` that were queued as the connection
/// of `eventloop` failed: after it gave up what was queued by then, and before the link
/// read as down. The next connection would carry them ahead of its first frame, and what
/// they say may be over: a robot given a task with the connection's end would first be
/// heard without it. Anything else queued meanwhile is queued again.
fn drop_late_frames(eventloop: &mut rumqttc::EventLoop, client: &AsyncClient, state: &str) {
    let given_up = std::mem::take(&mut eventloop.pending);
    eventloop.clean();
    let late = std::mem::replace(&mut eventloop.pending, given_up);
    for request in late {
        if let rumqttc::Request::Publish(p) = request
            && p.topic != state
        {
            let _ = client.try_publish(p.topic, p.qos, p.retain, p.payload);
        }
    }
}

/// Handles what the fleet sends, in order: on a task of its own, so the event loop
/// keeps polling while an answer waits for the request queue. Once the program
/// asked the link to leave its broker, it drops what comes: the runtime has
/// ended, and an answer could accept work it will never do.
async fn handle(seat: Arc<Seat>, mut incoming: mpsc::UnboundedReceiver<Inbound>) {
    let topics = Topics::of(seat.robot());
    while let Some(inbound) = incoming.recv().await {
        if seat.closing.load(std::sync::atomic::Ordering::Acquire) {
            continue;
        }
        match inbound {
            Inbound::Connected => seat.introduce().await,
            Inbound::Dropped(at) => seat.link_dropped(at),
            Inbound::Publish(topic, payload) => {
                seat.on_publish(&topics, &topic, &payload).await;
            }
        }
    }
}

/// Notes on `leaving` how far the link got in leaving its broker as `polled`
/// says, while the program has asked it to (`closing`), and says whether the
/// connection is done: the leave went out, or the connection failed while
/// leaving and is not dialled again.
fn note_leaving(
    polled: &Result<Event, rumqttc::ConnectionError>,
    closing: bool,
    leaving: &watch::Sender<Leaving>,
) -> bool {
    if !closing {
        return false;
    }
    match polled {
        Ok(Event::Incoming(Packet::SubAck(_))) => {
            let _ = leaving.send(Leaving::Heard);
            false
        }
        Ok(Event::Outgoing(Outgoing::Disconnect)) => {
            let _ = leaving.send(Leaving::Left);
            true
        }
        Ok(_) => false,
        Err(_) => {
            let _ = leaving.send(Leaving::Failed);
            true
        }
    }
}

/// Hands `seat` the runtime's events as they come, for as long as the runtime
/// sends them.
async fn hear(seat: Arc<Seat>, mut events: broadcast::Receiver<RuntimeEvent>) {
    loop {
        match events.recv().await {
            Ok(event) => seat.heard(&event),
            Err(broadcast::error::RecvError::Lagged(missed)) => {
                tracing::warn!("fleet link: {missed} runtime events went by unheard");
            }
            Err(broadcast::error::RecvError::Closed) => return,
        }
    }
}

/// Raises `FLEET_LINK_LOST` once the link has been off its broker for
/// [`LINK_LOST_AFTER`], from the start too, and lowers it when the link is back.
///
/// Its own task: the one that beats the state frames can wait on a full request
/// queue while the link is down, and the alarm must not wait with it.
async fn watch_link(mut up: watch::Receiver<bool>, control: ControlSender) {
    loop {
        let back = tokio::time::timeout(LINK_LOST_AFTER, up.wait_for(|up| *up))
            .await
            .map(|back| back.is_ok());
        match back {
            Ok(true) => {}
            Ok(false) => return,
            Err(_) => {
                control.set_fleet_link_lost(true);
                if up.wait_for(|up| *up).await.is_err() {
                    return;
                }
                control.set_fleet_link_lost(false);
            }
        }
        if up.wait_for(|up| !*up).await.is_err() {
            return;
        }
    }
}

/// What the event loop hands the link, in the order it came.
enum Inbound {
    /// (Re)connected to a broker.
    Connected,
    /// Found off its broker, at the instant given. Handed in order with the rest:
    /// a handover the old connection brought, handled after the drop was marked,
    /// would take the mark meant for the first handover of the next connection.
    Dropped(Instant),
    Publish(String, Vec<u8>),
}

/// The topics the robot listens on.
struct Topics {
    cmd: String,
    interrupt: String,
    init: String,
    sync: String,
    counters_cmd: String,
}

impl Topics {
    fn of(robot: Uuid) -> Self {
        Self {
            cmd: cmd_topic(robot),
            interrupt: interrupt_topic(robot),
            init: init_topic(robot),
            sync: sync_topic(robot),
            counters_cmd: counters_cmd_topic(robot),
        }
    }
}

/// Whether `now` says something `last` did not, beyond where the robot stands,
/// its clock, its battery and the numbers of its drive limits, which the
/// heartbeat carries.
#[must_use]
pub fn changed(last: &pb::RobotState, now: &pb::RobotState) -> bool {
    let settled = |s: &pb::RobotState| pb::RobotState {
        x: 0.0,
        y: 0.0,
        theta: 0.0,
        wall_clock_ms: None,
        battery: None,
        link: None,
        // Continuous values like the pose: they ride the next frame that goes out
        // and never make one of their own (ADR-113).
        route_offset_mm: None,
        z: None,
        drive_limits: s.drive_limits.as_ref().map(sources_of),
        ..s.clone()
    };
    settled(last) != settled(now)
}

/// `report` with each axis's number left out: a limit whose source stays while
/// its number moves, as the battery's and the field sets' do as the robot
/// drives, waits for the next heartbeat.
fn sources_of(report: &pb::DriveLimitsReport) -> pb::DriveLimitsReport {
    let bare = |axis: &Option<pb::AxisLimit>| {
        axis.as_ref().map(|axis| pb::AxisLimit {
            value: 0.0,
            source: axis.source.clone(),
        })
    };
    pb::DriveLimitsReport {
        speed_mps: bare(&report.speed_mps),
        accel_mps2: bare(&report.accel_mps2),
        decel_mps2: bare(&report.decel_mps2),
        angular_accel_radps2: bare(&report.angular_accel_radps2),
        lateral_accel_mps2: bare(&report.lateral_accel_mps2),
        jerk_mps3: bare(&report.jerk_mps3),
        lateral_jerk_mps3: bare(&report.lateral_jerk_mps3),
        load_mass: report.load_mass,
        without_settings: report.without_settings,
    }
}

#[cfg(test)]
mod tests;
