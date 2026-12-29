//! The robot's link to its fleet over conduit: what the robot announces about
//! itself, what its state frame reports, the handover it takes, and the work and
//! interrupts the fleet sends it.
//!
//! [`Link`] holds the decisions and does no I/O, so a test drives it with plain
//! messages; [`mqtt`] carries them over the fleet's broker and carries the work
//! out on the robot.
//!
//! On every connection the robot announces this boot and reports its state. The
//! fleet answers each announcement with the whole handover for the boot it
//! names; the robot takes only the one for its own boot and reports that boot
//! back, which is how the fleet knows the handover arrived. Updates while the
//! robot runs are taken only from the fleet run of that handover and above the
//! generation the robot holds, by [`SyncOrder`]. See ADR-088.
//!
//! The state frame reports what holds, never a default: a fleet reads a mode,
//! localization the frame leaves out as found.
//!
//! # Work
//!
//! A robot whose boot has no handover yet takes no work: a fleet that never
//! hands over cannot have told it its layout, its emergency stop or its hold.
//! Past the link's own reasons, the robot's state and raised alarms decide at the
//! moment the work arrives ([`probe_robot::admission`]): still starting up, not
//! automatic, a fault, other work or an alarm that refuses work each refuse it
//! with a reason, and the fleet offers it again. The fleet filters by the same
//! rule, but from a report that may be a moment old. See ADR-079.
//! Work is taken one task at a time. The robot reads the task's route on the
//! layout switched on and refuses one planned on another layout, on none, or
//! through a node it lacks (ADR-087). It moves a payload only through its own
//! handshake, so it refuses equipment work where it runs none, whose protocol
//! cannot run, that needs a PIO module it does not carry, or that trades signals
//! without a load sensor of the robot's own to end on. A rejoin, a drive from off
//! the network onto one node, it judges again from where it stands as it takes it
//! and refuses when the node is out of reach or off its axis (ADR-107). A dispatch
//! it already holds, running or done within the mission, is answered and not taken
//! again: the fleet offers a task again when its answer came late. A completion rides the
//! state frame (the task joins the mission's finished ones); any other ending is
//! also sent on its own, with the dispatch's attempt.
//!
//! A door on the route is passed by the robot's own handshake with it (ADR-102):
//! the route is driven in pieces, up to the node before each door, through it, and
//! on from the node past it. The robot refuses doors it cannot pass before it
//! moves: nodes off the route or the wrong way round, two doors overlapping, a
//! protocol that passes no door or needs a PIO module it does not carry. A door
//! is called off rather than refused: a cancel during a door ends the task once
//! the robot stands clear of it. A door that will not close behind the robot is
//! no failure of the task; the next state frame names it once.
//!
//! A handshake with equipment, once begun, is not cancelled: the robot refuses
//! the fleet's cancel and keeps the task through a handover that would cancel it,
//! and the handshake ends on its own, done or failed by its stages' timeouts,
//! with the payload where that ending says. Stopping it halfway would leave the
//! equipment's lines and the payload in a state nobody reports. An emergency stop
//! still stops the robot at once. See ADR-085.

pub mod mqtt;
mod rejoin;
mod self_check;
mod settings;
pub use settings::{FirstPose, ModelInForce};

use probe_device::PioMedium;
use probe_fleet_interface::equipment::dock_refusal::{ALREADY_CARRYING, NOTHING_TO_HAND_OVER};
use probe_fleet_interface::equipment::{
    DoorFailure, DoorLeftOpen, DoorPass, EquipmentStep, HandshakeFailure, TransferDirection,
};
use probe_fleet_interface::handover::{
    AnnouncedLimits, BundleNotice, CONTRACT_VERSION, DeviationLimits, ReclaimAction, RobotAnnounce,
    RobotSettings, SyncOrder, SyncScope,
};
use probe_fleet_interface::types::capability;
use probe_fleet_interface::{
    BUSY, CANCELLED, DRIVE_SETTINGS_REFUSED, EMERGENCY_STOP, FAULT, INITIALIZING, LAYOUT_MISMATCH,
    LoadAboard, NO_HANDOVER, NOT_AUTOMATIC, ROUTE_DIFFERS, ScanMoment, ScanReport, ScanRequest,
    SystemResetRefusal, SystemResetRefusalReason, alarm_refusal, route_hash,
};
use probe_fleet_interface_conduit::{
    announce_to_pb, door_failure_to_pb, doors_from_pb, doors_left_open_to_pb, drive_limits_to_pb,
    equipment_from_pb, handshake_to_pb, init_from_pb, layout_from_pb, load_aboard_from_pb,
    load_to_pb, pb, scan_from_pb, scan_report_to_pb, self_check_to_pb, settings_report_to_pb,
    sync_from_pb, system_reset_refusals_to_pb,
};
use probe_robot::admission::{self, Refusal};
use probe_robot::alarm::PIO_STAGES;
use probe_robot::corners::CornerRefusal;
use probe_robot::types::{Attitude, Leg, Pose, RobotVelocity, Waypoint};
use probe_robot::{
    ActiveAlarms, AlarmGrade, AlarmTable, RobotFaultState, RobotModeState, RobotRunState, StopCause,
};
use probe_runtime::JudgedBy;
use probe_runtime::control_thread::DutySample;
use probe_world::{BUNDLE_KIND_LAYOUT, BundleRef, LayoutBundle};
use uuid::Uuid;

use crate::boot::Boot;
use crate::deck::NamedSlot;
use crate::kept_settings::KeptSettings;
use crate::layout_store::{Dock, LayoutStore, PathRefusal};
use crate::payload_scan::PayloadRead;
use crate::port_work::{
    DockingModel, Fork, IN_THE_DOCK, MIDWAY_NOT_DOCKED, NO_DOCKED_START, NOT_A_DOCK, NOT_DOCKED,
    NOT_LEFT_DOCKED, StaysInDock, inside,
};

/// Why the robot refuses to cancel a task in a handshake with equipment.
pub const IN_HANDSHAKE: &str = "in a handshake with equipment, which ends on its own";

/// What the robot knows of the load in one slot.
#[derive(Debug, Clone, Default)]
struct Aboard {
    /// The slot's name; `None` for that of a robot that carries one payload.
    slot: Option<String>,
    /// What its load sensor read last; `None` without one, while it cannot tell, and from
    /// when a transfer of the slot begins until it is read again. See
    /// [`Link::sense_load`].
    load: Option<bool>,
    /// Whether a payload is in it or may be, for as long as `load` does not say: by
    /// whichever came last of the sensor's reading, the robot's own transfer and the
    /// fleet's word with a task. A start knows of the one kept with the settings.
    laden: bool,
}

impl Aboard {
    /// Whether the slot holds a payload, or may.
    fn carries(&self) -> bool {
        self.load.unwrap_or(self.laden)
    }
}

/// Who the robot is to its fleet.
#[derive(Debug, Clone)]
pub struct Identity {
    /// The robot's id in the fleet's roster; its broker tenant and topics follow
    /// from it.
    pub robot_id: Uuid,
    /// The robot model's name.
    pub model: String,
    /// What is actually fitted, by the fleet's capability names.
    pub capabilities: Vec<String>,
    /// The robot has a charge contactor, to charge at a charger it works over its
    /// own PIO module.
    pub charges: bool,
    /// The robot has a load sensor of its own on its transfer device, or on each of
    /// them, which a transfer over signals ends on.
    pub senses_load: bool,
    /// The slots of its payload deck; none on a robot that carries one payload.
    pub slots: Vec<NamedSlot>,
    /// Which ports it can drive into, and how.
    pub docking: DockingModel,
    /// The tightest radius it turns at when it cannot turn on the spot; its
    /// paths' corners are rounded off to it. `None` for a robot that turns on
    /// the spot. See [`probe_robot::corners`].
    pub corner_radius: Option<f64>,
    /// What its hardware can do at all, as its runtime starts with it. Announced
    /// for the fleet to show; the fleet never limits the robot by it. See ADR-099.
    pub hardware: AnnouncedLimits,
}

/// What the robot senses for one state frame.
#[derive(Debug, Clone, Copy)]
pub struct Observed<'a> {
    pub pose: Pose,
    /// How fast the robot moves as its odometry measures it, in its own frame.
    pub velocity: RobotVelocity,
    pub duty: DutySample,
    pub alarms: &'a ActiveAlarms,
    /// The robot's own load sensor, or `None` when it has none.
    pub load: Option<bool>,
    /// What the sensor of each named slot reads; none on a robot whose one slot has
    /// no name.
    pub slot_loads: &'a [(String, probe_robot::Load)],
    /// The local offset from UTC now, in s, as the operating system's time zone
    /// gives it: it moves with daylight saving and with the time zone set.
    pub utc_offset_s: i32,
    /// What the robot checks of itself, devices and alarms named.
    pub self_check: Option<&'a probe_fleet_interface::self_check::SelfCheck>,
    /// The limits the robot drives by, each axis with what set it; `None` where
    /// nothing limits it but its own control.
    pub drive: Option<&'a probe_fleet_interface::DriveLimitsReport>,
    /// How far past where its body front comes to rest, at most, its forward
    /// fields reach while it slows to stand at the hardest it slows empty, m;
    /// `None` without field sets.
    pub field_stand_reach_m: Option<f64>,
    /// The number of the newest row of the lifetime counters' report chain; `None`
    /// while there is none, or the robot keeps no counters.
    pub counters_revision: Option<u64>,
    /// The params of the raised alarms, set off the real-time path; `None` reports
    /// every alarm without any.
    pub alarm_params: Option<&'a crate::alarm_params::AlarmParams>,
    /// The robot's wireless link as last read; `None` when nothing reads it.
    pub link: Option<&'a pb::LinkReport>,
    /// The robot took a system reset and its process is ending for it.
    pub ending_for_system_reset: bool,
}

/// What the robot is to do to itself on the fleet's word.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RobotOrder {
    /// Stop the task's work and drop its path.
    CancelTask,
    /// Raise the robot's own emergency stop, which a person releases at the
    /// robot (ADR-079).
    EmergencyStop,
    /// Let go of the emergency stop software asked for and hold still. See ADR-088.
    ReleaseStop,
    /// Hold still on the fleet's pause, or go on.
    Hold(bool),
    /// Watch its legs with these limits, as the fleet set them from its model.
    SetDeviation(Option<DeviationLimits>),
    /// Warn before a start as the model says now.
    SetStartWarning(probe_robot::StartWarningConfig),
    /// Tell of a block by the protective field as a danger once it lasts this long, ms.
    SetBlockedDanger(u32),
    /// Take a press of the reset button this long, ms, for a system reset.
    SetLongPress(u64),
    /// Drive the first `count` waypoints of the piece the runtime knows by `path`.
    /// See ADR-103.
    Release { path: Uuid, count: usize },
    /// Drive the fleet task taken as the `take`-th at most `cap_mmps` mm/s, or
    /// with no cap where it is `None`. See ADR-103.
    SpeedCap { take: u64, cap_mmps: Option<u32> },
    /// Look for itself around the place a person gave: the robot does not know its
    /// own. See ADR-011.
    SetPose(Pose),
}

/// How the robot stands as an interrupt reaches it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stance {
    pub pose: Pose,
    /// The robot knows its pose.
    pub localized: bool,
    /// Something moves it, its own drives or a person.
    pub moving: bool,
    /// What keeps it stopped beside a stop software asked for.
    pub stopped_by: Option<StopCause>,
}

/// How far from its own pose a robot that knows it still takes a place a person gives.
/// Pointing at a robot on a map misses by about the robot's length; farther off, the
/// person and the robot mean two different places.
pub(crate) const POSE_TAKEN_M: f64 = 1.0;
pub(crate) const POSE_TAKEN_RAD: f64 = std::f64::consts::FRAC_PI_4;

/// Why the robot will not carry an interrupt out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NotTaken {
    pub reason: String,
    /// How far off a place too far from the robot's is: mm and mrad.
    pub off: Option<(u32, u32)>,
}

impl From<String> for NotTaken {
    fn from(reason: String) -> Self {
        Self { reason, off: None }
    }
}

impl From<&str> for NotTaken {
    fn from(reason: &str) -> Self {
        reason.to_owned().into()
    }
}

/// The answer to the interrupt `request_id`: refused for `refused`, or taken.
#[must_use]
pub fn interrupt_ack(request_id: String, refused: Option<NotTaken>) -> pb::InterruptAck {
    let accepted = refused.is_none();
    let NotTaken { reason, off } = refused.unwrap_or_default();
    pb::InterruptAck {
        request_id,
        accepted,
        reason,
        pose_off_mm: off.map(|(mm, _)| mm),
        pose_off_mrad: off.map(|(_, mrad)| mrad),
    }
}

/// What a message from the fleet asks the robot to do now.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Orders {
    /// Carried out in order.
    pub robot: Vec<RobotOrder>,
    /// The task the robot ended, to report after the state that no longer names
    /// it.
    pub ended: Option<pb::TaskFailed>,
    /// The answer to the fleet's question about the route the robot holds, to
    /// publish on the event topic after the state. Boxed so the rare answer does
    /// not widen every order. See ADR-113.
    pub report: Option<Box<pb::RouteReport>>,
    /// Layout bundles to fetch and hand to [`Link::receive_layout`].
    pub fetch: Vec<BundleNotice>,
    /// Settings the fleet set on the robot from its model, when they changed:
    /// for the robot's runtime to watch its drives by. Boxed as `report` is.
    pub settings: Option<Box<RobotSettings>>,
}

/// What became of a handover the fleet sent.
#[derive(Debug, Clone, PartialEq)]
pub enum Handover {
    /// The handover of this boot, now taken, and what it asks of the robot.
    Taken(Orders),
    /// One for another boot of the robot: an old one, left.
    OtherBoot,
    /// One the robot cannot read, left.
    Unreadable(String),
}

/// One take of a task: the task, and the take's number. A task taken again (the
/// fleet offers it once more after a cancel) is a new take, and only the take
/// the robot is on may end it: an earlier take's late ending is not this one's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Run {
    pub task: Uuid,
    number: u64,
}

impl Run {
    /// A take of `task` yet to be numbered.
    const fn untaken(task: Uuid) -> Self {
        Self { task, number: 0 }
    }
}

/// A task the robot took up.
#[derive(Debug, Clone, PartialEq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "staying on the charger, undocking, joining a link and rejoining are \
    separate facts read by separate steps of carrying the task out; undocking and \
    joining hold together"
)]
pub struct Job {
    pub task_id: Uuid,
    /// This take of it.
    pub run: Run,
    /// The id the runtime knows this take's path by: new for every take, so a
    /// path an earlier take left behind cannot speak for this one.
    pub path_id: Uuid,
    /// The path to drive first, read on the layout switched on; empty when the
    /// robot stands where the task starts.
    pub path: Vec<Waypoint>,
    /// The handshake to run at the end of the path: a pick or a drop.
    pub equipment: Option<EquipmentStep>,
    /// How the robot drives its legs, as the job was judged by: every path of it is
    /// driven by the same.
    pub tuning: probe_robot::LegTuning,
    /// How far it may stray from them, which goes with how it drives them.
    pub deviation: Option<DeviationLimits>,
    /// The dock the handshake works the port through, as the layout draws it;
    /// `None` without a handshake.
    pub dock: Option<Dock>,
    /// What the fleet says is aboard as the robot takes the task.
    pub told: LoadAboard,
    /// What a pick is to read of the payload it takes on; `None` for nothing.
    pub scan: Option<ScanRequest>,
    /// The node the path leaves by a link out of it, when it has one.
    pub leaves: Option<String>,
    /// The fleet keeps the robot docked once its work ends.
    pub stays: bool,
    /// The path starts on a dock's contact node: its first leg is the link out,
    /// driven as an undocking is. See ADR-095.
    pub undocks: bool,
    /// The path starts on its route's first link, the robot standing on it: its
    /// first leg is that link, driven on from where the robot stands and turning
    /// nowhere on it.
    pub joins: bool,
    /// For each waypoint of the path, the index in the task's route of the node it
    /// stands for: one on out of a dock or along the link the robot stands on, and
    /// the node after a corner for the end of its rounding.
    pub route_of: Vec<u32>,
    /// The doors on the route, in route order: the path ends at the node before
    /// the first, and each door carries the route on from it.
    pub doors: Vec<DoorLeg>,
    /// The route index the dispatch released the robot up to; `None` = the whole
    /// route. See ADR-103.
    pub released: Option<u32>,
    /// The route index of the route's last node: the contact node of a dock the
    /// route ends in.
    pub last_node: u32,
    /// The task is a rejoin: its path, if any, is the one leg from where the robot
    /// stood off the network onto the route's node, and the robot gives the start
    /// warning before it, however briefly it stood. See ADR-107.
    pub rejoin: bool,
}

impl Job {
    /// Whether the robot sets off on it: work at the dock it stands in, or at the node it
    /// has reached, has nothing to drive.
    #[must_use]
    pub fn drives(&self) -> bool {
        !self.path.is_empty() || !self.doors.is_empty()
    }
}

/// A door on a task's route and the route on from it. See ADR-102.
#[derive(Debug, Clone, PartialEq)]
pub struct DoorLeg {
    /// The route indices of the node before the door and the node past it. The
    /// robot begins the door's stages only once the route is released up to the
    /// node past it, and takes no release that ends between the two.
    pub before: u32,
    pub after: u32,
    pub door: DoorPass,
    /// The route through the door, from the node before it to the node past it.
    pub through: Vec<Waypoint>,
    /// [`Job::route_of`] for `through`.
    pub through_route_of: Vec<u32>,
    /// The route on from the node past the door to the node before the next door,
    /// or to the route's end; empty when the route ends past the door.
    pub then: Vec<Waypoint>,
    /// [`Job::route_of`] for `then`.
    pub then_route_of: Vec<u32>,
}

/// The robot's answer to a dispatch.
#[derive(Debug, Clone, PartialEq)]
pub enum Dispatch {
    /// A copy of a task the robot holds: accepted, nothing to take up.
    Held,
    /// Taken up.
    Take(Box<Job>),
    /// Refused, with why.
    Refuse(String),
}

/// The reason on the wire for a refusal of new work.
fn refusal_reason(refusal: Refusal) -> String {
    match refusal {
        Refusal::Initializing => INITIALIZING.to_owned(),
        Refusal::NotAutomatic(_) => NOT_AUTOMATIC.to_owned(),
        Refusal::Fault(RobotFaultState::EmergencyStop) => EMERGENCY_STOP.to_owned(),
        Refusal::Fault(_) => FAULT.to_owned(),
        Refusal::Busy(_) => BUSY.to_owned(),
        Refusal::Alarm(code) => alarm_refusal(code.name()),
    }
}

/// How far along the route of the take it is on the robot has got, for the state
/// frame's `route_next`.
///
/// The route's nodes are the path's waypoints, one for one, but for a path that
/// leaves a dock, which starts past its first node (the contact node the robot
/// stands on), and one that stops short of a dock, whose last node the handshake's
/// docking drives in to. The runtime says which waypoint of the path it drives to;
/// past the path, the link marks the path driven and the handshake marks the
/// robot docked.
#[derive(Debug)]
struct RouteProgress {
    run: Run,
    /// The id the runtime knows the take's path by.
    path_id: Uuid,
    /// The route index of the node each waypoint of the path stands for
    /// ([`Job::route_of`]).
    route_of: Vec<u32>,
    /// The route index past the path's last waypoint.
    path_end: u32,
    /// The route's length.
    nodes: u32,
    /// The route index the robot has reached that the runtime may no longer say:
    /// the path's start until it is driven, its end once it is.
    reached: u32,
    /// Set by the handshake once the robot stands docked on the route's last
    /// node.
    docked: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// The fleet's cancel went to the runtime for the piece the robot drove then.
    called_off: bool,
}

impl RouteProgress {
    /// The route index of the node the robot drives to next, with the runtime's
    /// path progress `path` ([`DutySample::path`]).
    fn next(&self, path: Option<(Uuid, usize)>) -> u32 {
        if self.docked.load(std::sync::atomic::Ordering::Acquire) {
            return self.nodes;
        }
        let driving = path
            .filter(|&(id, _)| id == self.path_id)
            .map_or(0, |(_, leg)| {
                self.route_of.get(leg).copied().unwrap_or(self.path_end)
            });
        driving.max(self.reached).min(self.nodes)
    }
}

/// How far along a take's route the fleet lets the robot drive. See ADR-103.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Released {
    /// The route index of the last node released: the robot stands on it until
    /// more is released.
    until: u32,
    /// The release's number within the try; 0 for what the dispatch released.
    revision: u32,
}

/// The fleet's flow cap the robot holds for the task it is on. See ADR-103.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct HeldCap {
    /// The cap's number within the try, counted apart from the releases'.
    revision: u32,
    /// mm/s; `None` = that revision lifted the cap.
    speed_mmps: Option<u32>,
}

/// A way a simulated robot fails the fleet's flow cap, put on it as a cause so a
/// drill sees the fleet's alarm for a cap not heeded. A real robot is never given
/// one: nothing outside a simulation's cause board sets it. See ADR-101.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapFault {
    /// The robot echoes each cap it takes but drives on at its own speed.
    Echoed,
    /// The robot neither echoes a cap nor slows for it, as if it never came.
    Silent,
}

/// The handle a simulation puts a [`CapFault`] on a robot's link through. It acts
/// from the next cap the robot takes: one already taken stands as taken.
#[derive(Debug, Clone, Default)]
pub struct CapFaultHandle(std::sync::Arc<std::sync::atomic::AtomicU8>);

impl CapFaultHandle {
    /// Puts `fault` on, or takes it off where it is `None`.
    pub fn set(&self, fault: Option<CapFault>) {
        let code = match fault {
            None => 0,
            Some(CapFault::Echoed) => 1,
            Some(CapFault::Silent) => 2,
        };
        self.0.store(code, std::sync::atomic::Ordering::Release);
    }

    /// The fault on now, `None` for none.
    #[must_use]
    pub fn get(&self) -> Option<CapFault> {
        match self.0.load(std::sync::atomic::Ordering::Acquire) {
            1 => Some(CapFault::Echoed),
            2 => Some(CapFault::Silent),
            _ => None,
        }
    }
}

/// How many waypoints of a piece, whose waypoints stand for the route's nodes
/// `route_of` ([`Job::route_of`]), lie within a release up to the route's node
/// `until`. The waypoints run in route order, and a corner's rounding starts short
/// of its node, so a release that ends on a rounded corner stands the robot where
/// the rounding starts, short of the node.
fn released_count(route_of: &[u32], until: u32) -> usize {
    route_of.iter().take_while(|&&node| node <= until).count()
}

/// Why the robot takes no release that ends between two nodes: it stands on
/// nodes and does not announce a stop on a link.
const BEYOND_REFUSED: &str = "released_beyond_mm: this robot stops on nodes, not between them";

/// Why the robot takes no release up to the route index `until` on a route of
/// `nodes` nodes whose doors span the route indices `spans` (node before, node
/// past): one past the route's end, or one that ends inside a door's pass, where
/// the door would close on the robot standing in it. The fleet never sends one;
/// the robot does not rely on that.
fn release_refused(until: u32, nodes: usize, spans: &[(u32, u32)]) -> Option<String> {
    if usize::try_from(until).map_or(true, |until| until >= nodes) {
        return Some(format!(
            "released_until: {until} is past the route's last node"
        ));
    }
    spans
        .iter()
        .any(|&(before, after)| before < until && until < after)
        .then(|| format!("released_until: {until} ends inside a door's pass"))
}

/// Refuses a dispatch whose first release the robot cannot drive by: one that
/// holds it behind the link it stands on, or one [`release_refused`] refuses on
/// its route through `doors` (each with its node before and node past).
fn check_dispatch_release(
    msg: &pb::DispatchRequest,
    doors: &[(DoorPass, usize, usize)],
) -> Result<(), String> {
    if msg.released_beyond_mm > 0 {
        return Err(BEYOND_REFUSED.to_owned());
    }
    let Some(until) = msg.released_until else {
        return Ok(());
    };
    if msg.starts_on_link && until == 0 {
        return Err("released_until: 0 holds the robot behind the link it stands on".to_owned());
    }
    let spans: Vec<(u32, u32)> = doors
        .iter()
        .map(|&(_, before, after)| {
            (
                u32::try_from(before).unwrap_or(u32::MAX),
                u32::try_from(after).unwrap_or(u32::MAX),
            )
        })
        .collect();
    release_refused(until, msg.route.len(), &spans).map_or(Ok(()), Err)
}

/// The robot's live execution frontier (ADR-051): the task and mission it is on
/// and the tasks of that mission it finished. Empty strings when idle, as the
/// wire carries them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Frontier {
    task: String,
    mission: String,
    completed: Vec<String>,
}

impl Frontier {
    fn holds(&self, task: &str, mission: &str) -> bool {
        !task.is_empty()
            && self.mission == mission
            && (self.task == task || self.completed.iter().any(|t| t == task))
    }

    /// Takes up `task` of `mission`: a new mission starts its finished list over.
    fn take(&mut self, task: String, mission: String) {
        if self.mission != mission {
            self.completed.clear();
        }
        self.task = task;
        self.mission = mission;
    }
}

/// The route of the dispatch the robot took, as the fleet sent it: what the
/// robot says it holds in every state frame and, with the nodes, when the fleet
/// asks. The hash is the port's [`route_hash`], never one of the robot's own, so
/// the robot and the fleet name the same route alike. See ADR-113.
#[derive(Debug, Clone)]
struct TakenRoute {
    /// The task the route came with.
    task: String,
    route: pb::HeldRoute,
    /// The route's node ids in order.
    nodes: Vec<String>,
}

impl TakenRoute {
    fn of(msg: &pb::DispatchRequest) -> Self {
        Self {
            task: msg.task_id.clone(),
            route: pb::HeldRoute {
                attempt: msg.attempt,
                hash: hash_of(msg),
                layout: msg.layout.clone(),
                starts_on_link: msg.starts_on_link,
                rejoin: msg.rejoin,
            },
            nodes: msg.route.clone(),
        }
    }
}

/// The port's [`route_hash`] of the route `msg` dispatches. A layout reference
/// that names nothing counts as none, as the fleet reads it.
fn hash_of(msg: &pb::DispatchRequest) -> String {
    let layout = msg.layout.as_ref().and_then(layout_from_pb);
    route_hash(layout.as_ref(), msg.starts_on_link, msg.rejoin, &msg.route)
}

/// The robot's side of the conversation with its fleet. See the module
/// documentation.
#[derive(Debug)]
pub struct Link {
    identity: Identity,
    boot: Boot,
    table: Box<AlarmTable>,
    /// The boot of the last handover taken.
    handover_boot: Option<String>,
    /// The fleet run of the last handover taken.
    handover_epoch: Option<String>,
    /// The link dropped off its broker since the last handover taken: the next
    /// one is the fleet's word on all that changed meanwhile, its pause included.
    rejoined: bool,
    /// Why the fleet gives the robot no work, as reason codes, from the last
    /// handover of this boot; empty = ready. The fleet judges it on every frame but
    /// tells the robot only in a handover, so this is its word as of then.
    not_ready: Vec<String>,
    sync_order: SyncOrder,
    layouts: LayoutStore,
    /// The layout switched on as [`layout_switched`](Self::layout_switched) last
    /// told it.
    layout_told: Option<BundleRef>,
    /// The fleet's layout notices by the bundle they name, to fetch from.
    notices: Vec<BundleNotice>,
    /// The hash of the layout update last applied.
    layout_hash: Option<String>,
    /// What the fleet set on this robot from its model.
    settings: settings::HeldSettings,
    /// The hashes of the bundles being fetched.
    fetching: Vec<String>,
    frontier: Frontier,
    /// The attempt of the dispatch the robot is on.
    attempt: u32,
    /// The number of the last take.
    takes: u64,
    /// The take whose handshake with equipment is under way, or done and waiting for the
    /// payload it took on to be read.
    handshake: Option<Run>,
    /// Set to stop the charge that handshake runs: the fleet's cancel of a charge
    /// winds it down instead of being refused.
    charge_stop: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    /// What it knows of the load in each of its slots: at least the one of a robot that
    /// carries one payload.
    aboard: Vec<Aboard>,
    /// How far the robot may stray from its legs: as the fleet set it, or as before for
    /// as long as the departure angle set beside it waits and the one in force is wider.
    deviation: Option<DeviationLimits>,
    /// The alarms raised as the robot looked last. See
    /// [`sense_alarms`](Self::sense_alarms).
    raised: ActiveAlarms,
    /// What the robot's loops are to judge it by, as its model says now; `None` for a
    /// robot without a model file, and until the settings say anything.
    judged: Option<Box<JudgedBy>>,
    /// Where the robot stood when work was last offered. See
    /// [`sense_pose`](Self::sense_pose).
    pose: Option<Pose>,
    /// Why the robot may not drive out of the dock it stands in, as work was last offered.
    /// See [`sense_dock`](Self::sense_dock).
    stays: Option<StaysInDock>,
    /// The transfer device moved as work was last offered. See
    /// [`sense_device`](Self::sense_device).
    device_moves: bool,
    /// See [`sense_left_docked`](Self::sense_left_docked).
    left_docked: bool,
    /// How far along the route of the last take the robot has got.
    progress: Option<RouteProgress>,
    /// The route of the last dispatch taken; the robot holds it only while it is
    /// on that dispatch's task ([`Self::held_route`]).
    route: Option<TakenRoute>,
    /// The take passing a door now, and what the fleet's cancel sets to call the
    /// pass off.
    door: Option<(Run, std::sync::Arc<std::sync::atomic::AtomicBool>)>,
    /// Doors left open behind the robot that no state frame has carried yet.
    left_open: Vec<DoorLeftOpen>,
    /// System resets the robot refused that no state frame has carried yet. Not
    /// kept across a restart: the next boot numbers its own from 1.
    reset_refusals: Vec<SystemResetRefusal>,
    /// How many system resets this boot refused, which numbers the next.
    resets_refused: u32,
    /// How far along the route of the take it is on the fleet lets the robot drive;
    /// `None` = the whole route, as a fleet that does not release sends it.
    released: Option<Released>,
    /// The fleet's flow cap last taken for the task the robot is on; `None` until
    /// one comes. A new task starts with none.
    speed_cap: Option<HeldCap>,
    /// The take whose next drive waits as a person moved the robot from where the
    /// last one left it; see [`Self::moved_away`].
    away: Option<Run>,
    /// How a simulation has the robot fail the fleet's flow cap; empty on a real
    /// robot.
    cap_fault: CapFaultHandle,
    /// The route indices of the node before and the node past each door on the
    /// route of the take it is on: no release may end between them.
    door_spans: Vec<(u32, u32)>,
    /// The last task the robot ended without completing it, which every state
    /// frame carries until the robot takes its next dispatch: the event of that
    /// ending is lost if the link was already down as it went out.
    last_failure: Option<pb::TaskFailed>,
    /// The robot's last reading of a payload's identifier, which every state frame
    /// carries until the robot takes its next dispatch. See ADR-115.
    last_scan: Option<pb::ScanReport>,
}

impl Link {
    /// The link of `identity` for this `boot`, grading alarms by `table`.
    #[must_use]
    pub fn new(identity: Identity, boot: Boot, table: AlarmTable) -> Self {
        let named = identity.slots.iter().map(|slot| Aboard {
            slot: Some(slot.name.clone()),
            ..Aboard::default()
        });
        let mut aboard: Vec<Aboard> = named.collect();
        if aboard.is_empty() {
            aboard.push(Aboard::default());
        }
        Self {
            aboard,
            identity,
            boot,
            table: Box::new(table),
            handover_boot: None,
            handover_epoch: None,
            rejoined: false,
            not_ready: Vec::new(),
            sync_order: SyncOrder::default(),
            layouts: LayoutStore::new(),
            layout_told: None,
            notices: Vec::new(),
            layout_hash: None,
            settings: settings::HeldSettings::default(),
            fetching: Vec::new(),
            frontier: Frontier::default(),
            attempt: 0,
            takes: 0,
            handshake: None,
            charge_stop: None,
            deviation: None,
            raised: ActiveAlarms::NONE,
            judged: None,
            pose: None,
            stays: None,
            device_moves: false,
            left_docked: false,
            progress: None,
            route: None,
            door: None,
            left_open: Vec::new(),
            reset_refusals: Vec::new(),
            resets_refused: 0,
            released: None,
            speed_cap: None,
            away: None,
            cap_fault: CapFaultHandle::default(),
            door_spans: Vec::new(),
            last_failure: None,
            last_scan: None,
        }
    }

    #[must_use]
    pub fn robot_id(&self) -> Uuid {
        self.identity.robot_id
    }

    /// What the fleet set on this robot from its model, if it set any, without what
    /// the robot refused of it.
    #[must_use]
    pub const fn settings(&self) -> Option<&RobotSettings> {
        self.settings.settings()
    }

    /// Runs by `model`, laying what the fleet sets from now on over it: how it docks
    /// follows it, and what it checks after a charge.
    #[must_use]
    pub fn with_model(mut self, model: ModelInForce) -> Self {
        self.settings.run_by(model);
        self
    }

    /// What of the fleet's settings must outlive the program; `None` before any were
    /// set. See [`kept_settings`](crate::kept_settings).
    #[must_use]
    pub fn kept_settings(&self) -> Option<KeptSettings> {
        self.settings.kept(self.carries(), self.deviation)
    }

    /// Takes back the settings an earlier run kept, before the link starts. What the
    /// runtime is to run by of them is the caller's to hand it.
    ///
    /// A payload aboard then is aboard still, for all the robot knows until its sensor or
    /// its fleet tells: it goes on docking as it took that in.
    pub fn restore_settings(&mut self, kept: &KeptSettings) {
        for aboard in &mut self.aboard {
            aboard.laden = kept.laden;
        }
        self.deviation = self.settings.take_back(kept);
        self.dock_by_model();
        self.watch_deviation();
    }

    /// How far the robot may stray from its legs, as it goes by now.
    pub(crate) const fn deviation(&self) -> Option<DeviationLimits> {
        self.deviation
    }

    /// What the robot checks of itself after a charge, as its model says now; `None`
    /// for nothing.
    pub(crate) fn behavior_check(&self) -> Option<&probe_runtime::BehaviorCheckSection> {
        self.settings.model()?.model().behavior_check.as_ref()
    }

    /// Whether the robot runs by a model file the fleet's settings can be laid over.
    pub(crate) const fn takes_model_settings(&self) -> bool {
        self.settings.model().is_some()
    }

    /// Docks and is judged as the model says now, by the values that wait for the robot
    /// to stand with no work too once it does.
    fn dock_by_model(&mut self) {
        if !self.works() {
            self.settings.stand(self.carries(), &self.raised);
        }
        let Some(model) = self.settings.model() else {
            return;
        };
        let model = model.model();
        if let Ok(by) = model.judged_by() {
            *self.table = by.alarm_table;
            self.judged = Some(Box::new(by));
        }
        let docking = &mut self.identity.docking;
        docking.tolerance = model.dock_tolerance().ok().flatten();
        docking.fork = model.fork().ok().flatten().as_ref().map(Fork::from);
        // Each was checked as the file was read or the setting taken.
        if let Ok(sides) = model.transfer_sides() {
            docking.sides = sides;
        }
        if let Ok(sides) = model.charge_sides() {
            docking.charge_sides = sides;
        }
        if let Ok(tuning) = model.leg_tuning() {
            docking.tuning = tuning;
        }
        self.watch_deviation();
    }

    /// Goes by the deviation limits set, unless the robot still departs by a wider angle
    /// than they allow and is to depart by one they do: it would stop for turning as it
    /// was told to.
    fn watch_deviation(&mut self) {
        let set = self.settings.settings().and_then(|held| held.deviation);
        if !self.settings.departure_waits(set) {
            self.deviation = set;
        }
    }

    /// How the robot drives, as it announces it: another once its model's faces or its
    /// departure angle change, which the fleet assigns its docks by.
    pub(crate) fn announced_drive(&self) -> Option<pb::AnnouncedDrive> {
        self.announcement(0).drive
    }

    /// Takes the settings `sent` under `hash` and adds to `orders` what the robot is to
    /// run by now, where that changed. What the fleet leaves open or takes back is the
    /// model file's again; the file has no deviation limits, so without the fleet's the
    /// robot watches none.
    fn take_settings(&mut self, sent: &pb::RobotSettings, hash: &str, orders: &mut Orders) {
        let before = self.settings.settings().cloned().unwrap_or_default();
        let watched = self.deviation;
        let Some(settings) = self.settings.take(sent, hash) else {
            return;
        };
        if settings.model != before.model
            && let Some(model) = self.settings.model()
        {
            let model = model.model();
            // Both were checked as the file was read, and a setting is in their range.
            orders.robot.extend(
                [
                    model.start_warning().ok().map(RobotOrder::SetStartWarning),
                    model.long_press_ms().ok().map(RobotOrder::SetLongPress),
                    Some(RobotOrder::SetBlockedDanger(model.blocked_danger_ms())),
                ]
                .into_iter()
                .flatten(),
            );
            self.dock_by_model();
        } else if settings.deck != before.deck {
            self.dock_by_model();
        }
        self.watch_deviation();
        if self.deviation != watched {
            orders.robot.push(RobotOrder::SetDeviation(self.deviation));
        }
        orders.settings = Some(Box::new(settings));
    }

    /// What the robot makes of the settings the fleet handed it: the values it runs by,
    /// those it refused and those that wait.
    #[must_use]
    pub fn settings_report(&self) -> pb::RobotSettingsReport {
        settings_report_to_pb(
            self.identity.robot_id,
            &self.settings.report(self.boot.id.to_string()),
        )
    }

    /// The task the robot is on, if any.
    #[must_use]
    pub fn executing(&self) -> Option<Uuid> {
        Uuid::parse_str(&self.frontier.task).ok()
    }

    /// The route the robot holds: that of the dispatch it took, while it is on
    /// that dispatch's task. A task over, or one a restart left, holds none.
    fn held_route(&self) -> Option<&TakenRoute> {
        self.route
            .as_ref()
            .filter(|taken| !self.frontier.task.is_empty() && taken.task == self.frontier.task)
    }

    /// What of the robot's report on its work must outlive the program: the mission
    /// it is on, the tasks of it it finished and the last task it ended without
    /// completing it. Not the task it is on: a start after a stop does not take it
    /// up again. See [`kept_frontier`](crate::kept_frontier).
    #[must_use]
    pub fn kept(&self) -> pb::RobotState {
        pb::RobotState {
            executing_mission: self.frontier.mission.clone(),
            completed_tasks: self.frontier.completed.clone(),
            last_failure: self.last_failure.clone(),
            last_scan: self.last_scan.clone(),
            ..pb::RobotState::default()
        }
    }

    /// Takes back what an earlier run [`kept`](Self::kept), before the link starts:
    /// the state frames report it again, and a late copy of the dispatch of a task
    /// it lists as finished is answered rather than taken.
    pub fn restore(&mut self, kept: &pb::RobotState) {
        self.frontier = Frontier {
            task: String::new(),
            mission: kept.executing_mission.clone(),
            completed: kept.completed_tasks.clone(),
        };
        self.last_failure.clone_from(&kept.last_failure);
        self.last_scan.clone_from(&kept.last_scan);
    }

    /// The handle a simulation puts a [`CapFault`] on this robot through.
    #[must_use]
    pub fn cap_fault(&self) -> CapFaultHandle {
        self.cap_fault.clone()
    }

    /// This boot, announced at `wall_ms` (Unix ms, UTC).
    #[must_use]
    pub fn announcement(&self, wall_ms: i64) -> pb::RobotAnnounce {
        announce_to_pb(&RobotAnnounce {
            unsaid: Vec::new(),
            robot_id: self.identity.robot_id,
            boot_id: self.boot.id.to_string(),
            software_version: env!("CARGO_PKG_VERSION").to_owned(),
            contract_version: CONTRACT_VERSION,
            model: self.identity.model.clone(),
            capabilities: self.identity.capabilities.clone(),
            load_types: None,
            announced_at_ms: wall_ms,
            drive: self.identity.docking.announced(),
            hardware: Some(self.identity.hardware),
            // What the software answers for depends on what the process keeps,
            // which the link does not hold: the seat that announces adds it.
            software_features: Vec::new(),
            counters_chain_id: String::new(),
            host_id: String::new(),
            slots: (self.identity.slots.iter())
                .map(|slot| slot.name.clone())
                .collect(),
        })
    }

    /// The state frame for what the robot senses, at `wall_ms` (Unix ms, UTC).
    #[must_use]
    pub fn state(&self, seen: &Observed<'_>, wall_ms: i64) -> pb::RobotState {
        pb::RobotState {
            doors_left_open: doors_left_open_to_pb(&self.left_open),
            // The robot stops on nodes only, so it holds no distance past one.
            release: self
                .released
                .filter(|_| self.progress.as_ref().is_some_and(|p| self.on(p.run)))
                .map(|released| pb::ReleaseHeld {
                    revision: released.revision,
                    until: released.until,
                    beyond_mm: 0,
                }),
            robot_id: self.identity.robot_id.to_string(),
            x: seen.pose.x,
            y: seen.pose.y,
            theta: seen.pose.theta,
            executing_task: self.frontier.task.clone(),
            executing_mission: self.frontier.mission.clone(),
            completed_tasks: self.frontier.completed.clone(),
            alarms: seen
                .alarms
                .iter()
                .map(|code| self.alarm(seen.alarms, code, seen.alarm_params))
                .collect(),
            paused: seen.duty.held,
            load: load_to_pb(seen.load).into(),
            slot_loads: slot_loads_to_pb(seen.slot_loads),
            boot_id: self.boot.id.to_string(),
            handover_boot_id: self.handover_boot.clone().unwrap_or_default(),
            wall_clock_ms: Some(wall_ms),
            utc_offset_s: Some(seen.utc_offset_s),
            mode: mode_to_pb(seen.duty.mode).into(),
            battery: seen.duty.battery.map(f64::from),
            localized: Some(seen.duty.localized),
            layout_active: Some(slot(self.layouts.active())),
            layout_ready: Some(slot(self.layouts.ready())),
            run_state: self.run_state(seen.duty.run).into(),
            robot_settings_hash: Some(self.settings.hash().to_owned()),
            self_check: seen.self_check.map(self_check_to_pb),
            route_next: self
                .progress
                .as_ref()
                .filter(|p| p.nodes > 0 && self.on(p.run))
                .map(|p| p.next(seen.duty.path)),
            velocity: Some(pb::Velocity {
                vx: seen.velocity.vx,
                vy: seen.velocity.vy,
                omega: seen.velocity.omega,
            }),
            drive_limits: seen.drive.map(drive_limits_to_pb),
            field_stand_reach_mm: seen.field_stand_reach_m.and_then(reach_mm),
            counters_revision: seen.counters_revision,
            last_failure: self.last_failure.clone(),
            link: seen.link.cloned(),
            system_reset_refusals: system_reset_refusals_to_pb(&self.reset_refusals),
            ending_for_system_reset: seen.ending_for_system_reset,
            speed_cap: self
                .speed_cap
                .filter(|_| !self.frontier.task.is_empty())
                .filter(|_| self.cap_fault.get() != Some(CapFault::Silent))
                .map(|held| pb::SpeedCapHeld {
                    revision: held.revision,
                    speed_mmps: held.speed_mmps,
                }),
            // Not said yet: the link offset and the map are kept by their own
            // tasks (ADR-113).
            route_offset_mm: None,
            held_route: Some(pb::HeldRouteReport {
                route: self.held_route().map(|taken| taken.route.clone()),
            }),
            map_id: None,
            z: None,
            last_scan: self.last_scan.clone(),
            // At a dock or a door the robot's own work decides, not a new route. And no
            // route starts where the robot does not know it is, or while a person has it.
            awaits_route: Some(
                !self.frontier.task.is_empty()
                    && seen.duty.localized
                    && seen.duty.mode.is_automatic()
                    && self.handshake.is_none()
                    && self.door.is_none()
                    && (seen.duty.awaits_route || self.away.is_some_and(|run| self.on(run))),
            ),
        }
    }

    /// What the robot is doing, as the fleet's run axis says it: the runtime's run
    /// state, except that between the drives of a task the runtime rests while the
    /// robot is still on the task — working at the port or the door during a
    /// handshake, and otherwise on its way.
    fn run_state(&self, run: RobotRunState) -> pb::RunState {
        match run {
            RobotRunState::Initializing => pb::RunState::Initializing,
            RobotRunState::Navigating | RobotRunState::Avoiding => pb::RunState::Navigating,
            RobotRunState::Working => pb::RunState::Working,
            RobotRunState::Idle if self.handshake.is_some() || self.door.is_some() => {
                pb::RunState::Working
            }
            RobotRunState::Idle if !self.frontier.task.is_empty() => pb::RunState::Navigating,
            _ => pb::RunState::Idle,
        }
    }

    /// Why the fleet gives the robot no work, as the last handover of this boot
    /// said; empty = ready, or no handover yet.
    #[must_use]
    pub fn not_ready(&self) -> &[String] {
        &self.not_ready
    }

    /// The link dropped off its broker: the next handover is taken whole. See
    /// [`Self::take_init`].
    pub fn connection_lost(&mut self) {
        self.rejoined = true;
    }

    /// Takes the fleet's handover when it is for this boot: the fleet's emergency
    /// stop, its hold, its word on the task the robot holds, and its layouts.
    ///
    /// Another copy of the handover already taken, from the same fleet run and on
    /// the same connection, does not set the hold again: from that handover on,
    /// only the fleet's pause and resume move it, and a late copy would undo the
    /// pause sent after it. The first handover after the link dropped sets it
    /// whatever run it is from: a pause or resume sent while the robot was off its
    /// broker was lost, and a hold verdict on a task the fleet gave another robot
    /// meanwhile has no other way to the robot.
    pub fn take_init(&mut self, msg: &pb::InitRobot) -> Handover {
        let init = match init_from_pb(msg) {
            Ok(init) => init,
            Err(e) => return Handover::Unreadable(e),
        };
        if init.boot_id != self.boot.id.to_string() {
            return Handover::OtherBoot;
        }
        let current = self.sync_order.take_init(&init);
        let again = !std::mem::take(&mut self.rejoined)
            && self.handover_epoch.as_deref() == Some(init.fleet_epoch.as_str());
        self.handover_boot = Some(init.boot_id.clone());
        self.handover_epoch = Some(init.fleet_epoch.clone());
        self.not_ready.clone_from(&init.not_ready);
        let mut orders = Orders::default();
        if init.emergency_stop {
            orders.robot.push(RobotOrder::EmergencyStop);
            orders.ended = self.abandon(EMERGENCY_STOP);
        }
        let verdict = init
            .reclaim
            .iter()
            .find(|v| v.task_id.to_string() == self.frontier.task)
            .map(|v| v.action);
        // A pick or drop under way ends on its own; the verdict is left to it.
        if verdict == Some(ReclaimAction::Cancel) && orders.ended.is_none() {
            let _ = self.cancel_held(&mut orders);
        }
        if !again {
            // On a hold verdict a person decides: the robot stands, its task kept.
            let held = init.paused || verdict == Some(ReclaimAction::Hold);
            orders.robot.push(RobotOrder::Hold(held));
        }
        // A handover behind the update applied would bring its layouts back.
        if current.layout {
            // What the handover carries replaces the scope an update set.
            self.layout_hash = None;
            orders.fetch = self.notice(init.layout_current, init.layout_next);
        }
        // A handover that leaves the settings open sets nothing.
        if current.robot_settings
            && let Some(sent) = &msg.robot_settings
        {
            self.take_settings(sent, &msg.robot_settings_hash, &mut orders);
        }
        Handover::Taken(orders)
    }

    /// Takes the fleet's update when it is to be applied; one the robot cannot
    /// read, one before this boot's handover, from another fleet run, or not
    /// above the generation held is left (`None`).
    pub fn take_sync(&mut self, msg: &pb::SyncRobot) -> Option<Orders> {
        let sync = sync_from_pb(msg).ok()?;
        if !self.sync_order.take(&sync) {
            return None;
        }
        let mut orders = Orders::default();
        match sync.scope {
            SyncScope::Layout { current, next } => {
                if self.layout_hash.as_deref() != Some(sync.hash.as_str()) {
                    self.layout_hash = Some(sync.hash);
                    orders.fetch = self.notice(current, next);
                }
            }
            SyncScope::RobotSettings { .. } => {
                if let Some(pb::sync_robot::Scope::RobotSettings(sent)) = &msg.scope {
                    self.take_settings(sent, &msg.hash, &mut orders);
                }
            }
        }
        Some(orders)
    }

    /// Checks the bytes fetched for `notice` and keeps them, then switches the
    /// fleet's layout on if the robot holds no task. Returns whether the layout
    /// switched on changed.
    ///
    /// # Errors
    /// Why the bytes were not kept; the robot fetches them again.
    pub fn receive_layout(&mut self, notice: &BundleNotice, bytes: &[u8]) -> Result<bool, String> {
        let bundle = Self::check_layout(notice, bytes)?;
        Ok(self.keep_layout(notice, bundle))
    }

    /// The layout the bytes fetched for `notice` hold, checked as
    /// [`Self::receive_layout`] checks them, without the link: the link need not be
    /// held while a whole bundle is hashed and decoded.
    ///
    /// # Errors
    /// Why the bytes would not be kept; the robot fetches them again.
    pub fn check_layout(notice: &BundleNotice, bytes: &[u8]) -> Result<LayoutBundle, String> {
        LayoutStore::check(&bundle_ref(notice), bytes).map_err(|e| e.to_string())
    }

    /// Keeps `bundle`, checked by [`Self::check_layout`] for `notice`, then switches
    /// the fleet's layout on if the robot holds no task. Returns whether the layout
    /// switched on changed.
    pub fn keep_layout(&mut self, notice: &BundleNotice, bundle: LayoutBundle) -> bool {
        self.layouts.keep(&bundle_ref(notice), bundle);
        self.settle()
    }

    /// Whether to start fetching the bundle of `notice`: the notice names where,
    /// and no fetch of that bundle runs already.
    pub fn start_fetch(&mut self, notice: &BundleNotice) -> bool {
        if notice.url.is_empty() || self.fetching.contains(&notice.hash) {
            return false;
        }
        self.fetching.push(notice.hash.clone());
        true
    }

    /// The fleet's latest notice of `bundle` while the robot still wants it and
    /// the notice names where to fetch it: a fleet that took over names its own
    /// listener. `None` ends the fetch, and a later notice starts it again.
    pub fn fetch_next(&mut self, bundle: &BundleRef) -> Option<BundleNotice> {
        let next = self
            .notices
            .iter()
            .find(|n| bundle_ref(n) == *bundle && !n.url.is_empty())
            .filter(|_| self.layouts.wants(bundle))
            .cloned();
        if next.is_none() {
            self.fetching.retain(|hash| *hash != bundle.hash);
        }
        next
    }

    /// Switches the fleet's layout on once the robot holds no task, and runs by the
    /// model's values that waited for that. Returns whether the layout switched on
    /// changed.
    pub fn settle(&mut self) -> bool {
        if !self.works() {
            self.dock_by_model();
        }
        self.layouts.settle(self.works())
    }

    /// Whether the robot is at work: on a task, or still in a handshake or a door
    /// pass of one it left. An emergency stop ends the task at once, but its
    /// handshake holds the PIO module, the port or the door until it has wound
    /// down: new work would drive off under it, and a new layout switched on would
    /// read the nodes it works at anew.
    fn works(&self) -> bool {
        !self.frontier.task.is_empty() || self.handshake.is_some() || self.door.is_some()
    }

    /// Whether the robot carries a payload, or may.
    fn carries(&self) -> bool {
        self.aboard.iter().any(Aboard::carries)
    }

    /// The work the robot is at, for the host's last check before it takes the
    /// robot down: the task's id, empty for a handshake or a door pass still winding
    /// down after its task ended, `None` for none. See [`Self::works`].
    #[must_use]
    pub fn work(&self) -> Option<String> {
        self.works().then(|| self.frontier.task.clone())
    }

    /// The layout switched on, once each time it changes: a layout switches on
    /// as it is received, as the fleet names one already received, or as a task
    /// that held the old one on ends, and the robot's log names it whichever way.
    pub fn layout_switched(&mut self) -> Option<BundleRef> {
        let on = self.layouts.active();
        if on == self.layout_told.as_ref() {
            return None;
        }
        self.layout_told = on.cloned();
        on.cloned()
    }

    /// Answers a dispatch, with the robot's runtime in `duty` and `alarms` raised.
    /// See the module documentation.
    pub fn take_dispatch(
        &mut self,
        msg: &pb::DispatchRequest,
        duty: &DutySample,
        alarms: &ActiveAlarms,
    ) -> Dispatch {
        // Taken as a copy, another route of the task under way would leave the
        // robot on the old route while the fleet reads the new one.
        if self
            .held_route()
            .is_some_and(|taken| taken.task == msg.task_id && taken.route.hash != hash_of(msg))
        {
            return Dispatch::Refuse(ROUTE_DIFFERS.to_owned());
        }
        if self.frontier.holds(&msg.task_id, &msg.mission_id) {
            return Dispatch::Held;
        }
        let admitted = || {
            admission::admit_work(duty.run, duty.mode, duty.fault, alarms, &self.table)
                .map_err(refusal_reason)
        };
        let leaves = |job: Job| {
            let moving = || self.device_moves && self.starts_at_a_dock(msg);
            // A charge where the robot stands ends with the drive out of the dock, and looks
            // at no payload before it.
            // So does work that follows on there and fails before its payload moves.
            let there = (job.equipment.as_ref())
                .is_some_and(|step| step.direction.is_none() || step.already_docked);
            let stays = self.stays.filter(|_| job.drives() || there);
            let moves = || (job.drives() || there) && moving();
            let follows =
                (job.equipment.as_ref()).is_some_and(|step| step.already_docked && !step.midway);
            match stays.or_else(|| moves().then_some(StaysInDock::DeviceMoves)) {
                Some(stays) => Err(stays.to_string()),
                None if follows && !self.left_docked => Err(NOT_LEFT_DOCKED.to_owned()),
                None => Ok(job),
            }
        };
        match self
            .job(msg)
            .and_then(|job| admitted().map(|()| job))
            .and_then(leaves)
        {
            Ok(mut job) => {
                self.frontier
                    .take(msg.task_id.clone(), msg.mission_id.clone());
                // A fleet that says nothing of the load leaves what the robot knows.
                if msg.load.is_some() {
                    let told = load_aboard_from_pb(msg.load.as_ref());
                    for aboard in &mut self.aboard {
                        let empty = match &aboard.slot {
                            Some(slot) => told.in_slot(slot) == LoadAboard::Empty,
                            None => told == LoadAboard::Empty,
                        };
                        aboard.laden = !empty;
                    }
                }
                self.attempt = msg.attempt;
                self.route = Some(TakenRoute::of(msg));
                // The fleet gives work only to a robot it read as off its last
                // task, from a frame that carried why it ended.
                self.last_failure = None;
                self.last_scan = None;
                self.released = job.released.map(|until| Released { until, revision: 0 });
                self.speed_cap = None;
                self.door_spans = job
                    .doors
                    .iter()
                    .map(|leg| (leg.before, leg.after))
                    .collect();
                self.takes += 1;
                job.run.number = self.takes;
                // A rejoin with no path stands on its node: it has reached it.
                let first =
                    u32::from(job.undocks || job.joins || (job.rejoin && job.path.is_empty()));
                self.progress = Some(RouteProgress {
                    run: job.run,
                    path_id: job.path_id,
                    route_of: job.route_of.clone(),
                    path_end: job.route_of.last().map_or(first, |&last| last + 1),
                    nodes: u32::try_from(msg.route.len()).unwrap_or(u32::MAX),
                    reached: first,
                    docked: std::sync::Arc::default(),
                    called_off: false,
                });
                Dispatch::Take(Box::new(job))
            }
            Err(reason) => Dispatch::Refuse(reason),
        }
    }

    /// Whether the robot takes up `msg` in a dock as far as its route tells: it starts on a
    /// contact node, or rejoins the lane onto one.
    fn starts_at_a_dock(&self, msg: &pb::DispatchRequest) -> bool {
        let layout = msg.layout.as_ref().map(|l| BundleRef {
            kind: BUNDLE_KIND_LAYOUT.to_owned(),
            map: l.map.clone(),
            hash: l.hash.clone(),
        });
        let dock = |node| self.layouts.dock(layout.as_ref(), node);
        msg.route
            .first()
            .is_some_and(|node| matches!(dock(node), Ok(Some(_))))
    }

    fn job(&self, msg: &pb::DispatchRequest) -> Result<Job, String> {
        let task_id =
            Uuid::parse_str(&msg.task_id).map_err(|e| format!("task_id `{}`: {e}", msg.task_id))?;
        if self.works() {
            return Err(BUSY.to_owned());
        }
        if self.handover_boot.as_deref() != Some(self.boot.id.to_string().as_str()) {
            return Err(NO_HANDOVER.to_owned());
        }
        if self.settings.refuses_drive() {
            return Err(DRIVE_SETTINGS_REFUSED.to_owned());
        }
        // Read as a plain route, the node a rejoin goes to would be where the robot
        // starts, and it would turn there off the node.
        if msg.rejoin {
            return self.rejoin_job(task_id, msg);
        }
        let equipment = self.work_of(msg)?;
        let layout = msg.layout.as_ref().map(|l| BundleRef {
            kind: BUNDLE_KIND_LAYOUT.to_owned(),
            map: l.map.clone(),
            hash: l.hash.clone(),
        });
        let route = self.stopping_short(layout.as_ref(), msg, equipment.as_ref())?;
        let doors = self.doors(msg, route)?;
        check_dispatch_release(msg, &doors)?;
        // A route that starts at the node before its first door has nothing to drive
        // ahead of it: the first piece driven is through that door.
        let at_door = doors.first().is_some_and(|(_, before, _)| *before == 0);
        let head = doors
            .first()
            .map_or(route, |(_, before, _)| &route[..=*before]);
        let (path, route_of, undocks, joins) = if at_door {
            (Vec::new(), Vec::new(), false, false)
        } else {
            self.first_piece(layout.as_ref(), head, msg.starts_on_link)
                .map_err(|why| {
                    // Its route stops at the entry node, so one that stands past it has no
                    // link left to start on.
                    let dock = |step| self.dock(layout.as_ref(), step).ok();
                    let entered = |dock| self.pose.is_some_and(|at| inside(&dock, at));
                    if equipment.as_ref().and_then(dock).is_some_and(entered) {
                        IN_THE_DOCK.to_owned()
                    } else {
                        why
                    }
                })?
        };
        let legs = self.door_legs(layout.as_ref(), route, doors, at_door && msg.starts_on_link)?;
        let dock = equipment
            .as_ref()
            .map(|step| self.dock(layout.as_ref(), step))
            .transpose()?;
        // Its path would set off with a turn in the equipment.
        let starts_inside = |dock: &Dock| self.pose.is_some_and(|at| inside(dock, at));
        if !path.is_empty() && !undocks && dock.as_ref().is_some_and(starts_inside) {
            return Err(IN_THE_DOCK.to_owned());
        }
        if let (Some(step), Some(dock)) = (equipment.as_ref().filter(|s| s.midway), &dock) {
            let stands = self.pose.filter(|_| path.is_empty() && legs.is_empty());
            let at = stands.ok_or(MIDWAY_NOT_DOCKED)?;
            let docking = self.docking_of(step.slot.as_deref());
            docking.judge_midway(step, dock, at)?;
        }
        let on = |step: &&EquipmentStep| step.already_docked && !step.midway;
        if let (Some(step), Some(dock)) = (equipment.as_ref().filter(on), &dock) {
            let stands = self.pose.filter(|_| path.is_empty() && legs.is_empty());
            let docking = self.docking_of(step.slot.as_deref());
            docking.judge_docked(step, dock, stands.ok_or(NOT_DOCKED)?)?;
        }
        // Kept in a dock whose equipment takes nothing up there, or with its fork under the
        // payload, it would be in the way of both: it comes out as it does unasked.
        let follows_on = |step: &EquipmentStep| {
            step.direction.is_none() || self.identity.docking.follows_on_at(step).is_ok()
        };
        let stays = msg.stay_docked && equipment.as_ref().is_some_and(follows_on);
        Ok(Job {
            task_id,
            run: Run::untaken(task_id),
            path_id: Uuid::new_v4(),
            path,
            equipment,
            tuning: self.identity.docking.tuning,
            deviation: self.deviation,
            dock,
            told: load_aboard_from_pb(msg.load.as_ref()),
            scan: msg
                .scan
                .as_ref()
                .filter(|_| msg.task_type == "pick")
                .map(scan_from_pb),
            leaves: route.first().filter(|_| route.len() > 1).cloned(),
            stays,
            undocks,
            joins,
            route_of,
            doors: legs,
            released: msg.released_until,
            last_node: u32::try_from(msg.route.len().saturating_sub(1)).unwrap_or(u32::MAX),
            rejoin: false,
        })
    }

    /// The equipment work `msg` asks for, `None` for a drive alone; refused when it does
    /// not fit the task, the robot's load or what the robot can do.
    fn work_of(&self, msg: &pb::DispatchRequest) -> Result<Option<EquipmentStep>, String> {
        match msg.task_type.as_str() {
            "navigate" => Ok(None),
            kind @ ("pick" | "drop" | "charge") => {
                let step = msg
                    .equipment
                    .as_ref()
                    .ok_or_else(|| "equipment: the task names no equipment step".to_owned())
                    .and_then(equipment_from_pb)?;
                let fits = matches!(
                    (kind, step.direction),
                    ("pick", Some(TransferDirection::Receive))
                        | ("drop", Some(TransferDirection::Deliver))
                        | ("charge", None)
                );
                if !fits {
                    return Err(format!(
                        "equipment.direction: {:?} does not fit a {kind} task",
                        step.direction
                    ));
                }
                self.check_slot(&step)?;
                if step.already_docked
                    && (step.direction.is_none() || !self.identity.docking.follows_on())
                {
                    return Err(NO_DOCKED_START.to_owned());
                }
                if let Some(slot) = &step.slot
                    && self.settings.refuses_faces_of(slot)
                {
                    return Err(format!(
                        "equipment.slot: the faces set for the slot `{slot}` are none this \
                         robot works through"
                    ));
                }
                // A pick onto a payload the robot carries would push two together. One
                // part way may read either way.
                let aboard = self.aboard.iter().find(|aboard| aboard.slot == step.slot);
                let load = aboard.and_then(|aboard| aboard.load);
                // Of a named slot whose sensor cannot tell, or that has none, the fleet's
                // word does.
                let load = load.or_else(|| {
                    let told = load_aboard_from_pb(msg.load.as_ref());
                    match told.in_slot(step.slot.as_deref()?) {
                        LoadAboard::Laden(_) => Some(true),
                        LoadAboard::Empty => Some(false),
                        LoadAboard::Unknown | LoadAboard::PartlyKnown(_) => None,
                    }
                });
                match (kind, load.filter(|_| !step.midway)) {
                    ("pick", Some(true)) => {
                        return Err(ALREADY_CARRYING.to_owned());
                    }
                    ("drop", Some(false)) => {
                        return Err(NOTHING_TO_HAND_OVER.to_owned());
                    }
                    _ => {}
                }
                self.check_equipment(&step)?;
                Ok(Some(step))
            }
            other => Err(format!(
                "task_type `{other}`: this robot does not carry it out"
            )),
        }
    }

    /// The job of a rejoin: a drive alone, from where the robot stands onto the one
    /// node of its route, judged again from there; none when the robot stands on
    /// the node already. See [`rejoin`] and ADR-107.
    fn rejoin_job(&self, task_id: Uuid, msg: &pb::DispatchRequest) -> Result<Job, String> {
        let [node] = msg.route.as_slice() else {
            return Err(format!(
                "rejoin: the route names {} nodes, not one",
                msg.route.len()
            ));
        };
        if msg.task_type != "navigate"
            || msg.equipment.is_some()
            || !msg.doors.is_empty()
            || msg.starts_on_link
        {
            return Err("rejoin: a rejoin is a drive alone onto its node".to_owned());
        }
        check_dispatch_release(msg, &[])?;
        let layout = msg.layout.as_ref().map(|l| BundleRef {
            kind: BUNDLE_KIND_LAYOUT.to_owned(),
            map: l.map.clone(),
            hash: l.hash.clone(),
        });
        let at = self
            .layouts
            .node(layout.as_ref(), node)
            .ok_or_else(|| LAYOUT_MISMATCH.to_owned())?;
        let pose = self
            .pose
            .ok_or_else(|| "rejoin: the robot does not know where it stands".to_owned())?;
        let path = match rejoin::rejoin(pose, at, &self.identity.docking)? {
            rejoin::Rejoin::Here => Vec::new(),
            rejoin::Rejoin::Drive(leg) => vec![leg],
        };
        Ok(Job {
            task_id,
            run: Run::untaken(task_id),
            path_id: Uuid::new_v4(),
            route_of: vec![0; path.len()],
            path,
            equipment: None,
            tuning: self.identity.docking.tuning,
            deviation: self.deviation,
            dock: None,
            told: load_aboard_from_pb(msg.load.as_ref()),
            scan: None,
            leaves: None,
            stays: false,
            undocks: false,
            joins: false,
            doors: Vec::new(),
            released: msg.released_until,
            last_node: 0,
            rejoin: true,
        })
    }

    /// The doors `doors` on `route` as the robot passes them: the route through
    /// each and on from it. A route that starts at the node before the first door
    /// drives through it as its first piece, on along the link the robot stands on
    /// when `joins`.
    fn door_legs(
        &self,
        layout: Option<&BundleRef>,
        route: &[String],
        doors: Vec<(DoorPass, usize, usize)>,
        joins: bool,
    ) -> Result<Vec<DoorLeg>, String> {
        if doors.is_empty() {
            return Ok(Vec::new());
        }
        let ends: Vec<usize> = doors
            .iter()
            .skip(1)
            .map(|(_, next, _)| *next)
            .chain([route.len() - 1])
            .collect();
        let mut legs = Vec::with_capacity(doors.len());
        for ((door, before, after), end) in doors.into_iter().zip(ends) {
            let (through, through_route_of) = if before == 0 {
                let (path, route_of, ..) = self.first_piece(layout, &route[..=after], joins)?;
                (path, route_of)
            } else {
                self.route_piece(layout, route, before, after)?
            };
            let (then, then_route_of) = if end > after {
                self.route_piece(layout, route, after, end)?
            } else {
                (Vec::new(), Vec::new())
            };
            legs.push(DoorLeg {
                before: u32::try_from(before).unwrap_or(u32::MAX),
                after: u32::try_from(after).unwrap_or(u32::MAX),
                door,
                through,
                through_route_of,
                then,
                then_route_of,
            });
        }
        Ok(legs)
    }

    /// The first piece of a route the robot drives, along `route`: out of a dock
    /// or on along the link it stands on as it starts, its corners rounded. Returns
    /// the path, its [`Job::route_of`], and whether it undocks and joins.
    fn first_piece(
        &self,
        layout: Option<&BundleRef>,
        route: &[String],
        starts_on_link: bool,
    ) -> Result<(Vec<Waypoint>, Vec<u32>, bool, bool), String> {
        let mut path = self.path_of(layout, route)?;
        let undocks = self.undocking(layout, route, &mut path)?;
        let joins = starts_on_link && self.joining(layout, route, undocks, &mut path)?;
        let (path, route_of) = self.rounded(route, 0, undocks || joins, path)?;
        Ok((path, route_of, undocks, joins))
    }

    /// A later piece of `route`, from its node `from`, where the robot stands still,
    /// to its node `to`, its corners rounded.
    fn route_piece(
        &self,
        layout: Option<&BundleRef>,
        route: &[String],
        from: usize,
        to: usize,
    ) -> Result<(Vec<Waypoint>, Vec<u32>), String> {
        let nodes = &route[from..=to];
        let path = self.path_of(layout, nodes)?;
        self.rounded(nodes, from, false, path)
    }

    /// The path along `route` on `layout`, refused as planned on another layout.
    fn path_of(
        &self,
        layout: Option<&BundleRef>,
        route: &[String],
    ) -> Result<Vec<Waypoint>, String> {
        self.layouts
            .path(layout, route)
            .map_err(|refusal| match refusal {
                PathRefusal::LayoutMismatch
                | PathRefusal::UnknownNode(_)
                | PathRefusal::UnknownLink(..)
                | PathRefusal::BadCurve(..)
                | PathRefusal::NoLayout => LAYOUT_MISMATCH.to_owned(),
            })
    }

    /// The doors of `msg` on `route` with the route index of each one's node before
    /// and node past it, in route order; refused before anything moves when a door
    /// cannot be passed.
    ///
    /// A pass is where the route runs straight from the node before to the node
    /// past, the first such place past the door before it, so passes never
    /// overlap. A door node the route meets elsewhere is no pass: a route that
    /// starts on the link beside a door may come back over its node first. See
    /// ADR-102.
    fn doors(
        &self,
        msg: &pb::DispatchRequest,
        route: &[String],
    ) -> Result<Vec<(DoorPass, usize, usize)>, String> {
        let mut placed = Vec::with_capacity(msg.doors.len());
        let mut from = 0;
        for (i, door) in doors_from_pb(&msg.doors)?.into_iter().enumerate() {
            let Some(before) = route.get(from..).and_then(|rest| {
                rest.windows(2)
                    .position(|pair| pair[0] == door.before && pair[1] == door.after)
                    .map(|at| from + at)
            }) else {
                return Err(format!(
                    "doors[{i}]: the route runs nowhere from `{}` straight to `{}` past \
                     the doors before it",
                    door.before, door.after
                ));
            };
            self.check_door(i, &door)?;
            from = before + 1;
            placed.push((door, before, before + 1));
        }
        Ok(placed)
    }

    /// Refuses door `i` when its protocol passes no door, runs past the stages its
    /// timeout alarms number, or trades signals over a PIO module this robot does
    /// not carry.
    fn check_door(&self, i: usize, door: &DoorPass) -> Result<(), String> {
        let plan = probe_handshake::dispatch::door_plan(door)
            .map_err(|e| format!("doors[{i}].protocol: {e}"))?;
        if plan.len(None) > PIO_STAGES {
            return Err(format!(
                "doors[{i}].protocol: runs {} steps, past the {PIO_STAGES} that timeout \
                 alarms number",
                plan.len(None)
            ));
        }
        let Some(peer) = plan.peer else {
            return Ok(());
        };
        let needs = match peer.medium() {
            PioMedium::Rf => capability::PIO_RF,
            PioMedium::Ir => capability::PIO_IR,
        };
        if !self.identity.capabilities.iter().any(|c| c == needs) {
            return Err(format!(
                "doors[{i}].protocol: needs {needs}, which this robot lacks"
            ));
        }
        Ok(())
    }

    /// `path` along `route` as this robot drives it, with the route index of the
    /// node each of its waypoints stands for ([`Job::route_of`]), `route` starting
    /// at the task route's index `offset`: its corners
    /// rounded off for a robot that cannot turn on the spot, refused with the node
    /// of one too tight. One out of a dock starts past the route's first node.
    fn rounded(
        &self,
        route: &[String],
        offset: usize,
        undocks: bool,
        path: Vec<Waypoint>,
    ) -> Result<(Vec<Waypoint>, Vec<u32>), String> {
        let first = usize::from(undocks);
        let (path, origin) = match self.identity.corner_radius {
            None => {
                let origin = (0..path.len()).collect();
                (path, origin)
            }
            Some(radius) => {
                let rounded =
                    probe_robot::corners::round_corners(&path, radius).map_err(|refusal| {
                        match refusal {
                            CornerRefusal::TooTight(i) | CornerRefusal::CurveTooTight(i) => {
                                format!(
                                    "route: {refusal}, at node `{}`",
                                    route.get(first + i).map_or("?", String::as_str)
                                )
                            }
                        }
                    })?;
                (rounded.waypoints, rounded.origin)
            }
        };
        let route_of = origin
            .into_iter()
            .map(|i: usize| u32::try_from(offset + first + i).unwrap_or(u32::MAX))
            .collect();
        Ok((path, route_of))
    }

    /// Whether a path along `route` leaves a dock: it starts on a contact node and
    /// goes out by the dock's link to the entry node, as a robot the fleet kept on a
    /// charger does. Its first leg is then driven as an undocking drives it, precise
    /// and as the link's rule holds the robot, from where it stands; the robot's
    /// stage of work for its safety fields is undocking until the entry node. See
    /// ADR-095 and ADR-094.
    fn undocking(
        &self,
        layout: Option<&BundleRef>,
        route: &[String],
        path: &mut Vec<Waypoint>,
    ) -> Result<bool, String> {
        let [contact, next, ..] = route else {
            return Ok(false);
        };
        let Some(dock) = self.layouts.dock(layout, contact)? else {
            return Ok(false);
        };
        let entry = self.layouts.node(layout, next);
        if entry != Some(dock.entry) || path.len() < 2 {
            return Ok(false);
        }
        path.remove(0);
        path[0] = crate::port_work::ruled(&path[0]);
        Ok(true)
    }

    /// The path along `route` started on its first link, as a dispatch that says
    /// the robot stands on it, between its two nodes, starts it: the first node
    /// is dropped, unless an undocking dropped it already, and the leg to the
    /// second is that link driven on from where the robot stands. Returns whether
    /// it dropped the first node. The follower refuses the path if the robot does
    /// not stand on the link, or would have to turn on it. See ADR-094.
    ///
    /// # Errors
    /// For a route with no first link, or a first node the layout lacks.
    fn joining(
        &self,
        layout: Option<&BundleRef>,
        route: &[String],
        undocks: bool,
        path: &mut Vec<Waypoint>,
    ) -> Result<bool, String> {
        let [first, _, ..] = route else {
            return Err("starts_on_link: the route has no first link".to_owned());
        };
        let start = self
            .layouts
            .node(layout, first)
            .ok_or_else(|| LAYOUT_MISMATCH.to_owned())?;
        if !undocks {
            path.remove(0);
        }
        path[0] = joined(&path[0], start);
        Ok(!undocks)
    }

    /// The route of `msg` as the robot drives it: short of its last node when the
    /// work waiting there runs a handshake of the robot's own in a dock the layout
    /// draws, since the handshake starts at the entry node and its docking drives
    /// the link in. The work waiting is the task's own, or for a drive the one it
    /// carries for the task after it. See ADR-094.
    fn stopping_short<'m>(
        &self,
        layout: Option<&BundleRef>,
        msg: &'m pb::DispatchRequest,
        own: Option<&EquipmentStep>,
    ) -> Result<&'m [String], String> {
        let carried = match own {
            Some(_) => None,
            None => msg.equipment.as_ref().map(equipment_from_pb).transpose()?,
        };
        let Some(step) = own.or(carried.as_ref()) else {
            return Ok(&msg.route);
        };
        match msg.route.split_last() {
            Some((last, before))
                if step.protocol.is_some()
                    && *last == step.contact_node
                    && self.layouts.dock(layout, last)?.is_some() =>
            {
                Ok(before)
            }
            _ => Ok(&msg.route),
        }
    }

    /// The dock `step`'s work goes through on `layout`, judged by its links;
    /// refused before anything moves when the layout draws none at the contact
    /// node or this robot cannot drive it. See ADR-094.
    fn dock(&self, layout: Option<&BundleRef>, step: &EquipmentStep) -> Result<Dock, String> {
        let dock = self
            .layouts
            .dock(layout, &step.contact_node)?
            .ok_or(NOT_A_DOCK)?;
        self.docking_of(step.slot.as_deref())
            .judge(&dock, step.direction.is_none())?;
        Ok(dock)
    }

    /// Refuses a transfer that does not say which of the robot's slots it is for, or names
    /// one it does not have: whichever it moved, it would answer for another.
    fn check_slot(&self, step: &EquipmentStep) -> Result<(), String> {
        let slots = &self.identity.slots;
        let names = || {
            let names: Vec<&str> = slots.iter().map(|slot| slot.name.as_str()).collect();
            names.join(", ")
        };
        match &step.slot {
            // The robot works one slot and knows it by no name.
            Some(slot) if slots.is_empty() => Err(format!(
                "equipment.slot: this robot does not choose between slots, and the task \
                 names `{slot}`"
            )),
            Some(slot) if step.direction.is_none() => Err(format!(
                "equipment.slot: a charge moves no payload, and the task names `{slot}`"
            )),
            Some(slot) if !slots.iter().any(|has| has.name == *slot) => Err(format!(
                "equipment.slot: this robot carries payloads in the slots {}, and the task \
                 names `{slot}`",
                names()
            )),
            None if step.direction.is_some() && !slots.is_empty() => Err(format!(
                "equipment.slot: this robot carries payloads in the slots {}, and the task \
                 names none",
                names()
            )),
            _ => Ok(()),
        }
    }

    /// Whether the slot `slot` has a load sensor of its own.
    fn senses_load(&self, slot: Option<&str>) -> bool {
        let named = slot.and_then(|name| self.identity.slots.iter().find(|s| s.name == name));
        named.map_or(self.identity.senses_load, |slot| slot.senses_load)
    }

    /// How the robot docks for a transfer of its slot `slot`, or for work that moves no
    /// payload: turned by the faces the fleet set for the slot, where it did.
    pub(crate) fn docking_of(&self, slot: Option<&str>) -> DockingModel {
        let mut docking = DockingModel {
            senses_load: self.senses_load(slot),
            ..self.identity.docking.clone()
        };
        let faces = slot.map_or(&[][..], |slot| self.settings.faces_of(slot));
        if !faces.is_empty() {
            let side = |&mrad: &i32| probe_robot::TransferSide {
                angle_rad: f64::from(mrad) / 1_000.0,
            };
            docking.sides = faces.iter().map(side).collect();
        }
        docking
    }

    /// Whether the robot carries payloads in slots its tasks name.
    pub(crate) fn names_slots(&self) -> bool {
        !self.identity.slots.is_empty()
    }

    /// Refuses equipment work whose protocol cannot run, moves payloads only the
    /// other way, trades signals over a PIO module this robot does not carry, or
    /// where the robot runs no handshake: the robot moves a payload only through
    /// its own handshake, and a task done without moving it would be reported as
    /// done. A transfer over signals also needs the robot's own load sensor: it
    /// ends there, and without one it would stand with the payload moved until
    /// its stage times out.
    fn check_equipment(&self, step: &EquipmentStep) -> Result<(), String> {
        let Some(plan) = probe_handshake::dispatch::plan_for(step)
            .map_err(|e| format!("equipment.protocol: {e}"))?
        else {
            return Err("equipment.protocol: none for the robot to run".to_owned());
        };
        // A step past the last timeout code would raise another step's alarm.
        let longest = (0..plan.branches.len())
            .map(|b| plan.len(Some(b)))
            .max()
            .unwrap_or_else(|| plan.len(None));
        if longest > PIO_STAGES {
            return Err(format!(
                "equipment.protocol: runs {longest} steps, past the {PIO_STAGES} that \
                 timeout alarms number"
            ));
        }
        if step.direction.is_none() && !self.identity.charges {
            return Err("equipment: this robot has no charge contactor to charge with".to_owned());
        }
        // The executor would find this only at the stage naming the material,
        // docked; a fleet on an older world can still send it.
        let to_robot = step.direction == Some(TransferDirection::Receive);
        let fits = step
            .protocol
            .as_ref()
            .is_none_or(|p| p.body.payload_ways().allows(to_robot));
        if !fits {
            let way = if to_robot {
                "to the robot"
            } else {
                "to the equipment"
            };
            return Err(format!("equipment.protocol: moves no payload {way}"));
        }
        // Equipment that trades no signals needs no PIO module.
        let Some(peer) = plan.peer else {
            return Ok(());
        };
        let needs = match peer.medium() {
            PioMedium::Rf => capability::PIO_RF,
            PioMedium::Ir => capability::PIO_IR,
        };
        if !self.identity.capabilities.iter().any(|c| c == needs) {
            return Err(format!(
                "equipment.protocol: needs {needs}, which this robot lacks"
            ));
        }
        if step.direction.is_some() && !self.senses_load(step.slot.as_deref()) {
            return Err(
                "equipment.protocol: trades signals, and a transfer over them ends on a \
                 load sensor of the robot's own, which this robot lacks"
                    .to_owned(),
            );
        }
        Ok(())
    }

    /// Answers an interrupt that reaches the robot as it stands `stance`: what the
    /// robot is to do, or why it will not.
    ///
    /// # Errors
    /// The refusal to answer with.
    pub fn answer(
        &mut self,
        req: &pb::InterruptRequest,
        stance: Stance,
    ) -> Result<Orders, NotTaken> {
        match pb::InterruptKind::try_from(req.kind) {
            Ok(pb::InterruptKind::SetPose) => self.take_pose(req, stance),
            Ok(pb::InterruptKind::ReleaseStop) => match stance.stopped_by {
                None => Ok(Orders {
                    robot: vec![RobotOrder::ReleaseStop],
                    ..Orders::default()
                }),
                Some(StopCause::EstopInput) => Err("estop_input".into()),
                Some(StopCause::HwProtective) => Err("hw_protective".into()),
                Some(StopCause::Fault) => Err("fault".into()),
            },
            _ => Ok(self.take_interrupt(req)?),
        }
    }

    /// Takes where a person says the robot stands. One that does not know looks for
    /// itself around there. One that knows goes by its own pose, which it measures
    /// better than a person points: it takes a place that agrees with it, and refuses
    /// one that does not. See ADR-011.
    fn take_pose(&self, req: &pb::InterruptRequest, stance: Stance) -> Result<Orders, NotTaken> {
        let given = (
            req.pose_x_m,
            req.pose_y_m,
            req.pose_theta_rad,
            req.pose_map.as_deref(),
        );
        let (Some(x), Some(y), Some(theta), Some(map)) = given else {
            return Err("pose_invalid".into());
        };
        if ![x, y, theta].iter().all(|v| v.is_finite()) {
            return Err("pose_invalid".into());
        }
        if self.layouts.active().is_none_or(|held| held.map != map) {
            return Err("pose_other_map".into());
        }
        if stance.moving {
            return Err("pose_while_driving".into());
        }
        let place = Pose::new(x, y, theta).normalized();
        let mut orders = Orders::default();
        if !stance.localized {
            orders.robot.push(RobotOrder::SetPose(place));
            return Ok(orders);
        }
        let far = place.distance_to(&stance.pose);
        let turned = probe_robot::kinematics::delta_theta(stance.pose.theta, theta).abs();
        if far > POSE_TAKEN_M || turned > POSE_TAKEN_RAD {
            // A float to an integer keeps to the integer's range.
            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let off = ((far * 1e3).round() as u32, (turned * 1e3).round() as u32);
            return Err(NotTaken {
                off: Some(off),
                ..NotTaken::from("pose_too_far")
            });
        }
        Ok(orders)
    }

    /// Answers an interrupt that asks nothing of how the robot stands: what the robot
    /// is to do, or why it will not. The others are [`Self::answer`]'s.
    ///
    /// # Errors
    /// An interrupt kind this robot does not know.
    pub fn take_interrupt(&mut self, req: &pb::InterruptRequest) -> Result<Orders, String> {
        let mut orders = Orders::default();
        match pb::InterruptKind::try_from(req.kind) {
            Ok(pb::InterruptKind::CancelTask) => {
                // A task the robot is not on is already gone: nothing to end.
                if !req.task_id.is_empty() && self.frontier.task == req.task_id {
                    self.cancel_held(&mut orders).map_err(str::to_owned)?;
                }
            }
            Ok(pb::InterruptKind::EmergencyStop) => {
                orders.robot.push(RobotOrder::EmergencyStop);
                orders.ended = self.abandon(EMERGENCY_STOP);
            }
            Ok(pb::InterruptKind::Pause) => orders.robot.push(RobotOrder::Hold(true)),
            Ok(pb::InterruptKind::Resume) => orders.robot.push(RobotOrder::Hold(false)),
            Ok(pb::InterruptKind::Release) => return self.take_release(req),
            Ok(pb::InterruptKind::SpeedCap) => return self.take_speed_cap(req),
            Ok(pb::InterruptKind::SayRoute) => {
                let taken = self.held_route();
                orders.report = Some(Box::new(pb::RouteReport {
                    task_id: taken.map(|t| t.task.clone()).unwrap_or_default(),
                    route: taken.map(|t| t.route.clone()),
                    nodes: taken.map(|t| t.nodes.clone()).unwrap_or_default(),
                }));
            }
            Ok(
                pb::InterruptKind::SetPose
                | pb::InterruptKind::ReleaseStop
                | pb::InterruptKind::Unspecified,
            )
            | Err(_) => {
                return Err("unknown interrupt kind".to_owned());
            }
        }
        Ok(orders)
    }

    /// Cancels the task the robot holds, however the fleet's word to cancel came:
    /// an interrupt or a handover's verdict.
    ///
    /// The task does not always end at once. Called off at a door, the pass ends
    /// with the robot clear of the door, and the task with it. During a charge, the
    /// charge winds down and the task ends as cancelled. Driving, the robot
    /// finishes a turn on the spot it is in and slows to a stand, and the task ends
    /// when the runtime says it is cancelled: ended at once, the robot would be
    /// told it holds nothing while it still drives, and the fleet's next layout
    /// would switch on under it. See ADR-106 and ADR-102.
    ///
    /// # Errors
    /// [`IN_HANDSHAKE`] in a pick or drop handshake, which ends on its own.
    fn cancel_held(&mut self, orders: &mut Orders) -> Result<(), &'static str> {
        if let Some((run, call_off)) = &self.door
            && self.on(*run)
        {
            call_off.store(true, std::sync::atomic::Ordering::Release);
            return Ok(());
        }
        if self.in_handshake() {
            if let Some(stop) = &self.charge_stop {
                stop.store(true, std::sync::atomic::Ordering::Release);
                return Ok(());
            }
            return Err(IN_HANDSHAKE);
        }
        orders.robot.push(RobotOrder::CancelTask);
        if !self.driving() {
            orders.ended = self.abandon(CANCELLED);
        } else if let Some(progress) = &mut self.progress {
            progress.called_off = true;
        }
        Ok(())
    }

    /// Takes the fleet's release of more of the route, a RELEASE interrupt: the
    /// robot drives the piece it is on further, and later pieces start released as
    /// far. A release for another task or another try of this one is refused, so
    /// a late one of an earlier try lets no new one on. One whose `route_hash`
    /// does not name the route the robot holds for the task is dropped without a
    /// word: its index counts in another route. One that reaches no further than
    /// the robot holds, by its node and then its distance, is dropped without a
    /// word, whatever its number: MQTT may repeat a release, and the fleet sends
    /// the latest again while the state frame says less. See ADR-103 and ADR-113.
    ///
    /// # Errors
    /// The release is for a task or try the robot is not on, ends between two
    /// nodes, goes past the route's end, or ends inside a door's pass.
    fn take_release(&mut self, req: &pb::InterruptRequest) -> Result<Orders, String> {
        let mut orders = Orders::default();
        if req.task_id.is_empty()
            || self.frontier.task != req.task_id
            || req.attempt != self.attempt
        {
            return Err("release: not for the task and try the robot is on".to_owned());
        }
        // Its index counts in another route, or in one it does not name: dropped
        // without a word, so the frame still says the release held and the fleet
        // sends the release again for the route it learns the robot holds.
        if self
            .held_route()
            .is_none_or(|taken| taken.route.hash != req.route_hash)
        {
            tracing::info!(
                "fleet link: dropped a release of task {} for route {:?}, not the one held",
                req.task_id,
                req.route_hash
            );
            return Ok(orders);
        }
        // The robot stops on nodes: it does not announce a stop between them, so
        // the fleet is not to ask for one.
        if req.released_beyond_mm > 0 {
            return Err(BEYOND_REFUSED.to_owned());
        }
        // A route dispatched whole has nothing left to release.
        let Some(held) = self.released else {
            return Ok(orders);
        };
        // By how far it reaches alone, never by its number: a fleet that numbers on
        // from a stale reading must not have a release that goes farther dropped.
        if (req.released_until, req.released_beyond_mm) <= (held.until, 0) {
            return Ok(orders);
        }
        let nodes = self.progress.as_ref().map_or(0, |p| p.nodes as usize);
        if let Some(refused) = release_refused(req.released_until, nodes, &self.door_spans) {
            return Err(refused);
        }
        self.released = Some(Released {
            until: req.released_until,
            revision: req.revision,
        });
        if let Some(progress) = &self.progress {
            orders.robot.push(RobotOrder::Release {
                path: progress.path_id,
                count: released_count(&progress.route_of, req.released_until),
            });
        }
        Ok(orders)
    }

    /// Takes the fleet's flow cap, a `SPEED_CAP` interrupt: the robot drives the
    /// task it is on at most that fast, or with no cap where the cap is absent.
    /// Numbered as a release is, apart from the releases: a cap for another task
    /// or another try is refused, and one numbered no higher than the cap held is
    /// dropped without a word, so a late cap never undoes a newer one. The robot
    /// keeps the cap until the fleet lifts it or the task ends, through a lost
    /// link too. See ADR-103.
    ///
    /// # Errors
    /// The cap is for a task or try the robot is not on.
    fn take_speed_cap(&mut self, req: &pb::InterruptRequest) -> Result<Orders, String> {
        let mut orders = Orders::default();
        if req.task_id.is_empty()
            || self.frontier.task != req.task_id
            || req.attempt != self.attempt
        {
            return Err("speed cap: not for the task and try the robot is on".to_owned());
        }
        if self
            .speed_cap
            .is_some_and(|held| req.revision <= held.revision)
        {
            return Ok(orders);
        }
        let fault = self.cap_fault.get();
        if fault == Some(CapFault::Silent) {
            return Ok(orders);
        }
        self.speed_cap = Some(HeldCap {
            revision: req.revision,
            speed_mmps: req.speed_cap_mmps,
        });
        if fault.is_none() {
            orders.robot.push(RobotOrder::SpeedCap {
                take: self.takes,
                cap_mmps: req.speed_cap_mmps,
            });
        }
        Ok(orders)
    }

    /// Whether the route of the take the robot is on is released up to its node
    /// `node`: a door's stages and a dock's handshake begin only once it reaches
    /// the node past the door and the dock's contact node.
    #[must_use]
    pub fn released_through(&self, node: u32) -> bool {
        self.released.is_none_or(|released| released.until >= node)
    }

    /// How many waypoints of a piece whose waypoints stand for the route's nodes
    /// `route_of` the robot may drive to now; `None` = all of them.
    #[must_use]
    pub fn released_of(&self, route_of: &[u32]) -> Option<usize> {
        self.released
            .map(|released| released_count(route_of, released.until))
    }

    /// Whether the robot is still on take `run`.
    #[must_use]
    pub fn on(&self, run: Run) -> bool {
        run.number == self.takes && self.frontier.task == run.task.to_string()
    }

    /// Whether no take has begun since `run`, which may since have ended.
    #[must_use]
    pub fn latest(&self, run: Run) -> bool {
        run.number == self.takes
    }

    /// Take `run` has driven its path to the end: the robot stands at the node
    /// past it, or at the entry node of the dock the route ends in.
    pub fn path_driven(&mut self, run: Run) {
        if let Some(progress) = self.progress.as_mut().filter(|p| p.run == run) {
            progress.reached = progress.path_end;
        }
    }

    /// The runtime holds no path of take `run`: it refused the last piece, or was never
    /// sent it. The robot stands where the piece began, and a cancel from here on ends the
    /// task at once. Returns whether one came for the piece already, which the runtime had
    /// nothing to cancel by.
    pub fn stands_between_drives(&mut self, run: Run) -> bool {
        self.progress
            .as_mut()
            .filter(|p| p.run == run)
            .is_some_and(|progress| {
                progress.path_end = progress.reached;
                progress.called_off
            })
    }

    /// Whether the fleet cancelled take `run` while the robot drove. The runtime may
    /// have driven the piece to its end by then, with nothing left to cancel: the
    /// task then ends as cancelled before the work that would follow.
    #[must_use]
    pub fn called_off(&self, run: Run) -> bool {
        self.on(run)
            && self
                .progress
                .as_ref()
                .is_some_and(|p| p.run == run && p.called_off)
    }

    /// What the handshake of take `run` sets once the robot stands docked on the
    /// route's last node; `None` when the robot is no longer on that take.
    #[must_use]
    pub fn docked(&self, run: Run) -> Option<std::sync::Arc<std::sync::atomic::AtomicBool>> {
        self.progress
            .as_ref()
            .filter(|p| p.run == run && self.on(run))
            .map(|p| std::sync::Arc::clone(&p.docked))
    }

    /// Whether a person moved the robot `away` from where take `run` goes on from: it
    /// stands between two drives of it, its runtime on no path to judge it by.
    /// Returns whether that is news to the fleet.
    pub fn moved_away(&mut self, run: Run, away: bool) -> bool {
        let now = away.then_some(run);
        std::mem::replace(&mut self.away, now) != now
    }

    /// The handshake of take `run` begins. Returns `false`, beginning none, when
    /// the robot is no longer on that take.
    pub fn begin_handshake(&mut self, run: Run) -> bool {
        let on_it = self.on(run);
        if on_it {
            self.handshake = Some(run);
        }
        on_it
    }

    /// What the load sensor of the slot `slot` reads now, for the work offered next: a
    /// pick into a slot that holds a payload, or a drop from one that holds none, is
    /// refused before the robot moves. A slot without a load sensor cannot tell, and its
    /// work is not judged on it.
    ///
    /// Once the last reads empty on a robot with no work, the robot docks by the model's
    /// values that waited for that.
    pub fn sense_load(&mut self, slot: Option<&str>, load: Option<bool>) {
        let carried = self.carries();
        if let Some(aboard) = self.aboard_in(slot) {
            aboard.load = load;
            // What it read last holds while it cannot tell.
            aboard.laden = load.unwrap_or(aboard.laden);
        }
        if carried && !self.carries() && !self.works() {
            self.dock_by_model();
        }
    }

    /// The alarms raised now. A robot with no work takes a new way of grading them once
    /// none it would grade worse is raised.
    pub fn sense_alarms(&mut self, raised: &ActiveAlarms) {
        if self.raised == *raised {
            return;
        }
        self.raised = *raised;
        if !self.works() {
            self.dock_by_model();
        }
    }

    /// What the robot's loops are to judge it by; `None` leaves them to what they
    /// started with.
    pub(crate) fn judged_by(&self) -> Option<JudgedBy> {
        self.judged.as_deref().copied()
    }

    /// What the robot knows of the load in the slot `slot`.
    fn aboard_in(&mut self, slot: Option<&str>) -> Option<&mut Aboard> {
        let mut aboard = self.aboard.iter_mut();
        aboard.find(|aboard| aboard.slot.as_deref() == slot)
    }

    /// The transfer of a handshake for the slot `slot` begins: whichever way it goes and
    /// however it ends, a payload may be in it until the robot knows better, and what its
    /// sensor read before no longer tells. What the robot knows of its other slots stands.
    pub fn transfer_begins(&mut self, slot: Option<&str>) {
        self.moved(slot, true);
    }

    /// A transfer of the slot `slot` in `direction` ended well.
    pub fn transferred(&mut self, slot: Option<&str>, direction: TransferDirection) {
        self.moved(slot, direction == TransferDirection::Receive);
    }

    /// The payload of the slot `slot` moved since its sensor was read, and left it `laden`
    /// or empty.
    fn moved(&mut self, slot: Option<&str>, laden: bool) {
        if let Some(aboard) = self.aboard_in(slot) {
            aboard.load = None;
            aboard.laden = laden;
        }
    }

    /// What became of reading the payload take `run` took on in the slot `slot`, for the
    /// state frames to carry. Returns `false`, keeping nothing, when the robot is no longer
    /// on that take.
    pub fn scanned(&mut self, run: Run, slot: Option<String>, read: PayloadRead) -> bool {
        let on_it = self.on(run);
        if on_it {
            self.last_scan = Some(scan_report_to_pb(&ScanReport {
                task_id: run.task,
                attempt: self.attempt,
                slot,
                id: read.id,
                source: read.source,
                tries: read.tries,
                moment: ScanMoment::Seated,
            }));
        }
        on_it
    }

    /// Where the robot stands, for the work offered next: a rejoin is judged again
    /// from here, as the fleet chose it from a report a moment old.
    pub fn sense_pose(&mut self, pose: Pose) {
        self.pose = Some(pose);
    }

    /// Why the robot may not drive out of the dock it stands in, `None` when it may or
    /// stands in none its last work ended in: any drive the fleet offers is refused so.
    pub fn sense_dock(&mut self, stays: Option<StaysInDock>) {
        self.stays = stays;
    }

    /// Whether the transfer device moves: a robot that knows of no work that ended in the
    /// dock, as one started there, drives out of it only with the device at rest.
    pub fn sense_device(&mut self, moves: bool) {
        self.device_moves = moves;
    }

    /// Whether the robot stands docked where its last work ended well, with neither people
    /// nor an emergency stop at it since: only then does another transfer start there. One
    /// started since does not know of that work.
    pub fn sense_left_docked(&mut self, left: bool) {
        self.left_docked = left;
    }

    /// What the fleet's cancel sets to stop the charge the handshake under way runs.
    pub fn charge_stop(&mut self) -> std::sync::Arc<std::sync::atomic::AtomicBool> {
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.charge_stop = Some(std::sync::Arc::clone(&stop));
        stop
    }

    /// The handshake of take `run` is over.
    pub fn end_handshake(&mut self, run: Run) {
        if self.handshake == Some(run) {
            self.handshake = None;
            self.charge_stop = None;
            // One of a task left to an emergency stop held the layout off.
            self.settle();
        }
    }

    fn in_handshake(&self) -> bool {
        self.handshake.is_some_and(|run| self.on(run))
    }

    /// Whether the robot drives a piece of its take's route: one not driven to its
    /// end yet, and not docked.
    fn driving(&self) -> bool {
        self.progress.as_ref().is_some_and(|p| {
            self.on(p.run)
                && p.reached < p.path_end
                && !p.docked.load(std::sync::atomic::Ordering::Acquire)
        })
    }

    /// Take `run` completed: its task joins the mission's finished ones, and the
    /// fleet's layout may now switch on. Returns whether it was taken: an earlier
    /// take's completion, one the robot already left, changes nothing.
    ///
    /// A task outside any mission, one of the fleet's own moves, belongs to no
    /// mission's finished ones and replaces the one before: those moves share the
    /// empty mission, and their list, grown one by one, would outgrow what a state
    /// frame may carry and take the link down with it. The last one stays so a
    /// late copy of its dispatch is still answered rather than taken; the fleet
    /// takes a task's end from one frame and never takes it back.
    pub fn completed(&mut self, run: Run) -> bool {
        let on_it = self.on(run);
        if on_it {
            let done = std::mem::take(&mut self.frontier.task);
            if self.frontier.mission.is_empty() {
                self.frontier.completed.clear();
            }
            self.frontier.completed.push(done);
            self.settle();
        }
        on_it
    }

    /// The robot gave take `run` up, for `error` and, when its handshake failed,
    /// `handshake`. Returns the ending to report; `None` when the robot is no
    /// longer on that take.
    pub fn failed(
        &mut self,
        run: Run,
        error: &str,
        handshake: Option<&HandshakeFailure>,
        door: Option<&DoorFailure>,
    ) -> Option<pb::TaskFailed> {
        if !self.on(run) {
            return None;
        }
        let mut ended = self.abandon(error)?;
        ended.handshake = handshake.map(handshake_to_pb);
        ended.door = door.map(door_failure_to_pb);
        self.last_failure = Some(ended.clone());
        Some(ended)
    }

    /// Take `run` begins passing a door. Returns what the fleet's cancel sets to
    /// call the pass off; `None`, beginning none, when the robot is no longer on
    /// that take.
    pub fn begin_door(
        &mut self,
        run: Run,
    ) -> Option<std::sync::Arc<std::sync::atomic::AtomicBool>> {
        if !self.on(run) {
            return None;
        }
        let call_off = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.door = Some((run, std::sync::Arc::clone(&call_off)));
        Some(call_off)
    }

    /// Take `run` passed its door, through it or past it with the door left open:
    /// the pass ends, and the piece through the door counts driven. The robot may
    /// stand past the door for more of its route, its runtime idle; read as still
    /// driving there, it would report itself in front of the door, and the fleet's
    /// cancel would wait on a runtime with nothing to cancel.
    ///
    /// Returns whether the robot is still on the take, to drive on past the door.
    /// A take left meanwhile, to an emergency stop, is no longer the robot's to
    /// drive: a door run called off for it ends as passed once the door is shut
    /// again, and a reset before then must not send the robot on.
    #[must_use]
    pub fn door_passed(&mut self, run: Run) -> bool {
        let on = self.on(run);
        self.path_driven(run);
        self.end_door(run);
        on
    }

    /// The pass of take `run` through a door is over.
    pub fn end_door(&mut self, run: Run) {
        if self.door.as_ref().is_some_and(|(on, _)| *on == run) {
            self.door = None;
            // One of a task left to an emergency stop held the layout off.
            self.settle();
        }
    }

    /// Take `run` left door `equipment_id` open behind it, its closing stage `stage`
    /// failed: the next state frame names it.
    pub fn left_door_open(&mut self, run: Run, equipment_id: &str, stage: u32) {
        self.left_open.push(DoorLeftOpen {
            task_id: run.task,
            equipment_id: equipment_id.to_owned(),
            stage,
        });
    }

    /// The first `count` doors left open went out on a state frame. Returns them,
    /// for [`doors_left_open_again`](Self::doors_left_open_again) should the link
    /// turn out to have dropped that frame.
    pub fn doors_left_open_sent(&mut self, count: usize) -> Vec<DoorLeftOpen> {
        self.left_open
            .drain(..count.min(self.left_open.len()))
            .collect()
    }

    /// Carries `doors` on the next state frame again, ahead of those left open
    /// since: the frames that took them may have been lost with the link. The
    /// fleet raises a door's alarm once per task, however often it is named.
    pub fn doors_left_open_again(&mut self, doors: Vec<DoorLeftOpen>) {
        self.left_open.splice(..0, doors);
    }

    /// The robot refused a system reset a person asked for at its panel: the next
    /// state frame names it and why, numbered after the ones this boot refused
    /// before. See ADR-090.
    pub fn refused_system_reset(&mut self, reason: probe_robot::system_reset::SystemResetRefusal) {
        use probe_robot::system_reset::SystemResetRefusal as Refused;
        self.resets_refused = self.resets_refused.saturating_add(1);
        self.reset_refusals.push(SystemResetRefusal {
            seq: self.resets_refused,
            reason: match reason {
                Refused::Moving => SystemResetRefusalReason::Moving,
                Refused::AutomaticWithNothingToRecover => {
                    SystemResetRefusalReason::AutomaticWithNothingToRecover
                }
                Refused::NoAgent => SystemResetRefusalReason::NoAgent,
            },
        });
    }

    /// The first `count` refused system resets went out on a state frame, and are
    /// not named again. A frame lost with the link loses only the fleet's note of
    /// the refusal: the person at the panel saw it refused there, and the robot
    /// logs it.
    pub fn system_reset_refusals_sent(&mut self, count: usize) {
        self.reset_refusals
            .drain(..count.min(self.reset_refusals.len()));
    }

    /// Take `run` drives a new piece of its route, `path` by the runtime's id, its
    /// waypoints standing for the route's nodes `route_of`.
    pub fn piece(&mut self, run: Run, path: Uuid, route_of: Vec<u32>) {
        if let Some(progress) = self.progress.as_mut().filter(|p| p.run == run) {
            progress.path_end = route_of.last().map_or(progress.reached, |&last| last + 1);
            progress.path_id = path;
            progress.route_of = route_of;
        }
    }

    /// Leaves the task and its mission, back to idle, and names the task ended,
    /// which the state frames carry from now on; `None` when the robot was on
    /// none.
    fn abandon(&mut self, error: &str) -> Option<pb::TaskFailed> {
        if self.frontier.task.is_empty() {
            return None;
        }
        let ended = pb::TaskFailed {
            door: None,
            task_id: std::mem::take(&mut self.frontier).task,
            error: error.to_owned(),
            handshake: None,
            attempt: self.attempt,
        };
        self.last_failure = Some(ended.clone());
        self.settle();
        Some(ended)
    }

    /// Takes the fleet's layout notice; returns the bundles to fetch.
    fn notice(
        &mut self,
        current: Option<BundleNotice>,
        next: Option<BundleNotice>,
    ) -> Vec<BundleNotice> {
        let wanted = self.layouts.notice(
            current.as_ref().map(bundle_ref),
            next.as_ref().map(bundle_ref),
        );
        self.notices = [current, next].into_iter().flatten().collect();
        self.settle();
        self.notices
            .iter()
            .filter(|n| wanted.contains(&bundle_ref(n)))
            .cloned()
            .collect()
    }

    /// The alarm `code` of those raised, as the fleet reads it. An emergency stop is released by a person
    /// at the robot and a critical fault needs service, so both send a person;
    /// every lower grade clears once its cause does. It carries its params from
    /// `params`, when there are any. See ADR-079.
    fn alarm(
        &self,
        raised: &ActiveAlarms,
        code: probe_robot::AlarmCode,
        params: Option<&crate::alarm_params::AlarmParams>,
    ) -> pb::Alarm {
        let (grade, recovery) = match self.table.grade_among(raised, code) {
            AlarmGrade::Caution => ("Caution", "Auto"),
            AlarmGrade::Warning => ("Warning", "Auto"),
            AlarmGrade::Danger => ("Danger", "Auto"),
            AlarmGrade::Emergency => ("Emergency", "Manual"),
            AlarmGrade::Critical => ("Critical", "Manual"),
        };
        pb::Alarm {
            code: code.name().to_owned(),
            grade: grade.to_owned(),
            message: String::new(),
            recovery: recovery.to_owned(),
            blocks_work: Some(self.table.blocks_work_among(raised, code)),
            category: category_to_pb(probe_robot::alarm::CATALOG[code.index()].category).into(),
            params: params
                .map(|params| params.of(code).into_iter().collect())
                .unwrap_or_default(),
        }
    }
}

/// The classification the fleet files an alarm under (ADR-079 D5).
fn category_to_pb(category: probe_robot::alarm::AlarmCategory) -> pb::AlarmCategory {
    use probe_robot::alarm::AlarmCategory as C;
    match category {
        C::Power => pb::AlarmCategory::Power,
        C::Drive => pb::AlarmCategory::Drive,
        C::SafetySensor => pb::AlarmCategory::SafetySensor,
        C::Communication => pb::AlarmCategory::Communication,
        C::Localization => pb::AlarmCategory::Localization,
        C::Payload => pb::AlarmCategory::Payload,
        C::System => pb::AlarmCategory::System,
        C::Other => pb::AlarmCategory::Other,
    }
}

fn bundle_ref(notice: &BundleNotice) -> BundleRef {
    BundleRef {
        kind: notice.kind.clone(),
        map: notice.map.clone(),
        hash: notice.hash.clone(),
    }
}

fn mode_to_pb(mode: RobotModeState) -> pb::OperatingMode {
    match mode {
        RobotModeState::Automatic => pb::OperatingMode::Automatic,
        RobotModeState::SemiAutomatic => pb::OperatingMode::SemiAutomatic,
        RobotModeState::Manual => pb::OperatingMode::Manual,
        RobotModeState::Maintenance => pb::OperatingMode::Maintenance,
        // Unknown, or a mode this build cannot name: not reported, which keeps the
        // robot out of work.
        _ => pb::OperatingMode::Unspecified,
    }
}

/// What the sensor of each slot reads, as reported.
fn slot_loads_to_pb(slots: &[(String, probe_robot::Load)]) -> Vec<pb::SlotLoad> {
    let slots = slots.iter().map(|(slot, load)| pb::SlotLoad {
        slot: slot.clone(),
        load: load_to_pb(load.reported()).into(),
    });
    slots.collect()
}

/// A layout slot as reported: present, and empty when the robot holds nothing
/// there.
fn slot(layout: Option<&BundleRef>) -> pb::LayoutSlot {
    pb::LayoutSlot {
        layout: layout.map(|l| pb::LayoutRef {
            map: l.map.clone(),
            hash: l.hash.clone(),
        }),
    }
}

/// `waypoint` as the end of the link a robot stands on, the link starting at
/// `from`: driven on along the link as drawn, forward along it where it draws no
/// rule, since a leg without one turns toward its end, and turning nowhere on
/// it, as a turn off a node is more dangerous than driving on or back.
pub(crate) fn joined(waypoint: &Waypoint, from: (f64, f64)) -> Waypoint {
    let attitude = match waypoint.leg.attitude {
        Attitude::Free => Attitude::Tangent { offset: 0.0 },
        drawn => drawn,
    };
    waypoint
        .clone()
        .with_leg(Leg {
            attitude,
            turn_at_start: false,
            ..waypoint.leg
        })
        .with_from(from.0, from.1)
}

/// A field reach as the state frame carries it, mm: rounded up, so the fleet
/// never reads the fields shorter than they are. Rounded to the micrometre
/// first, so a reach of exactly 0.81 m does not read as 811 mm off the float's
/// last bit. `None` for a reach that is not a finite number or does not fit; a
/// reach behind the body front reads as 0.
fn reach_mm(reach_m: f64) -> Option<u32> {
    let mm = ((reach_m * 1e6).round() / 1000.0).ceil();
    // Checked before `max`, which would read NaN as 0.
    if !(mm.is_finite() && mm <= f64::from(u32::MAX)) {
        return None;
    }
    // Range checked just above.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Some(mm.max(0.0) as u32)
}

/// The deviation limits the fleet sets, in the path follower's units: mm to m,
/// mrad to rad.
pub(crate) fn leg_deviation(limits: DeviationLimits) -> probe_robot::LegDeviation {
    probe_robot::LegDeviation {
        line_m: f64::from(limits.path_mm) / 1_000.0,
        heading_rad: f64::from(limits.heading_mrad) / 1_000.0,
    }
}

#[cfg(test)]
mod tests;
