//! The robot's work at an equipment port: the handshake executor driven by the
//! robot's own PIO module, drive and transfer device.
//!
//! [`PortWork`] is the whole decision, one cycle at a time and with no I/O: it
//! takes what the robot senses ([`Sensed`]) and says what the robot should do
//! ([`Commands`]). [`run`] carries that out against a running robot process every
//! [`CYCLE_MS`]. A simulated robot and a real one differ only in the devices
//! behind the process.
//!
//! # What the executor's orders become
//!
//! - **Where the robot docks** is the dock the layout draws ([`Dock`]): the
//!   contact node inside the equipment, the entry node in front of it and the
//!   links between them, judged against the robot model before anything moves
//!   ([`DockingModel::judge`]). A dock the robot cannot drive is refused.
//! - **Drive into the dock** runs the way in as its link draws it, precise and
//!   with the heading the robot holds in the dock: the robot turns, if at all,
//!   on the entry node before entering, and ends with the model's precise
//!   approach. A drive to a node ends near it rather than on it, so a robot that
//!   stopped off the entry node first drives a precise leg onto it. **Back to the
//!   entry node** is the way out, driven with the heading kept and no turn, so
//!   the robot never steers inside the equipment. A drive is done when the runtime
//!   reports the path completed, and a docking is judged against the docking
//!   tolerance there. A path the runtime refuses, never takes up, or drops
//!   without completing is a drive the robot could not carry out; a robot
//!   resting within the docking tolerance of the goal stands for a completion
//!   the robot missed, and with no tolerance nothing does.
//! - **The stage of work** goes to the runtime, which picks the safety scanner's
//!   field set for it: docking while the robot drives in, transfer from the moment
//!   it stands docked until it leaves (the equipment is inside its usual fields
//!   the whole time, whether or not a step moves the payload), undocking while it
//!   drives out.
//! - **Run the transfer device** starts the conveyor the way the payload goes:
//!   forward to take it, in reverse to hand it over. The conveyor stops itself at
//!   its goal; a conveyor that stops anywhere else, or faults, failed the transfer.
//!   A robot that works ports with the fork on its lift ([`Fork`]) instead sends
//!   the lift to the height it comes in at as the drive in starts, and to the
//!   height it works to on the transfer: up to take the payload, down to set it
//!   down. Leaving the entry node may wait for the lift, as the model says. A lift
//!   still short of its height within the contact node's arrival radius, or not
//!   there by the end of that wait, fails the drive in with the lift's own cause:
//!   the robot stays where it stands under `LIFT_HEIGHT_NOT_REACHED`. A transfer
//!   is done once the lift stands at its height and the robot's load sensor, when
//!   it has one, reads what the transfer is for; a lift that stops short of that
//!   height fails it the same way, whatever the load sensor reads.
//! - **Charge** asks for the robot's charge contactor closed or open. From the
//!   touch of the charger's contacts until it lets the robot go, the robot is
//!   held at the charger whatever its mode. People taking the robot out of
//!   automatic there stop the charge, which ends the usual way out short of the
//!   robot driving anywhere, as they move it now; a robot
//!   found outside the docking tolerance for [`MOVED_OFF_MS`] was pulled off the
//!   charger, and its charge ends at once with nothing driven. Without a docking
//!   tolerance that cannot be told, and the charger's own loss of contact ends the
//!   charge instead. A robot standing docked at the charger it is sent to charge
//!   at, as after a restart there, charges where it stands: the handshake runs from
//!   its first step, which waits for the charger's output off and the contactor
//!   open, and only the drive in is skipped.
//! - **A pick or drop given to a robot docked there already**, as a person has one that
//!   failed done over, comes out to the entry node first and starts from its first step
//!   ([`Executor::come_out_first`]): the fork's lift goes back to the height it comes in
//!   at, or the conveyor stands still, before the robot drives. One standing anywhere
//!   else inside the dock is refused ([`IN_THE_DOCK`]). What a robot left in a dock waits
//!   for before a drive out of it is [`LeftInDock`]'s to say, and where its payload has to
//!   be known holds for work given again there too: it is judged once the equipment is
//!   heard, and else the robot stands under `TRANSFER_LOAD_MISMATCH`.
//! - **A pick or drop to finish from midway** ([`EquipmentStep::midway`]) is worked where
//!   the robot stands docked ([`Executor::finish_midway`]): it neither drives in nor sends
//!   the fork's lift to the height it comes in at, and no payload sensor is asked where the
//!   payload starts from. One not docked within the tolerance is refused ([`MIDWAY_NOT_DOCKED`]).
//!   Where a conveyor works a port that trades no signals, a load sensor that reads the
//!   end before it runs leaves nothing to tell the end by: the robot stands under
//!   `TRANSFER_LOAD_MISMATCH`.
//! - **An emergency stop that takes a docked robot off its pick or drop** ends the work at
//!   once ([`Executor::leave`]): after the reset its lines would have the equipment go on
//!   with the payload.
//! - **A failure that leaves the robot in the dock** always stops it for a person, under
//!   `PIO_HALTED_IN_DOCK` where nothing else says why.
//! - **Equipment that trades no signals** leaves the robot's own payload sensors,
//!   where it has them, to check what the upstream says, each at its layer
//!   ([`TransferSensing`]): from the entry node before the drive in, and once the
//!   fork is in, before it lifts. A payload missing for a pick or a place taken
//!   for a drop fails the work there, before the payload moves: the robot stays at
//!   the entry node, or backs out without lifting. The robot's load sensor reading
//!   otherwise once the transfer is done stops it where it stands under
//!   `TRANSFER_LOAD_MISMATCH`, the payload's place unknown. A layer is read once
//!   the robot has stood at it for [`SENSE_SETTLE_MS`], and a sensor that talks and
//!   still cannot tell by [`SENSE_WAIT_MS`] fails the work as the robot's own action;
//!   one fallen silent is waited for under its comm-loss alarm.
//!
//! # The robot off automatic
//!
//! The runtime refuses a path off automatic and stands on the one it drives, going on
//! once the robot is back. So a drive ordered meanwhile is not sent, and one refused as
//! the switch turned is sent again: neither is a drive the robot could not carry out.
//! People turning the switch have every motor of the robot, the fork's lift on the way in
//! among them, which stops for them and is brought back to its height before the robot
//! drives on. What a transfer does then is the executor's to say
//! ([`probe_handshake::executor`]).
//!
//! See ADR-018 and ADR-085.

use crate::deck::{Deck, DeckSlot};
use crate::dock_marker::DockMarker;
use crate::layout_store::Dock;
use std::sync::PoisonError;

use probe_device::PioSample;
use probe_fleet_interface::equipment::dock_refusal::{
    CANNOT_DRIVE_ENTRY, DEVICE_MOVES, LIFT_BETWEEN, PAYLOAD_BETWEEN, TRANSFER_SIDE_AWAY,
};
use probe_fleet_interface::equipment::{
    DockTolerance, EquipmentStep, HandshakeFailure, TransferDirection,
};
use probe_fleet_interface::types::LoadAboard;
use probe_fleet_interface::{AnnouncedDrive, Kinematics};
use probe_handshake::{
    ActionFailure, DriveTo, Event, Executor, Inputs, Mode, Phase, Plan, Progress, Report,
    StepAction, TransferCommand, dispatch,
};
use probe_math::angle::delta_theta;
use probe_robot::alarm::PioRun;
use probe_robot::path_follower::NODE_PRECISE_M;
use probe_robot::runtime::RuntimeEvent;
use probe_robot::self_check::{CheckItem, CheckOccasion, CheckStep, SelfCheck, StepState};
use probe_robot::steer_check::{SteerOutcome, SteerUnconfirmed};
use probe_robot::types::{Attitude, KinematicsModel, Leg, Pose, TransferSide, Waypoint};
use probe_robot::{
    ActiveAlarms, AlarmCode, AlarmTable, LegTuning, PathFollower, RobotRunState, WorkStage,
};
use probe_runtime::attachment_runtime::{Answered, AttachmentCommand, AttachmentEnds};
use probe_runtime::config::ForkSection;
use probe_runtime::control_runtime::RuntimeMode;
use probe_runtime::control_thread::{ControlCommand, DutySample, MotionSample};
use probe_runtime::pio_binding::{PioCommand, PioHandle, PioHeard};
use probe_runtime::teleop::AttachmentAction;
use probe_runtime::teleop_interlock::AttachmentSnapshot;
use probe_runtime::write_turn::WriteTurn;
use probe_runtime::{AsyncHandle, ChargeContactor, ControlSender, DataStore, PayloadReading};
use probe_world::DEFAULT_NODE_ARRIVAL_RADIUS_M;
use probe_world::protocol::PinnedProtocol;
use tokio::sync::{broadcast, watch};
use uuid::Uuid;

/// How often the executor runs, in ms.
pub const CYCLE_MS: u64 = 20;
/// A PIO module whose read count stands still this long has fallen silent, in ms.
pub const PIO_SILENT_MS: u64 = probe_runtime::process::DEVICE_STALE_MS as u64;
/// How long the runtime takes a path up within on a host that keeps up, in ms;
/// past it the wait is logged, not ended. The runtime refuses a path it will not
/// drive with an event of its own, and a command held behind a full ring is not
/// lost, so a path not taken up is only late.
pub const DRIVE_TAKE_UP_MS: u64 = 1_000;
/// How long the transfer device, once it has taken up the run, may take to show it
/// running before a stopped device is judged, in ms. A run whose sensor already reads
/// its goal never starts: the lift's height or the robot's load sensor then tells
/// whether it got there, and a device stopped without either is no transfer done.
pub const TRANSFER_START_MS: u64 = 500;
/// How long the transfer device may take to take up a command before its silence
/// fails what waits on it, in ms: its task takes commands up every cycle, a few tens
/// of ms.
pub const DEVICE_ANSWER_MS: u64 = 1_000;
/// How long a conveyor told to stop may go on running before the robot gives up driving
/// out of the dock with it, in ms.
pub const DEVICE_STOP_MS: u64 = 5_000;
/// How long a robot held at a charger may stand outside the docking tolerance
/// before it counts as pulled off the charger, in ms: longer than the pose
/// estimate jumps.
pub const MOVED_OFF_MS: u64 = 1_000;
/// How long a payload sensor's layer is read only after the robot stands at it, in
/// ms: a sensor reads at its own rate, and its first readings may be of where the
/// robot came from.
pub const SENSE_SETTLE_MS: u64 = 200;
/// How long a payload sensor that talks may go on not telling before the work fails,
/// in ms. One fallen silent is waited for: its comm-loss alarm stands meanwhile.
pub const SENSE_WAIT_MS: u64 = 1_000;
/// How long the check after a charge waits for the charge contactor to read open
/// with its auxiliary contact agreeing, in ms: longer than a contactor bank takes to
/// debounce its auxiliary contact.
pub const CONTACTOR_CHECK_MS: u64 = 1_000;
/// How long past its own limit the runtime may go quiet on the check of the steering
/// after a charge, neither taking it nor counting it on, before it counts as
/// unconfirmed, in ms: a runtime that ticks reports it every control tick.
pub const STEER_REPORT_WAIT_MS: u64 = 1_000;

/// What the robot senses on one cycle.
#[derive(Debug, Clone, Copy)]
pub struct Sensed<'a> {
    /// Monotonic time, in ms.
    pub now_ms: u64,
    /// What the PIO module last heard.
    pub pio: PioHeard,
    /// The load sensor of the slot the payload moves through, or `None` when it has none.
    pub own_load: Option<bool>,
    /// That of the slot the robot's last work in the dock it stands in was for: the same
    /// one, but on a robot of several slots.
    pub left_load: Option<bool>,
    /// The robot's other slots hold what the fleet says they do. See
    /// [`Deck::agrees_beside`].
    pub others_agree: bool,
    /// Where the robot stands.
    pub pose: Pose,
    /// What the robot's runtime is doing.
    pub duty: DutySample,
    /// Paths the runtime reported completed since the last cycle.
    pub completed: &'a [Uuid],
    /// Paths the runtime refused, or dropped at a leg it cannot drive, since the
    /// last cycle.
    pub dropped: &'a [Uuid],
    /// Of `dropped`, those that missed a precise stop whose waypoint leaves the miss
    /// to this work to retry.
    pub missed: &'a [Uuid],
    /// Paths the runtime let go for a stop since the last cycle.
    pub stopped: &'a [Uuid],
    /// The transfer device's mode, or `None` when the robot has none.
    pub transfer_device: Option<RuntimeMode>,
    /// The commands the transfer device had taken up when it reported its mode, read
    /// with it, or `None` when it counts none. See ADR-108.
    pub transfer_answers: Option<Answered>,
    /// The lift's height above its down end-stop in mm, when the robot has a lift
    /// that reports one.
    pub lift_mm: Option<i32>,
    /// The robot's charge contactor reads closed (`true`) or open; `None` when the
    /// robot has none.
    pub charge_contactor: Option<bool>,
    /// Whether the charge contactor reads open with its auxiliary contact agreeing:
    /// `Some(false)` when the auxiliary contact reports otherwise, `None` when it
    /// says nothing or the robot has no charge contactor.
    pub charge_open: Option<bool>,
    /// A raised alarm on which the robot ends a charge itself
    /// ([`AlarmTable::stops_charge`]).
    pub stops_charge: Option<AlarmCode>,
    /// The payload sensor looking from the entry node.
    pub before_entry: Layer,
    /// The payload sensor reading once the fork is in, before it lifts.
    pub before_lift: Layer,
    /// The robot's link has left the task the handshake is for, to an emergency
    /// stop: nothing of the handshake may move the robot or its payload any more.
    pub left: bool,
}

/// What the robot should do after one cycle.
#[derive(Debug, Clone, PartialEq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is a separate word to a separate part of the robot"
)]
pub struct Commands {
    /// The peer and lines for the PIO module.
    pub pio: PioCommand,
    /// The payload is moving: the safety thread stops the robot if the PIO link drops.
    pub transferring: bool,
    /// The payload was moving when the handshake failed: raise the emergency.
    pub transfer_fault: bool,
    /// The fork's lift stood short of its height: raise `LIFT_HEIGHT_NOT_REACHED`.
    pub lift_short: bool,
    /// Without signals, the payload is not where the transfer should have left it,
    /// or no one knows where: raise `TRANSFER_LOAD_MISMATCH`.
    pub load_mismatch: bool,
    /// A step outlasted its time: raise that step's timeout alarm, by its number.
    pub stage_timeout: Option<u16>,
    /// Without signals, a pick found no payload at the port before the robot drove
    /// in or lifted: raise `PAYLOAD_ABSENT_AT_PORT`.
    pub payload_absent: bool,
    /// The handshake ended off the dock, its PIO lines dropped, after a step timed
    /// out or a pick found no payload: settle those alarms.
    pub settle_timeouts: bool,
    /// The equipment pauses the step under way: raise `EQUIPMENT_PAUSED`.
    pub equipment_paused: bool,
    /// A step timed out and the handshake ended with the robot still in the dock:
    /// raise `PIO_HALTED_IN_DOCK`.
    pub halted_in_dock: bool,
    /// A person moved the robot off the way it drives at the equipment: raise
    /// `PATH_DEVIATION`, which stops it where it is until a person resets it.
    pub moved_off_way: bool,
    /// The charge contactor stays closed for want of the charger's output read off:
    /// raise `CHARGER_OUTPUT_NOT_OFF` while it does.
    pub charger_live: bool,
    /// A path to start.
    pub navigate: Option<(Uuid, Vec<Waypoint>)>,
    /// Stop a path the work gave up on, in progress or still queued. It is sent
    /// ahead of [`navigate`](Self::navigate), so it never stops this cycle's new path.
    pub cancel_navigation: bool,
    /// A command for the transfer device.
    pub transfer: Option<AttachmentCommand>,
    /// What the fork's lift and the robot waiting for it should do.
    pub fork: ForkCommand,
    /// The stage of work the step's action puts the robot in.
    pub stage: Option<WorkStage>,
    /// The handshake is over: done, or failed as the Fleet reads it.
    pub finished: Option<Result<(), HandshakeFailure>>,
    /// What the robot's charge contactor and its hold at a charger should be.
    pub charger: ChargerCommand,
    /// What the check after a charge found, on the cycle it found it.
    pub contactor_check: Option<ContactorCheck>,
    /// Ask the runtime to check the steering: the run stands where it leaves.
    pub check_steering: bool,
    /// What the check of the steering after a charge found, on the cycle it found it.
    pub steer_check: Option<SteerOutcome>,
}

/// What the fork's part asks of the robot on one cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ForkCommand {
    /// Send the lift to this height in mm: the drive in has begun.
    pub lift: Option<i32>,
    /// Hold the robot still on its path: it waits at the entry node for the lift.
    pub hold: bool,
    /// Stop the lift where it stands: the drive in failed on it, and the robot
    /// stays where it is.
    pub stop: bool,
}

/// What a charge asks of the robot on one cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChargerCommand {
    /// Ask for the charge contactor closed.
    pub close: bool,
    /// The charger's contacts may be out against the robot: hold it still.
    pub hold: bool,
}

/// Who stopped a charge before the charger ended it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChargeStop {
    /// The fleet cancelled the task.
    Fleet,
    /// People at the robot took it out of automatic.
    Person,
    /// The robot's safety policy, on this alarm.
    Robot(AlarmCode),
}

/// What the check after a charge found of the charge contactor. See ADR-090.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContactorCheck {
    /// It read open with its auxiliary contact agreeing.
    Passed,
    /// By the check's time it did not: `CONTACTOR_AUX_FEEDBACK_MISMATCH` stands
    /// until a person resets, and the robot stays on the charger. A bank fallen
    /// silent fails it too, its last report standing and its comm-loss alarm beside
    /// the failure: a contactor not seen open is never let go as unconfirmed.
    Failed,
    /// By the check's time its auxiliary contact had said nothing:
    /// `CONTACTOR_OPEN_UNCONFIRMED` stands, and the robot goes on.
    Unconfirmed,
}

/// The check of the charge contactor after a charge.
#[derive(Debug, Clone, Copy, Default)]
struct ContactorWatch {
    /// The run has asked for the contactor closed.
    closed: bool,
    /// Since when the run has asked for it open again, in ms.
    opened_at: Option<u64>,
    /// What the check found.
    found: Option<ContactorCheck>,
}

impl ContactorWatch {
    /// Whether the robot waits on the charger for the check: the contactor was
    /// closed, and the check has found nothing yet.
    ///
    /// A failure is not waited on: the charge ends at once, and the stay set at
    /// the failure keeps the robot on the charger while its alarm comes.
    fn holds(&self) -> bool {
        self.closed && self.found.is_none()
    }
}

/// The check of the steering after a charge: standing still on the charger, once
/// the charger has let the robot go and the run would leave. See ADR-090.
#[derive(Debug, Clone, Copy)]
struct SteerWatch {
    /// The longest the runtime's check takes, in ms.
    limit_ms: u64,
    /// How far the charge has got.
    charge: ChargeSeen,
    /// Not run: the contactor's check failed, and the robot stays on the charger.
    skipped: bool,
    /// The round the runtime's checks read when this one was asked for, and since
    /// when, in ms.
    asked: Option<(u32, u64)>,
    /// How long the runtime last reported the check under way, and when that report
    /// last grew, in ms.
    heard: Option<(u64, u64)>,
    /// How long the runtime last reported the check under way and the longest it may
    /// take, both on the runtime's clock, in ms: what the check's progress shows.
    shown: Option<(u64, u64)>,
    found: Option<SteerOutcome>,
}

impl SteerWatch {
    const fn new(limit_ms: u64) -> Self {
        Self {
            limit_ms,
            charge: ChargeSeen::Before,
            skipped: false,
            asked: None,
            heard: None,
            shown: None,
            found: None,
        }
    }

    /// Whether the robot waits on the charger for the check, as
    /// [`ContactorWatch::holds`] does for the contactor's.
    fn holds(&self) -> bool {
        self.charge != ChargeSeen::Before && !self.skipped && self.found.is_none()
    }

    /// Follows the charge from what the run asks of the contactor this cycle.
    fn observe(&mut self, close: bool) {
        self.charge = match (self.charge, close) {
            (_, true) => ChargeSeen::Charging,
            (ChargeSeen::Charging, false) => ChargeSeen::Over,
            (seen, false) => seen,
        };
    }
}

/// How far a charge has got, as the steering's check after it follows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChargeSeen {
    /// The run has not asked for the contactor closed.
    Before,
    /// It asks for it closed: there is a charge.
    Charging,
    /// It asked for it open again: the charge is over.
    Over,
}

/// How a charge in progress is watched.
#[derive(Debug, Clone, Copy, Default)]
struct ChargeWatch {
    /// The charger's contacts may be out, as of the last cycle.
    at_charger: bool,
    /// Since when the robot has stood outside the docking tolerance there.
    off_dock_since: Option<u64>,
    stopped: Option<ChargeStop>,
    /// The robot was pulled off the charger.
    moved_off: bool,
}

/// What the robot senses of a port's payload ahead of a transfer without signals,
/// layer by layer: `None` for a layer it has no sensor for. What the fork's own
/// load sensor reads once the payload is lifted is the transfer device's. See
/// ADR-085.
#[derive(Debug, Clone, Default)]
pub struct TransferSensing {
    /// From the entry node, before the robot goes in: a distance sensor, a camera,
    /// a scanner at the fork's tip.
    pub before_entry: Option<PayloadReading>,
    /// Once the fork is in, before it lifts: a switch at the fork's root, the depth
    /// it went in.
    pub before_lift: Option<PayloadReading>,
}

/// What one layer of a robot's payload sensing reads on a cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Layer {
    /// The robot has no sensor at this layer: the upstream's word stands.
    #[default]
    Unfitted,
    /// Its sensor talks and cannot tell.
    Unread,
    /// Its sensor has fallen silent: its comm-loss alarm stands, and the work waits
    /// for it to talk again rather than failing for a late device.
    Silent,
    /// Its sensor finds a payload (`true`) or none.
    Reads(bool),
}

impl Layer {
    /// The layer `reading` gives, `None` for a layer without a sensor.
    fn of(reading: Option<&PayloadReading>) -> Self {
        reading.map_or(Self::Unfitted, |reading| {
            if reading.silent() {
                Self::Silent
            } else {
                reading.payload().map_or(Self::Unread, Self::Reads)
            }
        })
    }
}

/// What a payload sensor's finding means for the order it was read for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    /// Carry the order out.
    Go,
    /// Read again next cycle.
    Wait,
    /// Fail the order so.
    Fail(ActionFailure),
}

/// A drive order being carried out.
#[derive(Debug, Clone, Copy)]
struct Drive {
    order: u32,
    to: DriveTo,
    path: Uuid,
    since: u64,
    /// How far the runtime has taken the path up.
    take_up: TakeUp,
    /// The path was sent and the runtime has not been seen to end it: it may run,
    /// or wait in the command queue to run later. Sending a path succeeds once it
    /// is queued, so a path not seen yet is no path not sent.
    may_run: bool,
    progress: Progress,
}

impl Drive {
    /// Whether its path was let go for a robot off automatic, to be ordered anew once it is
    /// back: not one that has failed since.
    fn waits_for_automatic(&self) -> bool {
        self.take_up == TakeUp::OffAutomatic && self.progress == Progress::Running
    }
}

/// How far the runtime has taken a drive's path up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TakeUp {
    /// Sent, not taken up yet; or a drive with no path.
    Sent,
    /// Not taken up within [`DRIVE_TAKE_UP_MS`], which is logged; still waited for.
    LateTold,
    /// Taken up.
    TakenUp,
    /// Refused for the switch, turned while the path waited in the command queue: the
    /// robot never set off on it, and it is sent again on automatic.
    OffAutomatic,
}

/// A transfer order being carried out.
#[derive(Debug, Clone, Copy)]
struct Transfer {
    order: u32,
    command: TransferCommand,
    since: u64,
    started: bool,
    /// The handshake has been told the device runs. Until then the transfer is not
    /// judged, so the handshake never learns of a failure of a device it was never
    /// told runs and takes the payload for unmoved.
    reported: bool,
    /// The turn the order's command went to the device as, once sent: the device's
    /// reports count for the transfer only once they answer it. See ADR-108.
    asked: Option<WriteTurn>,
    progress: Progress,
}

/// One handshake at one port. See the module documentation.
#[derive(Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is a separate fact about the one handshake"
)]
pub struct PortWork {
    executor: Executor,
    /// The plan the executor runs.
    plan: Plan,
    protocol: PinnedProtocol,
    receive: bool,
    way: Way,
    tolerance: Option<DockTolerance>,
    /// The payload stands part way already. See [`EquipmentStep::midway`].
    midway: bool,
    drive: Option<Drive>,
    transfer: Option<Transfer>,
    /// The robot stands docked: the docking drive is done and no drive out has
    /// begun.
    docked: bool,
    /// See [`PortWork::on_dock`].
    on_dock: bool,
    /// The robot has stood in the dock since this work began.
    stayed: bool,
    /// People had the robot, or it did not know its place, since it last set off by
    /// itself: it may stand elsewhere in the dock than its drives left it, or out of it.
    handled: bool,
    /// The PIO module's read count and when it last moved.
    reads: (u64, u64),
    events: Vec<Event>,
    /// `None` for work that moves a payload.
    charge: Option<ChargeWatch>,
    /// `None` unless the robot checks its charge contactor after this charge.
    contactor_check: Option<ContactorWatch>,
    /// `None` unless the robot checks its steering after this charge.
    steer_check: Option<SteerWatch>,
    /// The run stood where it leaves, held there, on the last cycle.
    departing: bool,
    /// A step of this handshake has timed out.
    timed_out: bool,
    /// The drive under way ended with the robot moved off it, not yet reported for
    /// the alarm.
    moved_off_way: bool,
    /// An alarm of this handshake has stopped the robot for a person.
    said: bool,
    /// Where the payload was as the handshake failed; `None` until it does.
    failed_in: Option<Phase>,
    /// The slot has a load sensor of its own. See [`DockingModel::senses_load`].
    senses_load: bool,
    /// The slot it is for; `None` on a robot that carries one payload.
    slot: Option<String>,
    /// The drive out was let go before the robot set off, and is yet to be ordered anew: its
    /// fields stay those of the drive, as whoever has the robot may drive it out.
    kept_from_leaving: bool,
    /// The robot, to come out of the dock first, was kept in it for its payload.
    kept_in: bool,
    /// What the robot's last work left hanging in the dock this work begins in, and what the
    /// fleet says is aboard for it; `None` when nothing may. See
    /// [`goes_on_from`](Self::goes_on_from).
    hangs: Option<(LeftInDock, LoadAboard)>,
    /// The heights that work left the fork's lift to drive out at, until this one moves it.
    left_lift: Option<LiftHeights>,
    /// The work ended well.
    done: bool,
    /// The dock, as the layout draws it.
    drawn: Dock,
    /// Where the robot stood as this work began, `(x, y)`, in front of the dock or in
    /// it, or the entry node once it has driven out to it.
    began: (f64, f64),
    /// See [`Ended::turned_back`].
    turned_back: bool,
    /// `None` unless the robot moves the payload with the fork on its lift.
    fork: Option<ForkWork>,
    /// The lift height to send as the drive in starts, in mm.
    lift: Option<i32>,
    /// `None` when the equipment trades signals with the robot.
    unsignalled: Option<Unsignalled>,
    /// The turn the last command this work sent the transfer device went as, and
    /// when: its reports count only once they answer it. See ADR-108.
    device_asked: Option<(WriteTurn, u64)>,
}

/// The robot's own checks at equipment that trades no signals.
#[derive(Debug, Clone, Copy, Default)]
struct Unsignalled {
    /// The order whose payload sensor layer is being read, and since when.
    reading: Option<(u32, u64)>,
    /// A load reading otherwise than the transfer, not yet reported for the alarm.
    mismatch: bool,
    /// A pick found no payload at the port, not yet reported for the alarm.
    absent: bool,
    /// Its alarm waits for the handshake to end at the entry node to settle.
    absent_unsettled: bool,
}

/// The fork's part in one handshake.
#[derive(Debug, Clone, Copy)]
struct ForkWork {
    fork: Fork,
    /// The lift height the robot comes in at, in mm.
    come_in_mm: i32,
    /// The lift height the transfer works to, in mm.
    work_mm: i32,
    /// The robot has left the entry node on the drive in.
    under_way: bool,
    /// Since when the robot has waited at the entry node for the lift.
    waiting_since: Option<u64>,
    /// It is held on its path for the lift, there or after people let go of it.
    holding: bool,
    /// People took the robot over on the drive in, and the lift with it.
    let_go: LetGo,
    /// The robot is on its way out of the dock. See [`PortWork::watch_way_out`].
    way_out: Option<WayOut>,
    /// The one height the lift may drive out of the dock at, in mm: the one the robot set off
    /// with, or its transfer left it at when people had it before that. `None` before either.
    leaves_at: Option<i32>,
    /// Where the lift stood short of its height, not yet reported for the alarm.
    short: Option<Shortfall>,
}

/// What people taking the robot over did to the fork's lift on the drive in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LetGo {
    /// Nothing: it goes to its height as the robot drives.
    No,
    /// They have the robot, and the lift is yet to be told to stop.
    Stopping,
    /// They have the robot, the lift stopped.
    Stopped,
    /// The robot is back on automatic, held where it stands until the lift, which they
    /// may have moved, is at its height again.
    Returning,
}

/// A fork's lift on the drive out of the dock.
#[derive(Debug, Clone, Copy)]
struct WayOut {
    /// The drive's order.
    order: u32,
    /// Where the lift stood as the robot set off, in mm; `None` where it was not read.
    set_off_mm: Option<i32>,
    /// People have had the robot since, and the lift with it.
    people_had_it: bool,
}

/// Where a fork's lift was found short of its height.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shortfall {
    /// On the drive in: the robot stays where it is, and so does the lift.
    WayIn,
    /// On the transfer or on the drive out after people had it, where the lift has stopped
    /// already.
    Transfer,
}

impl ForkWork {
    fn at(&self, lift_mm: Option<i32>, height_mm: i32) -> bool {
        lift_mm.is_some_and(|mm| (mm - height_mm).abs() <= self.fork.tolerance_mm)
    }

    fn heights(&self) -> LiftHeights {
        LiftHeights {
            low: self.come_in_mm.min(self.work_mm),
            high: self.come_in_mm.max(self.work_mm),
            close: self.fork.tolerance_mm,
        }
    }

    /// The heights the lift may drive out of the dock at.
    fn leaves(&self) -> LiftHeights {
        self.leaves_at.map_or_else(
            || self.heights(),
            |mm| LiftHeights::only(mm, self.fork.tolerance_mm),
        )
    }
}

/// The two heights a fork's lift stands at in a port, coming in and with its work done, in mm;
/// one and the same for a fork that may leave at that one alone.
#[derive(Debug, Clone, Copy)]
struct LiftHeights {
    low: i32,
    high: i32,
    /// How close counts.
    close: i32,
}

impl LiftHeights {
    /// The height `mm` alone.
    const fn only(mm: i32, close: i32) -> Self {
        Self {
            low: mm,
            high: mm,
            close,
        }
    }

    const fn is_one(&self) -> bool {
        self.low == self.high
    }

    /// Whether a lift at `mm` stands at one of the heights. Anywhere else, between them or
    /// beyond, the fork may touch the payload, the port or what is above and below it.
    const fn stands_at(&self, mm: i32) -> bool {
        (mm - self.low).abs() <= self.close || (mm - self.high).abs() <= self.close
    }

    /// Whether a lift at `mm` stands in the level of the port they are of.
    const fn holds(&self, mm: i32) -> bool {
        mm >= self.low - self.close && mm <= self.high + self.close
    }
}

impl PortWork {
    /// The handshake `step` asks for, begun at `now_ms` with the robot standing at
    /// `at` in front of `dock`; `None` when the robot runs no handshake
    /// at the port. The port's docking tolerance wins over the robot model's; with
    /// neither, a docking is not judged.
    ///
    /// # Errors
    /// Why the protocol cannot run or the robot cannot dock, for the robot to
    /// refuse the task with before anything has moved.
    pub fn start(
        step: &EquipmentStep,
        at: Pose,
        dock: &Dock,
        model: &DockingModel,
        now_ms: u64,
    ) -> Result<Option<Self>, String> {
        let plan = match dispatch::plan_for(step) {
            Ok(Some(plan)) => plan,
            Ok(None) => return Ok(None),
            Err(e) => return Err(format!("equipment.protocol: {e}")),
        };
        let Some(protocol) = step.protocol.clone() else {
            return Ok(None);
        };
        let signalled = plan.signalled();
        let mut executor =
            Executor::new(plan.clone(), now_ms).map_err(|e| format!("equipment.protocol: {e}"))?;
        if step.midway {
            model.judge_midway(step, dock, at)?;
        }
        let mut way = Way::through(dock, at, model, step.direction.is_none())?;
        if step.midway {
            (way.comes_out, way.in_place) = (false, true);
            executor.finish_midway();
        }
        if step.already_docked && !step.midway {
            model.judge_docked(step, dock, at)?;
            (way.comes_out, way.in_place) = (false, true);
            executor.start_docked();
        }
        if way.comes_out {
            executor.come_out_first();
        }
        let fork = match (model.fork, step.direction) {
            (Some(fork), Some(direction)) => {
                let surface = step.contact_offset.ok_or(NO_OFFSET)?.z_mm;
                let (come_in_mm, work_mm) =
                    fork.heights(surface, direction == TransferDirection::Receive)?;
                Some(ForkWork {
                    fork,
                    come_in_mm,
                    work_mm,
                    under_way: false,
                    waiting_since: None,
                    holding: false,
                    let_go: LetGo::No,
                    way_out: None,
                    leaves_at: None,
                    short: None,
                })
            }
            _ => None,
        };
        let in_dock = way.in_place || way.comes_out;
        Ok(Some(Self {
            executor,
            plan,
            protocol,
            receive: step.direction == Some(TransferDirection::Receive),
            way,
            tolerance: step.dock_tolerance.or(model.tolerance),
            midway: step.midway,
            drive: None,
            transfer: None,
            docked: in_dock,
            on_dock: in_dock,
            stayed: in_dock,
            handled: false,
            reads: (0, now_ms),
            events: Vec::new(),
            charge: step.direction.is_none().then(ChargeWatch::default),
            contactor_check: None,
            steer_check: None,
            departing: false,
            timed_out: false,
            moved_off_way: false,
            said: false,
            failed_in: None,
            senses_load: model.senses_load,
            slot: step.slot.clone(),
            kept_in: false,
            kept_from_leaving: false,
            hangs: None,
            left_lift: None,
            done: false,
            drawn: dock.clone(),
            began: (at.x, at.y),
            turned_back: false,
            fork,
            lift: None,
            unsignalled: (!signalled).then(Unsignalled::default),
            device_asked: None,
        }))
    }

    /// Stops the charge early, if this work charges. The robot drives itself out for
    /// the fleet, and nowhere for people. The first to stop it is who stopped it, as
    /// reported; people taking the robot over later still keep it from driving out.
    /// See [`Executor::stop_charge`].
    pub fn stop_charge(&mut self, by: ChargeStop) {
        let Some(watch) = &mut self.charge else {
            return;
        };
        let first = watch.stopped.is_none();
        if first {
            watch.stopped = Some(by);
        }
        match by {
            ChargeStop::Person => self.executor.stop_charge_for_people(),
            ChargeStop::Fleet | ChargeStop::Robot(_) if first => self.executor.stop_charge(),
            ChargeStop::Fleet | ChargeStop::Robot(_) => {}
        }
    }

    /// Has the work end with the robot docked, without the drive out. See
    /// [`Executor::stay_docked`].
    pub fn stay_docked(&mut self) {
        self.executor.stay_docked();
    }

    /// Has the robot check its charge contactor once the charge has opened it, on
    /// the charger before it drives out or stays there: the run waits until the
    /// check has found what it finds. Asked again, it goes on with the check it has.
    /// Changes nothing in a run that moves a payload. See ADR-090.
    pub fn check_contactor_after_charge(&mut self) {
        if self.charge.is_some() {
            self.contactor_check
                .get_or_insert_with(ContactorWatch::default);
        }
    }

    /// Has the robot check its steering once the charge is over, standing on the
    /// charger where the run would leave: the runtime's check, which takes at most
    /// `limit_ms`, turns each steering wheel either way and back. The run waits until
    /// it has found what it finds; a failure keeps the robot on the charger. It does
    /// not run once the contactor's check has failed, the robot staying there anyway,
    /// and it finds nothing for a charge people stopped. Asked again, it goes on with
    /// the check it has. Changes nothing in a run that moves a payload. See ADR-090.
    pub fn check_steering_after_charge(&mut self, limit_ms: u64) {
        if self.charge.is_some() {
            self.steer_check.get_or_insert(SteerWatch::new(limit_ms));
        }
    }

    /// The runtime could not be asked to check the steering: it finds nothing.
    pub fn steering_refused(&mut self) {
        if let Some(watch) = &mut self.steer_check
            && watch.found.is_none()
        {
            watch.found = Some(SteerOutcome::Unconfirmed(SteerUnconfirmed::Interrupted));
        }
    }

    /// Whether to ask the runtime for the steering check on this cycle, and what the
    /// check finds, if it finds it now: once the run stood where it leaves on the
    /// last cycle, held there, the contactor's check done and not failed, it asks;
    /// then it reads the runtime's report of a later round than the one it saw as it
    /// asked. A failure keeps the robot on the charger.
    ///
    /// The runtime bounds the check in its own time, the start warning before the
    /// turns included, and its ticks may come slower than this cycle's clock on a
    /// loaded host: so the check is waited for as long as the runtime's report of it
    /// keeps growing. Only a runtime quiet on it, not taking it or no longer counting
    /// it, for the check's limit and [`STEER_REPORT_WAIT_MS`] leaves it unconfirmed:
    /// slow is not unconfirmed.
    fn judge_steer(&mut self, sensed: &Sensed<'_>) -> (bool, Option<SteerOutcome>) {
        let contactor = self.contactor_check;
        let people = self.stopped() == Some(ChargeStop::Person);
        let Some(watch) = &mut self.steer_check else {
            return (false, None);
        };
        let now = sensed.now_ms;
        if watch.charge == ChargeSeen::Before || watch.found.is_some() || watch.skipped {
            return (false, None);
        }
        let found = match watch.asked {
            None => {
                if contactor.is_some_and(|c| c.found == Some(ContactorCheck::Failed)) {
                    watch.skipped = true;
                    return (false, None);
                }
                if !self.departing || contactor.is_some_and(|c| c.holds()) {
                    return (false, None);
                }
                if !people {
                    watch.asked = Some((sensed.duty.steer_check.round, now));
                    return (true, None);
                }
                SteerOutcome::Unconfirmed(SteerUnconfirmed::Interrupted)
            }
            Some((round, since)) => {
                let report = sensed.duty.steer_check;
                let taken = report.round != round;
                if let Some(found) = report.outcome.filter(|_| taken) {
                    found
                } else {
                    let grew = watch
                        .heard
                        .map_or(report.elapsed_ms > 0, |(ms, _)| report.elapsed_ms > ms);
                    if taken && grew {
                        watch.heard = Some((report.elapsed_ms, now));
                    }
                    if taken {
                        watch.shown = Some((report.elapsed_ms, report.limit_ms));
                    }
                    let quiet_since = watch.heard.map_or(since, |(_, at)| at);
                    if now.saturating_sub(quiet_since) <= watch.limit_ms + STEER_REPORT_WAIT_MS {
                        return (false, None);
                    }
                    SteerOutcome::Unconfirmed(SteerUnconfirmed::Interrupted)
                }
            }
        };
        watch.found = Some(found);
        if let SteerOutcome::Failed { .. } = found {
            self.executor.stay_docked();
        }
        (false, Some(found))
    }

    /// What the check after a charge finds on this cycle, if it finds it now. The
    /// contactor read open with its auxiliary contact agreeing passes at once; by the
    /// check's time anything else fails, or is unconfirmed while the contact says
    /// nothing. A contact still moving disagrees for a moment, so nothing fails
    /// sooner. A failure keeps the robot on the charger.
    fn judge_contactor(&mut self, sensed: &Sensed<'_>) -> Option<ContactorCheck> {
        let check = self.contactor_check.as_mut()?;
        let opened_at = check.opened_at.filter(|_| check.found.is_none())?;
        let now = sensed.now_ms;
        let found = match sensed.charge_open {
            Some(true) => ContactorCheck::Passed,
            _ if now.saturating_sub(opened_at) < CONTACTOR_CHECK_MS => return None,
            Some(false) => ContactorCheck::Failed,
            None => ContactorCheck::Unconfirmed,
        };
        check.found = Some(found);
        if found == ContactorCheck::Failed {
            self.executor.stay_docked();
        }
        Some(found)
    }

    /// The check after a charge at `now_ms`, from the cycle the charge asked its
    /// contactor open; `None` before that, and for a charge that never closed it or a
    /// run that does not check. It runs against [`CONTACTOR_CHECK_MS`], and is over
    /// once it has found what it finds. See ADR-090.
    ///
    /// The steering's check follows the contactor's, waiting from the charge's end
    /// until the run would leave; one not run as the contactor failed is not shown.
    #[must_use]
    pub fn after_charge_check(&self, now_ms: u64) -> Option<SelfCheck> {
        let contactor = self.contactor_step(now_ms);
        let steer = self.steer_step(now_ms);
        if contactor.is_none() && steer.is_none() {
            return None;
        }
        let mut out = SelfCheck::new(CheckOccasion::AfterCharge);
        out.finished = true;
        for (step, done) in [contactor, steer].into_iter().flatten() {
            out.push(step);
            out.finished &= done;
        }
        Some(out)
    }

    /// The steering's step of the check after a charge, and whether it is over.
    fn steer_step(&self, now_ms: u64) -> Option<(CheckStep, bool)> {
        use probe_robot::alarm::codes::{STEER_CHECK_FAILED, STEER_CHECK_UNCONFIRMED};
        let watch = self
            .steer_check
            .filter(|w| w.charge == ChargeSeen::Over && !w.skipped)?;
        let item = CheckItem::SteerDirection;
        let step = match (watch.found, watch.asked) {
            (None, None) => CheckStep::new(item, StepState::Waiting),
            // Taken up, it shows on the runtime's clock against the runtime's bound,
            // its start warning included; asked and not yet taken, on this cycle's
            // clock against the wait for the runtime to take it.
            (None, Some((_, since))) => {
                let (elapsed, limit) = watch.shown.unwrap_or((
                    now_ms.saturating_sub(since),
                    watch.limit_ms + STEER_REPORT_WAIT_MS,
                ));
                CheckStep::new(item, StepState::Running).timed(elapsed, limit)
            }
            (Some(SteerOutcome::Passed), _) => CheckStep::new(item, StepState::Passed),
            (Some(SteerOutcome::Failed { .. }), _) => {
                CheckStep::new(item, StepState::Failed).raised(STEER_CHECK_FAILED)
            }
            (Some(SteerOutcome::Unconfirmed(_)), _) => {
                CheckStep::new(item, StepState::Unconfirmed).raised(STEER_CHECK_UNCONFIRMED)
            }
        };
        Some((step, watch.found.is_some()))
    }

    /// The contactor's step of the check after a charge, and whether it is over.
    fn contactor_step(&self, now_ms: u64) -> Option<(CheckStep, bool)> {
        let check = self.contactor_check.filter(|check| check.closed)?;
        let opened_at = check.opened_at?;
        let item = CheckItem::ChargeContactorOpen;
        let step = match check.found {
            None => CheckStep::new(item, StepState::Running)
                .timed(now_ms.saturating_sub(opened_at), CONTACTOR_CHECK_MS),
            Some(ContactorCheck::Passed) => CheckStep::new(item, StepState::Passed),
            Some(ContactorCheck::Failed) => CheckStep::new(item, StepState::Failed)
                .raised(probe_robot::alarm::codes::CONTACTOR_AUX_FEEDBACK_MISMATCH),
            Some(ContactorCheck::Unconfirmed) => CheckStep::new(item, StepState::Unconfirmed)
                .raised(probe_robot::alarm::codes::CONTACTOR_OPEN_UNCONFIRMED),
        };
        Some((step, check.found.is_some()))
    }

    /// Who stopped the charge before the charger ended it, if anyone did.
    #[must_use]
    pub fn stopped(&self) -> Option<ChargeStop> {
        self.charge.and_then(|watch| watch.stopped)
    }

    /// Whether a person moved the robot from in front of the dock before it drove in.
    #[must_use]
    pub fn turned_back(&self) -> bool {
        self.turned_back
    }

    /// Whether the robot was pulled off the charger.
    #[must_use]
    pub fn moved_off(&self) -> bool {
        self.charge.is_some_and(|watch| watch.moved_off)
    }

    /// Stops the charge once people take the robot out of automatic, and ends it
    /// once the robot has stood outside the docking tolerance at the charger for
    /// [`MOVED_OFF_MS`].
    ///
    /// A charge whose task the robot left, to an emergency stop, stops as people
    /// stop it: no contactor closes for it once the stop is reset, and one that
    /// charged lets the robot go where it stands, its steering not turned to check.
    fn watch_charge(&mut self, sensed: &Sensed<'_>) {
        let Some(watch) = self.charge else {
            return;
        };
        if sensed.duty.mode.is_taken_over() || sensed.left {
            self.stop_charge(ChargeStop::Person);
        }
        // The check after the charge raised it: the charge is over, not stopped.
        let checked = |code| {
            code == probe_robot::alarm::codes::CONTACTOR_AUX_FEEDBACK_MISMATCH
                && self
                    .contactor_check
                    .is_some_and(|c| c.found == Some(ContactorCheck::Failed))
        };
        if let Some(code) = sensed.stops_charge.filter(|&code| !checked(code)) {
            self.stop_charge(ChargeStop::Robot(code));
        }
        let off_dock = watch.at_charger
            && self.tolerance.is_some()
            && !within(sensed.pose, self.way.dock, self.tolerance);
        let since = off_dock.then(|| watch.off_dock_since.unwrap_or(sensed.now_ms));
        let moved = since.is_some_and(|t| sensed.now_ms.saturating_sub(t) >= MOVED_OFF_MS);
        if moved && !watch.moved_off {
            self.executor.moved_off();
        }
        if let Some(watch) = &mut self.charge {
            watch.off_dock_since = since;
            watch.moved_off |= moved;
        }
    }

    /// Whether a check of the robot's own on the charger holds its departure.
    fn holds_departure(&self) -> bool {
        self.contactor_check.is_some_and(|c| c.holds())
            || self.steer_check.is_some_and(|s| s.holds())
    }

    /// Tells the executor what this robot's own part asks of the run this cycle, the PIO
    /// module having heard `pio`: to wait on the charger for a check, to stay in the dock
    /// for a payload that may hang there, or to end a transfer whose task the docked robot
    /// left.
    fn tell_executor(&mut self, sensed: &Sensed<'_>, pio: Option<PioSample>) {
        self.executor.hold_departure(self.holds_departure());
        let hangs = |(left, told): &(LeftInDock, LoadAboard)| {
            left.payload_between(sensed.left_load, pio, told)
        };
        let hangs = self.hangs.as_ref().is_some_and(hangs) || !sensed.others_agree;
        // What it stood in the dock with is behind it once it has come out.
        self.executor
            .hold_in_dock(hangs && self.stayed && self.charge.is_none());
        if self.docked && sensed.left {
            self.executor.leave();
        }
    }

    /// What the executor hears this cycle, from what the robot senses.
    fn inputs(&mut self, sensed: &Sensed<'_>) -> Inputs {
        self.stayed &= self.on_dock;
        self.handled |= self.on_dock && mode_of(&sensed.duty) != Mode::Automatic;
        let pio = self.pio(sensed.pio, sensed.now_ms);
        Inputs {
            now_ms: sensed.now_ms,
            pio,
            pio_current: !sensed.pio.stale,
            pio_read: sensed.pio.reads,
            own_load: sensed.own_load,
            drive: self.drive.map(|d| Report {
                id: d.order,
                progress: d.progress,
            }),
            transfer: self.transfer.map(|t| Report {
                id: t.order,
                progress: t.progress,
            }),
            device_at_goal: self
                .fork
                .as_ref()
                .is_none_or(|fork| fork.at(sensed.lift_mm, fork.work_mm)),
            docked: !self.handled || self.stands_docked(sensed.pose),
            full_stop: !sensed.duty.fault.is_clear(),
            mode: mode_of(&sensed.duty),
            charge_contactor: sensed.charge_contactor,
        }
    }

    /// Lets the drive in force go, the robot at `pose`; returns whether its path may run
    /// still. A robot kept from driving out of the dock before it set off stands docked as
    /// before.
    fn let_drive_go(&mut self, pose: Pose) -> bool {
        self.drive.take().is_some_and(|drive| {
            self.kept_from_leaving = self.on_dock
                && self.charge.is_none()
                && drive.to == DriveTo::EntryNode
                && self.stands_docked(pose);
            self.docked |= self.kept_from_leaving;
            drive.may_run
        })
    }

    /// Runs one cycle. See the module documentation.
    pub fn cycle(&mut self, sensed: &Sensed<'_>) -> Commands {
        let now = sensed.now_ms;
        self.watch_drive(sensed);
        self.watch_fork(sensed);
        self.watch_transfer(sensed);
        self.watch_charge(sensed);
        let contactor_check = self.judge_contactor(sensed);
        let (check_steering, steer_check) = self.judge_steer(sensed);
        let inputs = self.inputs(sensed);
        self.tell_executor(sensed, inputs.pio);
        if let Some(transfer) = &mut self.transfer {
            transfer.reported = true;
        }
        self.events.clear();
        let out = self.executor.step(&inputs, &mut self.events);
        self.departing = out.departing;
        if let Some(check) = &mut self.contactor_check {
            if out.charge {
                check.closed = true;
            } else if check.closed && check.opened_at.is_none() {
                check.opened_at = Some(now);
            }
        }
        if let Some(watch) = &mut self.steer_check {
            watch.observe(out.charge);
        }

        let mut commands = Commands {
            pio: PioCommand {
                peer: out.peer,
                lines: out.lines,
            },
            transferring: out.transferring,
            transfer_fault: false,
            lift_short: false,
            load_mismatch: false,
            stage_timeout: None,
            payload_absent: false,
            settle_timeouts: false,
            equipment_paused: out.paused,
            halted_in_dock: false,
            moved_off_way: std::mem::take(&mut self.moved_off_way),
            charger_live: out.charger_live,
            navigate: None,
            cancel_navigation: false,
            transfer: None,
            fork: ForkCommand::default(),
            stage: None,
            finished: None,
            charger: ChargerCommand {
                close: out.charge,
                hold: out.at_charger,
            },
            contactor_check,
            check_steering,
            steer_check,
        };
        if let Some(watch) = &mut self.charge {
            watch.at_charger = out.at_charger;
        }
        if let Some(drive) = &mut self.drive
            && matches!(drive.progress, Progress::Failed(_))
        {
            commands.cancel_navigation |= std::mem::take(&mut drive.may_run);
        }
        match out.drive {
            Some(order)
                if self
                    .drive
                    .is_none_or(|d| d.order != order.id || d.waits_for_automatic()) =>
            {
                self.take_drive(order.id, order.kind, sensed, &mut commands);
            }
            Some(_) => {}
            None => {
                commands.cancel_navigation |= self.let_drive_go(sensed.pose);
            }
        }
        if let Some(order) = out.transfer
            && self.transfer.is_none_or(|t| t.order != order.id)
        {
            self.take_transfer(order.id, order.kind, sensed, &mut commands);
        }
        if let Some(checks) = &mut self.unsignalled {
            commands.load_mismatch = std::mem::take(&mut checks.mismatch);
            commands.payload_absent = std::mem::take(&mut checks.absent);
        }
        self.event_commands(&mut commands);
        self.fork_commands(&mut commands);
        // A task the robot left is no longer its own to work: once an emergency stop
        // is reset, no drive, transfer or lift goes out for it. Each is taken as
        // refused, so the handshake fails and ends where the robot stands, its
        // lines going down as a failed one's do. Nor does the robot drive out by
        // itself from where a person left it in the equipment, in the moment before
        // the stop its alarm calls for.
        if (sensed.left || commands.moved_off_way) && commands.navigate.take().is_some() {
            self.drive_refused();
        }
        if sensed.left {
            if commands.transfer.take().is_some() {
                self.transfer_refused();
            }
            commands.fork.lift = None;
        }
        commands.stage = self.stage();
        commands
    }

    /// What the executor's events of this cycle ask: the alarms they raise or
    /// settle, and the handshake's end.
    fn event_commands(&mut self, commands: &mut Commands) {
        // A pick that found no payload settles its alarm as a timed-out step does, by
        // ending the handshake at the entry node; a step may time out this very cycle.
        let absent = self.unsignalled.is_some_and(|c| c.absent_unsettled);
        self.said |= commands.load_mismatch
            || commands.moved_off_way
            || self.fork.is_some_and(|fork| fork.short.is_some());
        for event in &self.events {
            if matches!(
                event,
                Event::TransferFault(_) | Event::PayloadAstray | Event::DeviceAstray
            ) {
                self.said = true;
            }
            match event {
                // Without signals there is no link for a moving payload to lose, but
                // a run that fails while it moves leaves it where no one knows.
                Event::TransferFault(_) if self.unsignalled.is_some() => {
                    commands.load_mismatch = true;
                }
                Event::TransferFault(_) => commands.transfer_fault = true,
                Event::PayloadAstray => {
                    self.kept_in = true;
                    commands.load_mismatch = true;
                }
                Event::DeviceAstray => {
                    self.kept_in = true;
                    if let Some(fork) = &mut self.fork {
                        fork.short = Some(Shortfall::Transfer);
                        fork.leaves_at = Some(fork.work_mm);
                    }
                }
                Event::TimedOut(stage) => {
                    self.timed_out = true;
                    commands.stage_timeout = Some(*stage);
                }
                // The lines are down at the entry node before a retry.
                Event::Retrying { .. } => {
                    commands.settle_timeouts = (self.timed_out || absent) && !self.on_dock;
                }
                Event::Finished(result) => {
                    commands.finished =
                        Some(result.map_err(|failure| dispatch::report(&failure, &self.protocol)));
                    // A timed-out step asks for the lines down off the dock, and a pick
                    // that found no payload for the robot back at the entry node: done
                    // once the handshake ends there, never while the robot stands in it.
                    commands.settle_timeouts = (self.timed_out || absent) && !self.on_dock;
                    // Nor does a robot whose drive out failed stand there unsaid, or one
                    // whose device did not get back for it; a lift has its own alarm.
                    let stuck = self.drive.is_some_and(|drive| {
                        drive.to == DriveTo::EntryNode
                            && matches!(drive.progress, Progress::Failed(_))
                    }) || self.transfer.is_some_and(|transfer| {
                        transfer.command == TransferCommand::Home
                            && transfer.progress == Progress::Failed(ActionFailure::Blocked)
                    });
                    // Nor any other that halted there, its lines still up.
                    let unsaid = self.executor.is_halted() && !self.said;
                    commands.halted_in_dock = self.on_dock && (self.timed_out || stuck || unsaid);
                    self.failed_in = result.err().map(|failure| failure.phase);
                    self.done = result.is_ok();
                }
                Event::StepEntered(_) => {}
            }
        }
    }

    /// What the fork's part asks this cycle: the lift's height for the drive in, the
    /// hold at the entry node, and for a lift short of its height, the alarm and no
    /// path sent.
    fn fork_commands(&mut self, commands: &mut Commands) {
        commands.fork.lift = self.lift.take();
        let Some(fork) = &mut self.fork else {
            return;
        };
        // A drive that ended this cycle leaves no hold behind.
        commands.fork.hold =
            fork.holding && self.drive.is_some_and(|d| d.progress == Progress::Running);
        let short = fork.short.take();
        commands.lift_short = short.is_some();
        commands.fork.stop = short == Some(Shortfall::WayIn);
        if fork.let_go == LetGo::Stopping {
            fork.let_go = LetGo::Stopped;
            commands.fork.stop = true;
        }
        // A model may grade the alarm below a stop. A drive in that failed on the
        // lift has its path and its lift stopped; one ordered on the very cycle the
        // lift was found short is never sent, nor is the lift moved.
        if let Some(drive) = &mut self.drive
            && drive.progress == Progress::Failed(ActionFailure::LiftHeight)
            && commands
                .navigate
                .as_ref()
                .is_some_and(|(path, _)| *path == drive.path)
        {
            commands.navigate = None;
            commands.fork.lift = None;
            commands.fork.stop = false;
            drive.may_run = false;
            // It never set off into the dock, so the dock marker is not written.
            self.on_dock &= drive.to != DriveTo::Dock;
        }
    }

    /// What the protocol run does, which names its steps' timeout codes.
    #[must_use]
    pub fn run_kind(&self) -> PioRun {
        if self.charge.is_some() {
            PioRun::Charge
        } else if self.receive {
            PioRun::Receive
        } else {
            PioRun::Deliver
        }
    }

    /// The steps the handshake entered on the last cycle, in order, each with what
    /// the robot does in it.
    pub fn steps_entered(&self) -> impl Iterator<Item = (u16, Option<StepAction>)> + '_ {
        self.events.iter().filter_map(|event| match event {
            Event::StepEntered(number) => Some((*number, self.executor.action_of(*number))),
            _ => None,
        })
    }

    /// The robot may stand on the dock: from the start of the drive in, or of the
    /// work for a robot docked there already, until the drive out is done. The
    /// dock marker follows it.
    #[must_use]
    pub fn on_dock(&self) -> bool {
        self.on_dock
    }

    /// The robot stands docked: the docking drive is done, or it was docked
    /// already, and no drive out has begun.
    #[must_use]
    pub fn docked(&self) -> bool {
        self.docked
    }

    /// The payload has landed: on the robot at a pick, off it at a drop.
    #[must_use]
    pub fn landed(&self) -> bool {
        self.executor.landed()
    }

    /// The drive in progress could not be handed to the runtime.
    pub fn drive_refused(&mut self) {
        if let Some(drive) = &mut self.drive {
            drive.progress = Progress::Failed(ActionFailure::Blocked);
            drive.may_run = false;
        }
    }

    /// The lift height for the drive in, or to drive out with, could not be handed to the
    /// lift: what waits on it fails as the robot's own action.
    pub fn lift_refused(&mut self) {
        if let Some(transfer) = &mut self.transfer
            && transfer.command == TransferCommand::Home
            && transfer.progress == Progress::Running
        {
            transfer.progress = Progress::Failed(ActionFailure::Blocked);
        }
        if let Some(drive) = &mut self.drive
            && drive.to == DriveTo::Dock
            && drive.progress == Progress::Running
        {
            drive.progress = Progress::Failed(ActionFailure::Blocked);
        }
    }

    /// The transfer order could not be handed to the transfer device.
    pub fn transfer_refused(&mut self) {
        if let Some(transfer) = &mut self.transfer {
            transfer.progress = Progress::Failed(ActionFailure::Blocked);
        }
    }

    /// A command went to the transfer device at `now_ms` as `turn`: what it reports
    /// counts only once it answers this command. See ADR-108.
    pub fn device_sent(&mut self, turn: WriteTurn, now_ms: u64) {
        self.device_asked = Some((turn, now_ms));
    }

    /// The transfer order's command went to the transfer device at `now_ms` as `turn`:
    /// the transfer is judged on what the device reports only once it answers it.
    pub fn transfer_sent(&mut self, turn: WriteTurn, now_ms: u64) {
        self.device_sent(turn, now_ms);
        if let Some(transfer) = &mut self.transfer {
            transfer.asked = Some(turn);
        }
    }

    /// Whether what the transfer device reports in `sensed` came after it took up the
    /// last command this work sent it: true with none sent, or no count reported.
    fn device_answers(&self, sensed: &Sensed<'_>) -> bool {
        match (self.device_asked, sensed.transfer_answers) {
            (Some((asked, _)), Some(answered)) => answered.answers(asked),
            _ => true,
        }
    }

    /// The transfer device has not taken up the last command this work sent it within
    /// [`DEVICE_ANSWER_MS`].
    fn device_silent(&self, sensed: &Sensed<'_>) -> bool {
        !self.device_answers(sensed)
            && self
                .device_asked
                .is_some_and(|(_, at)| sensed.now_ms.saturating_sub(at) >= DEVICE_ANSWER_MS)
    }

    /// Takes up drive order `order` to `to`: the path to start once the drive in
    /// has checked the upstream and the robot is on automatic, or the order failed or
    /// done with nothing moved. Off automatic the runtime would refuse the path.
    fn take_drive(
        &mut self,
        order: u32,
        to: DriveTo,
        sensed: &Sensed<'_>,
        commands: &mut Commands,
    ) {
        let now = sensed.now_ms;
        let verdict = if to == DriveTo::Dock && self.way.in_place && !self.midway {
            // The sensor that looks into the dock from the entry node tells nothing from
            // inside it: what it is fitted to find is then not known.
            let blind = self.unsignalled.is_some() && sensed.before_entry != Layer::Unfitted;
            if blind {
                tracing::warn!("payload sensor: cannot look into the dock from inside it");
                Verdict::Fail(ActionFailure::Blocked)
            } else {
                Verdict::Go
            }
        } else if to == DriveTo::Dock {
            self.judge(order, sensed.before_entry, now)
        } else {
            Verdict::Go
        };
        let unmoved = |progress| Drive {
            order,
            to,
            path: Uuid::nil(),
            since: now,
            take_up: TakeUp::Sent,
            may_run: false,
            progress,
        };
        match verdict {
            // A robot that never set off into the dock has nothing to drive out of.
            Verdict::Go if to == DriveTo::EntryNode && !self.on_dock => {
                self.drive = Some(unmoved(Progress::Done));
            }
            // Docked already: the docking is judged where it stands.
            Verdict::Go if to == DriveTo::Dock && self.way.in_place => {
                self.drive = Some(unmoved(
                    if within(sensed.pose, self.way.dock, self.tolerance) {
                        Progress::Done
                    } else {
                        Progress::Failed(ActionFailure::PoseTolerance)
                    },
                ));
            }
            // A task the robot left is no longer its own to drive: refused before the
            // drive is taken up, the robot never counts as on the dock, so no dock
            // marker is written and the drive out after the failure is done at once.
            Verdict::Go if sensed.left => {
                self.drive = Some(unmoved(Progress::Failed(ActionFailure::Blocked)));
            }
            // Nor does it drive out from where people left it off the way out: that is
            // across the floor, or aslant along the equipment. Left where the way out
            // ends, it is out.
            Verdict::Go
                if to == DriveTo::EntryNode
                    && self.handled
                    && mode_of(&sensed.duty) == Mode::Automatic
                    && self.way.stands_on_way_out(sensed.pose) != Some(true) =>
            {
                let out = self.way.stands_on_way_out(sensed.pose).is_none();
                self.drive = Some(unmoved(if out {
                    Progress::Done
                } else {
                    Progress::Failed(ActionFailure::Blocked)
                }));
                if out {
                    (self.on_dock, self.docked, self.way.in_place) = (false, false, false);
                    self.began = (sensed.pose.x, sensed.pose.y);
                } else {
                    commands.moved_off_way = true;
                }
            }
            // Sent in from where a person left it, the robot would come into the
            // equipment aslant. Nothing has moved: the work is to be begun anew once
            // it stands at the entry node again.
            Verdict::Go
                if to == DriveTo::Dock
                    && !self.on_dock
                    && mode_of(&sensed.duty) == Mode::Automatic
                    && (sensed.pose.x - self.began.0).hypot(sensed.pose.y - self.began.1)
                        > self.way.near_entry_m =>
            {
                self.drive = Some(unmoved(Progress::Failed(ActionFailure::Blocked)));
                self.turned_back = true;
            }
            // It waits, but the drive before is given up now: left in the runtime, that
            // one would go on as the switch turns back.
            Verdict::Go if mode_of(&sensed.duty) != Mode::Automatic => {
                if let Some(before) = self.drive.take_if(|drive| drive.order != order) {
                    commands.cancel_navigation |= before.may_run;
                }
            }
            Verdict::Go => {
                commands.navigate = Some(self.start_drive(order, to, now));
                // A drive in that must wait for the lift holds the robot before its
                // first step, not a cycle into it.
                self.watch_fork(sensed);
            }
            Verdict::Wait => {}
            // Nothing has moved: no path, and the robot stays off the dock.
            Verdict::Fail(failure) => self.drive = Some(unmoved(Progress::Failed(failure))),
        }
    }

    /// Takes up transfer order `order`: the command for the transfer device once a
    /// pick has checked the upstream, or the order failed unsent.
    fn take_transfer(
        &mut self,
        order: u32,
        command: TransferCommand,
        sensed: &Sensed<'_>,
        commands: &mut Commands,
    ) {
        let run = command == TransferCommand::Run;
        let home = command == TransferCommand::Home;
        // Not yet let go of the stop a person has just reset, the device takes nothing up.
        if home && !sensed.left && sensed.transfer_device == Some(RuntimeMode::EStop) {
            return;
        }
        // The lift stands where the work before left it to drive out at.
        let mut as_it_stands = false;
        if let Some(fork) = &mut self.fork
            && (home || (run && self.midway))
        {
            // Not known, it is waited for: the lift is not moved from a height nobody read.
            let Some(mm) = sensed.lift_mm else {
                return;
            };
            // In another level of the rack than this work's, the lift would run through what
            // lies between, and so it would on the way out. It drives out as it stands where
            // the work that left it there tells that it may.
            let left = self.left_lift.filter(|_| home);
            let in_level = fork.heights().holds(mm);
            let at_left = left.is_some_and(|left| left.stands_at(mm));
            let astray = left.is_some_and(|left| left.is_one() || !left.holds(mm)) && !at_left;
            as_it_stands = at_left && (!in_level || left.is_some_and(|left| left.is_one()));
            if !in_level || astray {
                if !as_it_stands {
                    fork.short = Some(Shortfall::Transfer);
                }
                let failed = Progress::Failed(ActionFailure::LiftHeight);
                self.transfer = Some(Transfer {
                    order,
                    command,
                    since: sensed.now_ms,
                    started: false,
                    reported: false,
                    asked: None,
                    progress: if as_it_stands { Progress::Done } else { failed },
                });
                return;
            }
        }
        let ends_unseen =
            run && self.midway && self.fork.is_none() && sensed.own_load == Some(self.receive);
        // Only a pick has a payload to find at the fork's root.
        let verdict = if ends_unseen && let Some(checks) = &mut self.unsignalled {
            checks.mismatch = true;
            Verdict::Fail(ActionFailure::LoadMismatch)
        } else if (run || home) && self.receive {
            self.judge(order, sensed.before_lift, sensed.now_ms)
        } else {
            Verdict::Go
        };
        let progress = match verdict {
            // A task the robot left is no longer its own to move the device for.
            Verdict::Go if home && sensed.left => Progress::Failed(ActionFailure::Blocked),
            Verdict::Go if (run || home) && !as_it_stands => Progress::Running,
            Verdict::Go => Progress::Done,
            Verdict::Wait => return,
            Verdict::Fail(failure) => Progress::Failed(failure),
        };
        self.transfer = Some(Transfer {
            order,
            command,
            since: sensed.now_ms,
            started: false,
            reported: false,
            asked: None,
            progress,
        });
        if verdict != Verdict::Go || (home && sensed.left) || as_it_stands {
            return;
        }
        if home && let Some(fork) = &self.fork {
            self.lift = Some(fork.come_in_mm);
            self.left_lift = None;
            return;
        }
        commands.transfer = Some(if !run {
            AttachmentCommand::Cancel
        } else if let Some(fork) = &self.fork {
            AttachmentCommand::Action(AttachmentAction::LiftTo {
                height_mm: fork.work_mm,
            })
        } else if self.receive {
            AttachmentCommand::Action(AttachmentAction::ConveyorForward)
        } else {
            AttachmentCommand::Action(AttachmentAction::ConveyorReverse)
        });
    }

    /// Watches the transfer device back to where the robot drives into the dock with it:
    /// the fork's lift at the height it comes in at, the conveyor standing still. A lift
    /// that stops elsewhere fails with its own cause and alarm.
    fn watch_home(&mut self, sensed: &Sensed<'_>) {
        let (answers, silent) = (self.device_answers(sensed), self.device_silent(sensed));
        let Some(transfer) = self.transfer.as_mut().filter(|transfer| {
            transfer.command == TransferCommand::Home && transfer.progress == Progress::Running
        }) else {
            return;
        };
        let waited = sensed.now_ms.saturating_sub(transfer.since);
        if !answers {
            if silent {
                tracing::warn!("transfer: the device has not taken up its way back");
                transfer.progress = Progress::Failed(ActionFailure::Blocked);
            }
            return;
        }
        transfer.progress = match (sensed.transfer_device, &mut self.fork) {
            (Some(RuntimeMode::Active), None) if waited >= DEVICE_STOP_MS => {
                tracing::warn!("transfer: the device still runs {waited} ms after it was stopped");
                Progress::Failed(ActionFailure::Blocked)
            }
            (Some(RuntimeMode::Active), _) => Progress::Running,
            (Some(RuntimeMode::Idle | RuntimeMode::Holding), None) => Progress::Done,
            (Some(RuntimeMode::Idle | RuntimeMode::Holding), Some(fork)) => {
                if fork.at(sensed.lift_mm, fork.come_in_mm) {
                    Progress::Done
                } else if waited < TRANSFER_START_MS {
                    Progress::Running
                } else {
                    tracing::warn!(
                        "fork: the lift stopped at {:?} mm, not {} mm, on its way back",
                        sensed.lift_mm,
                        fork.come_in_mm
                    );
                    fork.short = Some(Shortfall::Transfer);
                    Progress::Failed(ActionFailure::LiftHeight)
                }
            }
            (Some(RuntimeMode::Error | RuntimeMode::EStop) | None, _) => {
                Progress::Failed(ActionFailure::Blocked)
            }
        };
    }

    /// What the robot stands in the dock with, this work ended, where it stood there with
    /// `before` as it began; `None` for a robot out of the dock. One that stays there with
    /// its work done is still to leave with the payload where that work took it.
    ///
    /// Work that never came out of the dock and moved no payload has found nothing out of
    /// one that may hang there: `before` stands. A charge tells nothing of a payload at all:
    /// it leaves what `before` did, and nothing where there was none.
    #[must_use]
    pub fn stands_with(&self, before: Option<&LeftInDock>) -> Option<LeftInDock> {
        let stayed = self.on_dock && self.stayed;
        if self.charge.is_some() {
            let mut left = self.heard_from_here(before.filter(|_| stayed)?);
            if self.handled {
                left.interrupted();
            }
            return Some(left);
        }
        let as_found = stayed && (self.kept_in || self.failed_in == Some(Phase::Before));
        let mut left = before
            .filter(|_| as_found)
            .and_then(|before| self.still_hangs(before))
            .or_else(|| {
                let ended = self.failed_in.is_some() || self.done;
                self.left_in_dock().filter(|_| ended)
            })?;
        // The lift stands where the work before left it, unless this one has moved it or
        // set off with it.
        left.lift = self.fork.as_ref().map(|fork| {
            let before = self
                .left_lift
                .filter(|_| as_found && fork.leaves_at.is_none());
            before.unwrap_or_else(|| fork.leaves())
        });
        Some(left)
    }

    /// What `before` left hanging in the dock this work begins in, as this work can tell of
    /// it; `None` when nothing may.
    fn still_hangs(&self, before: &LeftInDock) -> Option<LeftInDock> {
        (before.ended == HowEnded::OnItsWay).then(|| self.heard_from_here(before))
    }

    /// `before`, the PIO module talking to this work's peer from here on, the one before or
    /// not.
    fn heard_from_here(&self, before: &LeftInDock) -> LeftInDock {
        LeftInDock {
            hears: if before.plan.peer == self.plan.peer {
                Hears::Port
            } else {
                Hears::Other
            },
            ..before.clone()
        }
    }

    /// The robot stands in the dock its last work ended in, `before` what that left it
    /// with, and the fleet says `told` of what is aboard for this work: given again there,
    /// it comes out of the dock first only as a drive would, once it is known where a
    /// payload that may hang there is. See [`LeftInDock::stays`].
    pub fn goes_on_from(&mut self, before: &LeftInDock, told: LoadAboard) {
        self.hangs = self.still_hangs(before).map(|left| (left, told));
        self.left_lift = before.lift;
    }

    /// What the robot stands in the dock with, by this work alone; `None` once it is out.
    #[must_use]
    pub fn left_in_dock(&self) -> Option<LeftInDock> {
        self.on_dock.then(|| LeftInDock {
            plan: self.plan.clone(),
            lift: self.fork.map(|fork| fork.leaves()),
            ended: match self.failed_in {
                // People who had the robot since it docked may have moved anything.
                None if self.done => HowEnded::Done {
                    alone: !self.handled,
                },
                None | Some(Phase::During) => HowEnded::OnItsWay,
                Some(Phase::Before | Phase::After) => HowEnded::AtOneEnd,
            },
            hears: Hears::Port,
            senses_load: self.senses_load,
            slot: self.slot.clone(),
            dock: self.drawn.clone(),
        })
    }

    /// What payload sensor layer `layer` says of order `order` at `now`, at
    /// equipment that trades no signals; signalled equipment answers for itself.
    /// Ahead of a pick the payload must be there, ahead of a drop the place free; one
    /// that stands part way is neither.
    fn judge(&mut self, order: u32, layer: Layer, now: u64) -> Verdict {
        if self.midway {
            return Verdict::Go;
        }
        let receive = self.receive;
        let Some(checks) = self.unsignalled.as_mut() else {
            return Verdict::Go;
        };
        if layer == Layer::Unfitted {
            return Verdict::Go;
        }
        let since = match checks.reading {
            Some((held, since)) if held == order => since,
            _ => {
                checks.reading = Some((order, now));
                now
            }
        };
        let waited = now.saturating_sub(since);
        let verdict = match layer {
            // Its readings start over once it talks again: settled, then judged.
            Layer::Silent => {
                checks.reading = Some((order, now));
                Verdict::Wait
            }
            _ if waited < SENSE_SETTLE_MS => Verdict::Wait,
            Layer::Reads(false) if receive => Verdict::Fail(ActionFailure::PayloadAbsent),
            Layer::Reads(true) if !receive => Verdict::Fail(ActionFailure::PlaceOccupied),
            Layer::Unread if waited < SENSE_WAIT_MS => Verdict::Wait,
            Layer::Unread => {
                tracing::warn!("payload sensor: still cannot tell after {SENSE_WAIT_MS} ms");
                Verdict::Fail(ActionFailure::Blocked)
            }
            Layer::Reads(_) | Layer::Unfitted => Verdict::Go,
        };
        if verdict != Verdict::Wait {
            checks.reading = None;
        }
        if verdict == Verdict::Fail(ActionFailure::PayloadAbsent) {
            checks.absent = true;
            checks.absent_unsettled = true;
        }
        verdict
    }

    /// The module's sample, or `None` once it has fallen silent or refused the peer.
    fn pio(&mut self, heard: PioHeard, now: u64) -> Option<PioSample> {
        if heard.reads != self.reads.0 {
            self.reads = (heard.reads, now);
        }
        let silent = now.saturating_sub(self.reads.1) >= PIO_SILENT_MS;
        if heard.refused || silent {
            None
        } else {
            heard.sample
        }
    }

    /// Takes up drive order `order` to `to` at `now`: the path to start. Into the
    /// dock from off the entry node, a precise leg onto it comes first, so the
    /// robot turns, if at all, there and not in the equipment ([`Way`]).
    fn start_drive(&mut self, order: u32, to: DriveTo, now: u64) -> (Uuid, Vec<Waypoint>) {
        let path = Uuid::new_v4();
        self.handled = false;
        self.kept_from_leaving = false;
        if to == DriveTo::EntryNode {
            self.docked = false;
            self.way.in_place = false;
        } else {
            self.on_dock = true;
            if let Some(fork) = &mut self.fork {
                fork.under_way = false;
                fork.waiting_since = None;
                fork.holding = false;
                fork.let_go = LetGo::No;
                fork.short = None;
                fork.leaves_at = None;
                self.lift = Some(fork.come_in_mm);
            }
        }
        self.drive = Some(Drive {
            order,
            to,
            path,
            since: now,
            take_up: TakeUp::Sent,
            may_run: true,
            progress: Progress::Running,
        });
        let waypoints = match to {
            // Before any transfer, a stop missed on the way in is retried from the
            // entry node, as a docking outside its tolerance is. See ADR-085.
            DriveTo::Dock => self
                .way
                .approach
                .iter()
                .chain([&self.way.into])
                .map(|waypoint| waypoint.clone().with_retry_miss())
                .collect(),
            // TODO: hold the drive out here while the fleet asks the robot to stay
            // in the dock, its entry node being a traffic lane; the executor's
            // undock stage must pause its time-out for as long, as it does while
            // equipment pauses a stage.
            DriveTo::EntryNode => vec![self.way.out.clone()],
            // A port's plan never passes a door, as the dispatch refuses a door's
            // protocol there; a path with nothing on it is one the runtime refuses.
            DriveTo::Pass => Vec::new(),
        };
        (path, waypoints)
    }

    /// The stage of work the robot is in, for its safety fields.
    fn stage(&self) -> Option<WorkStage> {
        match self.drive {
            // A drive with no path moved nothing.
            Some(drive) if drive.to == DriveTo::EntryNode && !drive.path.is_nil() => {
                Some(WorkStage::Undocking)
            }
            Some(drive) if drive.to == DriveTo::Dock && drive.progress == Progress::Running => {
                Some(WorkStage::Docking)
            }
            None if self.kept_from_leaving => Some(WorkStage::Undocking),
            _ => self.docked.then_some(WorkStage::Transfer),
        }
    }

    /// Whether `pose` is one a docking ends on, for a robot people may have moved since:
    /// within the docking tolerance, and as near the line as a precise drive goes on from.
    /// Work that begins by coming out of the dock begins docked where the robot stands, by
    /// the contact node's arrival distance: until it is out, there counts as well.
    fn stands_docked(&self, pose: Pose) -> bool {
        let dock = self.way.dock;
        let (x, y) = self.began;
        if self.way.comes_out
            && self.stayed
            && (pose.x - x).hypot(pose.y - y) <= NODE_PRECISE_M
            && delta_theta(pose.theta, dock.theta).abs() <= self.way.depart_rad
        {
            return true;
        }
        within(pose, dock, self.tolerance)
            && (pose.x - dock.x).hypot(pose.y - dock.y) <= NODE_PRECISE_M
            && delta_theta(pose.theta, dock.theta).abs() <= self.way.depart_rad
    }

    fn goal(&self, to: DriveTo) -> Pose {
        match to {
            DriveTo::Dock => self.way.dock,
            // A port's plan never passes a door: see `start_drive`.
            DriveTo::EntryNode | DriveTo::Pass => self.way.undock,
        }
    }

    fn watch_drive(&mut self, sensed: &Sensed<'_>) {
        let Some(to) = self.drive.map(|d| d.to) else {
            return;
        };
        let goal = self.goal(to);
        let Some(drive) = &mut self.drive else {
            return;
        };
        if drive.progress != Progress::Running || drive.take_up == TakeUp::OffAutomatic {
            return;
        }
        if sensed.dropped.contains(&drive.path) {
            if drive.take_up != TakeUp::TakenUp
                && !sensed.missed.contains(&drive.path)
                && !sensed.duty.mode.is_automatic()
            {
                drive.may_run = false;
                drive.take_up = TakeUp::OffAutomatic;
                if drive.to == DriveTo::Dock {
                    self.on_dock = false;
                }
                return;
            }
            // Missing the stop in the dock is a docking outside its tolerance, which
            // backs out to try again; anything else that drops the drive blocks it.
            drive.progress = Progress::Failed(
                if drive.to == DriveTo::Dock && sensed.missed.contains(&drive.path) {
                    ActionFailure::PoseTolerance
                } else {
                    ActionFailure::Blocked
                },
            );
            drive.may_run = false;
            return;
        }
        let completed = sensed.completed.contains(&drive.path);
        let stopped = sensed.stopped.contains(&drive.path);
        // A stop took the robot at the end of its way in: it stands docked as far as
        // its pose tells, and is not to work the port. One taken at the end of the way
        // out is out all the same.
        if stopped && !completed && drive.to == DriveTo::Dock {
            drive.progress = Progress::Failed(ActionFailure::Blocked);
            drive.may_run = false;
            return;
        }
        // Let go for a stop, it was taken up, though it may never have been seen in the
        // runtime.
        let runs = sensed.duty.task == Some(drive.path);
        if runs || stopped {
            drive.take_up = TakeUp::TakenUp;
        }
        // A person moved the robot off its way at the equipment. No route the fleet
        // gives starts there, and how to get clear of it is a person's to see to.
        if runs && sensed.duty.awaits_route {
            drive.progress = Progress::Failed(ActionFailure::Blocked);
            self.moved_off_way = true;
            return;
        }
        let taken_up = drive.take_up == TakeUp::TakenUp;
        if !runs && (completed || taken_up) {
            drive.may_run = false;
        }
        drive.progress = if completed
            // The completion was missed, but the robot rests where the path ended.
            // Only a tolerance can say so: without one, a path dropped short of its
            // goal looks the same. So does one a stop took in the dock, whose event may
            // come after the fault shows, or never.
            || (taken_up
                && (drive.to != DriveTo::Dock || sensed.duty.fault.is_clear())
                && !runs
                && sensed.duty.run == RobotRunState::Idle
                && self.tolerance.is_some()
                && within(sensed.pose, goal, self.tolerance))
        {
            if drive.to == DriveTo::Dock && !within(sensed.pose, goal, self.tolerance) {
                Progress::Failed(ActionFailure::PoseTolerance)
            } else {
                Progress::Done
            }
        } else if taken_up && !runs {
            // Dropped without completing.
            Progress::Failed(ActionFailure::Blocked)
        } else {
            if drive.take_up == TakeUp::Sent
                && sensed.now_ms.saturating_sub(drive.since) >= DRIVE_TAKE_UP_MS
            {
                drive.take_up = TakeUp::LateTold;
                tracing::warn!(
                    "port work: path {} not taken up by the runtime within {DRIVE_TAKE_UP_MS} ms, \
                     still waiting",
                    drive.path
                );
            }
            Progress::Running
        };
        if drive.to == DriveTo::Dock
            && drive.progress == Progress::Done
            && let Some(fork) = &mut self.fork
            && !fork.at(sensed.lift_mm, fork.come_in_mm)
        {
            tracing::warn!(
                "fork: the drive in ended with the lift at {:?} mm, not {} mm",
                sensed.lift_mm,
                fork.come_in_mm
            );
            drive.progress = Progress::Failed(ActionFailure::LiftHeight);
            fork.short = Some(Shortfall::WayIn);
        }
        if drive.to == DriveTo::Dock && drive.progress == Progress::Done {
            self.docked = true;
        }
        if drive.to == DriveTo::EntryNode && drive.progress == Progress::Done {
            self.on_dock = false;
            // Out by itself, it goes in anew from here.
            self.began = (goal.x, goal.y);
        }
    }

    /// Watches the fork's lift on the drive in. The robot waits held at the entry
    /// node until the lift is as close to its height as the model says; that wait
    /// is the procedure's, and only a lift that has not got there by the model's
    /// wait fails it. On the way in the lift keeps rising as the robot drives.
    ///
    /// Within the contact node's arrival radius the lift must stand at its height:
    /// the dock is drawn so that it does, and a lift short of it there is a sensor
    /// out of true or a sagging lift, which waiting or trying again would not mend.
    /// Either way the drive in fails with the lift's own cause, the robot stays
    /// where it stands, and the alarm is raised. A lift that faults fails it as the
    /// robot's own action, its device raising its own alarm. See ADR-094.
    ///
    /// The lift is judged only on what it reports after it took up the height last
    /// sent it: before that it still shows the command before's, a fault a release
    /// has cleared among them. A lift that does not take the command up at all fails
    /// the drive in as the robot's own action. See ADR-108.
    ///
    /// People taking the robot over take its lift too: it is told to stop as the robot
    /// stands. Back on automatic it is sent to its height again, from wherever it is by
    /// then, and the robot is held until it is there, as on the way in it no longer
    /// keeps up; one not there by the model's wait fails the drive in. A switch that
    /// cannot be read is nobody's hand on the lift, which goes on to its height.
    fn watch_fork(&mut self, sensed: &Sensed<'_>) {
        if self
            .drive
            .is_some_and(|drive| drive.to == DriveTo::EntryNode)
        {
            return self.watch_way_out(sensed);
        }
        let near_m = self.way.near_m;
        let dock = self.way.dock;
        let (answers, silent) = (self.device_answers(sensed), self.device_silent(sensed));
        let Some(fork) = &mut self.fork else {
            return;
        };
        fork.holding = false;
        let Some(drive) = self
            .drive
            .as_mut()
            .filter(|d| d.to == DriveTo::Dock && d.progress == Progress::Running)
        else {
            fork.waiting_since = None;
            return;
        };
        if sensed.duty.mode.is_taken_over() {
            if !matches!(fork.let_go, LetGo::Stopping | LetGo::Stopped) {
                fork.let_go = LetGo::Stopping;
            }
        } else if fork.let_go == LetGo::Stopped && sensed.duty.mode.is_automatic() {
            fork.let_go = LetGo::Returning;
            fork.waiting_since = None;
            self.lift = Some(fork.come_in_mm);
            fork.holding = true;
            return;
        }
        if matches!(fork.let_go, LetGo::Stopping | LetGo::Stopped) {
            fork.holding = true;
            return;
        }
        if !answers {
            if silent {
                tracing::warn!("fork: the lift has not taken up the height sent it");
                drive.progress = Progress::Failed(ActionFailure::Blocked);
            } else {
                fork.holding = !fork.under_way || fork.let_go == LetGo::Returning;
            }
            return;
        }
        if !matches!(
            sensed.transfer_device,
            Some(RuntimeMode::Idle | RuntimeMode::Active | RuntimeMode::Holding)
        ) {
            drive.progress = Progress::Failed(ActionFailure::Blocked);
            return;
        }
        if fork.let_go == LetGo::Returning && fork.at(sensed.lift_mm, fork.come_in_mm) {
            fork.let_go = LetGo::No;
            fork.under_way = true;
        }
        let returning = fork.let_go == LetGo::Returning;
        fork.under_way |= !returning
            && fork.fork.leave_within_mm.is_none_or(|within| {
                sensed
                    .lift_mm
                    .is_some_and(|mm| (mm - fork.come_in_mm).abs() <= within)
            });
        if fork.under_way && !returning {
            fork.waiting_since = None;
            let near = (sensed.pose.x - dock.x).hypot(sensed.pose.y - dock.y) <= near_m;
            if !near || fork.at(sensed.lift_mm, fork.come_in_mm) {
                return;
            }
            tracing::warn!(
                "fork: the lift stands at {:?} mm, not {} mm, at the contact node",
                sensed.lift_mm,
                fork.come_in_mm
            );
        } else {
            let since = *fork.waiting_since.get_or_insert(sensed.now_ms);
            if sensed.now_ms.saturating_sub(since) < fork.fork.wait_ms {
                fork.holding = true;
                return;
            }
            tracing::warn!(
                "fork: the lift stands at {:?} mm, not within {:?} mm of {} mm, after the robot was held {} ms for it",
                sensed.lift_mm,
                fork.fork.leave_within_mm,
                fork.come_in_mm,
                fork.fork.wait_ms
            );
        }
        drive.progress = Progress::Failed(ActionFailure::LiftHeight);
        fork.short = Some(Shortfall::WayIn);
    }

    /// Watches the fork's lift on the drive out of the dock. People who take the robot over
    /// there have its lift too: the robot is held on its path from then on, and drives on
    /// only once it is back on automatic with the lift at rest where it stood as it set off.
    /// Moved, the fork may touch the payload or the port on what is left of the way, and the
    /// drive fails with the lift's own cause and alarm. So it does with the lift still moving
    /// or not read after the model's wait. Where the way out ends the robot is clear of the
    /// port, whatever its lift does.
    fn watch_way_out(&mut self, sensed: &Sensed<'_>) {
        let clear = self.way.stands_on_way_out(sensed.pose).is_none();
        let Some((fork, drive)) = self.fork.as_mut().zip(self.drive.as_mut()) else {
            return;
        };
        fork.holding = false;
        if drive.progress != Progress::Running {
            fork.waiting_since = None;
            return;
        }
        if fork.way_out.is_none_or(|out| out.order != drive.order) {
            // One left astray before the robot set off is let out at no height by that.
            let may = [Some(fork.heights()), self.left_lift];
            let may = |mm: &i32| may.iter().flatten().any(|heights| heights.stands_at(*mm));
            fork.leaves_at = sensed.lift_mm.filter(may).or(fork.leaves_at);
        }
        let way_out = match &mut fork.way_out {
            Some(way_out) if way_out.order == drive.order => way_out,
            before => before.insert(WayOut {
                order: drive.order,
                set_off_mm: sensed.lift_mm,
                people_had_it: false,
            }),
        };
        way_out.people_had_it |= sensed.duty.mode.is_taken_over();
        if !way_out.people_had_it || clear {
            return;
        }
        if !sensed.duty.mode.is_automatic() {
            fork.holding = true;
            fork.waiting_since = None;
            return;
        }
        let at_rest = matches!(
            sensed.transfer_device,
            Some(RuntimeMode::Idle | RuntimeMode::Holding)
        );
        let since = *fork.waiting_since.get_or_insert(sensed.now_ms);
        let waits = sensed.now_ms.saturating_sub(since) < fork.fork.wait_ms;
        if waits && (!at_rest || sensed.lift_mm.is_none()) {
            fork.holding = true;
            return;
        }
        let set_off_mm = way_out.set_off_mm;
        if at_rest && set_off_mm.is_some_and(|mm| fork.at(sensed.lift_mm, mm)) {
            fork.way_out = Some(WayOut {
                order: drive.order,
                set_off_mm,
                people_had_it: false,
            });
            fork.waiting_since = None;
            return;
        }
        tracing::warn!(
            "fork: people left the lift at {:?} mm on the way out of the dock, which began at {set_off_mm:?} mm",
            sensed.lift_mm
        );
        drive.progress = Progress::Failed(ActionFailure::LiftHeight);
        fork.short = Some(Shortfall::Transfer);
    }

    /// Watches the transfer device until it stops: done at its goal, or failed. A
    /// fork's lift stopped short of the height it works to fails with the lift's own
    /// cause and raises its alarm, as on the way in.
    ///
    /// The device is judged only on what it reports after it took up the run: before
    /// that it still shows the command before's, running or faulted. A device that
    /// never showed the run and stopped is done only where the lift's height or the
    /// robot's load sensor says where the payload went; without either nothing does,
    /// and the transfer fails as the robot's own action rather than pass for done. A
    /// device that does not take the run up at all fails it so too. See ADR-108.
    fn watch_transfer(&mut self, sensed: &Sensed<'_>) {
        self.watch_home(sensed);
        let silent = self.device_silent(sensed);
        let evidence = self.fork.is_some() || sensed.own_load.is_some();
        let Some(transfer) = &mut self.transfer else {
            return;
        };
        if transfer.command != TransferCommand::Run
            || transfer.progress != Progress::Running
            || !transfer.reported
        {
            return;
        }
        let Some(asked) = transfer.asked else {
            return;
        };
        if !sensed.transfer_answers.is_none_or(|a| a.answers(asked)) {
            if silent {
                tracing::warn!("transfer: the device has not taken up the run");
                transfer.progress = Progress::Failed(ActionFailure::Blocked);
            }
            return;
        }
        let Some(mode) = sensed.transfer_device else {
            transfer.progress = Progress::Failed(ActionFailure::Blocked);
            return;
        };
        if mode == RuntimeMode::Active {
            transfer.started = true;
            return;
        }
        let stopped = matches!(mode, RuntimeMode::Idle | RuntimeMode::Holding);
        if !stopped {
            transfer.progress = Progress::Failed(ActionFailure::Blocked);
            return;
        }
        if !transfer.started && sensed.now_ms.saturating_sub(transfer.since) < TRANSFER_START_MS {
            return;
        }
        if !transfer.started && !evidence {
            tracing::warn!(
                "transfer: the device stopped without ever running, and nothing tells where the payload is"
            );
            transfer.progress = Progress::Failed(ActionFailure::Blocked);
            return;
        }
        let at_height = self
            .fork
            .is_none_or(|fork| fork.at(sensed.lift_mm, fork.work_mm));
        let load_right = sensed.own_load.is_none_or(|loaded| loaded == self.receive);
        transfer.progress = match (at_height, load_right) {
            (true, true) => Progress::Done,
            (false, _) => {
                if let Some(fork) = &mut self.fork {
                    tracing::warn!(
                        "fork: the lift stopped at {:?} mm, not {} mm, on the transfer",
                        sensed.lift_mm,
                        fork.work_mm
                    );
                    fork.short = Some(Shortfall::Transfer);
                }
                Progress::Failed(ActionFailure::LiftHeight)
            }
            // Without signals the robot's own sensor is the only word on where the
            // payload went.
            (true, false) if let Some(checks) = &mut self.unsignalled => {
                checks.mismatch = true;
                Progress::Failed(ActionFailure::LoadMismatch)
            }
            _ => Progress::Failed(ActionFailure::Blocked),
        };
    }
}

/// A robot whose pick, drop or charge ended with it in the dock, and what that work knew
/// of the port: what the robot may drive out by.
#[derive(Debug, Clone)]
pub struct LeftInDock {
    plan: Plan,
    /// The lift heights the fork may drive out at: those it came in at and worked to, or the
    /// one it set off with.
    lift: Option<LiftHeights>,
    ended: HowEnded,
    /// Whether the PIO module still tells of the port.
    hears: Hears,
    /// The slot has a load sensor of its own. See [`DockingModel::senses_load`].
    senses_load: bool,
    /// The slot the work was for; `None` on a robot that carries one payload.
    slot: Option<String>,
    dock: Dock,
}

/// How the work that left a robot in a dock ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HowEnded {
    /// With the payload on its way: it may hang between the robot and the equipment until the
    /// sensors say otherwise.
    OnItsWay,
    /// Failed before or after its payload moved, which is at the one or the other.
    AtOneEnd,
    /// Well, the robot told to stay.
    Done {
        /// Neither people nor an emergency stop have had the robot since it docked for the
        /// work: another transfer may start where it stands.
        alone: bool,
    },
}

/// What the PIO module of a robot left in a dock hears.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hears {
    /// The port the work was at.
    Port,
    /// The equipment of later work there: nothing of the port.
    Other,
    /// The port once more, from its first sample that answers on.
    PortAgain,
}

/// Why a robot may not drive out of the dock it stands in. The fleet knows each by its words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum StaysInDock {
    /// Its transfer device moves, or cannot be told to stand still.
    #[error("{DEVICE_MOVES}")]
    DeviceMoves,
    /// The fork stands elsewhere than at the heights it comes in at and works to, or than
    /// the one it set off with, where it may touch the payload or the port, or its height
    /// cannot be read.
    #[error("{LIFT_BETWEEN}")]
    LiftBetween,
    /// Its load sensor, the equipment's and the fleet's word do not agree on where the
    /// payload is, or after a transfer that failed on its way one of the sensors cannot be
    /// read: the payload may hang between the robot and the equipment.
    #[error("{PAYLOAD_BETWEEN}")]
    PayloadBetween,
}

impl StaysInDock {
    /// Every reason.
    pub const ALL: [Self; 3] = [Self::DeviceMoves, Self::LiftBetween, Self::PayloadBetween];
}

/// What a robot about to drive out of a dock reads of itself and the port.
#[derive(Debug, Clone)]
pub struct AboutToLeave {
    /// The transfer device's mode, or `None` when the robot has none.
    pub device: Option<RuntimeMode>,
    /// The lift's height above its down end-stop, in mm.
    pub lift_mm: Option<i32>,
    /// The load sensor of the slot the robot's last work in the dock was for.
    pub own_load: Option<bool>,
    /// What the PIO module last heard.
    pub pio: PioHeard,
    /// What the fleet says is aboard for the drive, in every slot.
    pub told: LoadAboard,
}

impl LeftInDock {
    /// The slot the work was for; `None` on a robot that carries one payload.
    #[must_use]
    pub fn slot(&self) -> Option<&str> {
        self.slot.as_deref()
    }

    /// The PIO peer to go on listening to with every line down.
    #[must_use]
    pub fn peer(&self) -> Option<probe_device::PioPeer> {
        self.plan.peer
    }

    /// Whether the module no longer listens to the port, later work in the dock having had
    /// it talk to other equipment.
    #[must_use]
    pub fn is_unheard(&self) -> bool {
        self.hears == Hears::Other
    }

    /// The module talks to other equipment from here on.
    pub fn heard_elsewhere(&mut self) {
        self.hears = Hears::Other;
    }

    /// The module was told to listen to the port again.
    pub fn heard_again(&mut self) {
        if self.is_unheard() {
            self.hears = Hears::PortAgain;
        }
    }

    /// Whether another transfer may start where the robot stands.
    #[must_use]
    pub fn follows(&self) -> bool {
        self.ended == HowEnded::Done { alone: true }
    }

    /// People had the robot, or an emergency stop took it: whatever comes next comes out of
    /// the dock and goes in anew.
    pub fn interrupted(&mut self) {
        if let HowEnded::Done { alone } = &mut self.ended {
            *alone = false;
        }
    }

    /// The robot set off out of the dock, let go by what it read there, and stands in it
    /// still: its payload hangs no more, and whatever comes next goes in anew.
    pub fn set_off(&mut self) {
        self.interrupted();
        if self.ended == HowEnded::OnItsWay {
            self.ended = HowEnded::AtOneEnd;
        }
    }

    /// Whether a robot at `at` still stands in the dock, nearer its contact node than one
    /// that has reached the entry node: people may have driven it out. Where the two nodes'
    /// arrival distances meet, it is out once it stands nearer the entry node.
    #[must_use]
    pub fn holds(&self, at: Pose) -> bool {
        let (into, (x, y)) = (&self.dock.into, self.dock.entry);
        let entered = self
            .dock
            .out
            .arrival_m
            .unwrap_or(DEFAULT_NODE_ARRIVAL_RADIUS_M);
        let contact = into.arrival_m.unwrap_or(DEFAULT_NODE_ARRIVAL_RADIUS_M);
        let depth = (into.x - x).hypot(into.y - y) - entered;
        let (from_contact, from_entry) = (
            (at.x - into.x).hypot(at.y - into.y),
            (at.x - x).hypot(at.y - y),
        );
        let out = from_entry <= entered && from_entry < from_contact;
        from_contact < depth.max(contact) && !out
    }

    /// Why the robot may not drive out of the dock as `seen`; `None` when it may.
    ///
    /// What is not known holds it only after a transfer that failed on its way, when the
    /// payload may hang there: then the robot's load sensor must read, and so must the
    /// port's where it trades signals. At a port that trades none, the fleet's word stands
    /// for a sensor the robot does not have, never for one it cannot read. A payload neither
    /// sensor sees holds the robot
    /// only where the fleet says one is aboard: people may have carried it off. After a
    /// transfer done, the equipment may have the next payload there already: its sensor then
    /// tells nothing.
    #[must_use]
    pub fn stays(&self, seen: &AboutToLeave) -> Option<StaysInDock> {
        self.plan.direction?;
        // One yet to let go of a stop just reset stands still.
        if matches!(seen.device, Some(RuntimeMode::Active | RuntimeMode::Error)) {
            return Some(StaysInDock::DeviceMoves);
        }
        let astray = |lift: LiftHeights| seen.lift_mm.is_none_or(|mm| !lift.stands_at(mm));
        if self.lift.is_some_and(astray) {
            return Some(StaysInDock::LiftBetween);
        }
        // The material signal answers no line of the robot's: one heard before the lines
        // went down, a moment ago, still tells, but for one of other equipment.
        let of_other = self.hears == Hears::PortAgain && seen.pio.stale;
        let heard = seen.pio.sample.filter(|_| !of_other);
        self.payload_between(seen.own_load, heard, &seen.told)
            .then_some(StaysInDock::PayloadBetween)
    }

    /// Whether the payload may stand between the robot and the port, for all that the
    /// load sensor `own` of the slot, what the PIO module hears and the fleet's word `told`
    /// say. What the robot's other slots hold tells nothing of it. See
    /// [`stays`](Self::stays).
    fn payload_between(
        &self,
        own: Option<bool>,
        heard: Option<PioSample>,
        told: &LoadAboard,
    ) -> bool {
        let material = self.plan.roles.material;
        let port_tells = self.plan.signalled() && material != 0;
        let at_port = heard
            .filter(|_| port_tells && !self.is_unheard())
            .filter(|sample| sample.link == probe_device::PioLink::Connected)
            .map(|sample| self.plan.from_lines(sample.inputs) & material != 0);
        let of_slot = self.slot.as_ref().map(|slot| told.in_slot(slot));
        let aboard = match of_slot.as_ref().unwrap_or(told) {
            LoadAboard::Empty => Some(false),
            LoadAboard::Unknown => None,
            LoadAboard::Laden(_) => Some(true),
            LoadAboard::PartlyKnown(slots) => (!slots.payloads().is_empty()).then_some(true),
        };
        let own_told_otherwise = own.zip(aboard).is_some_and(|(own, aboard)| own != aboard);
        let on_both = at_port == Some(true) && own.or(aboard) == Some(true);
        let disagree =
            own_told_otherwise || (on_both && !matches!(self.ended, HowEnded::Done { .. }));
        let known = if port_tells {
            own.is_some() && at_port.is_some()
        } else {
            own.is_some() || (!self.senses_load && aboard.is_some())
        };
        disagree || (self.ended == HowEnded::OnItsWay && !known)
    }
}

/// What a robot model brings to a docking. See ADR-094.
#[derive(Debug, Clone)]
pub struct DockingModel {
    /// The faces its transfer devices work through. None is one device at the
    /// front, worked from the body centre ([`TransferSide::FRONT`]).
    pub sides: Vec<TransferSide>,
    /// The faces its charge contacts sit on, which a charger's dock turns in
    /// instead. None is contacts at the front.
    pub charge_sides: Vec<TransferSide>,
    /// Its own docking tolerance, where the port sets none.
    pub tolerance: Option<DockTolerance>,
    /// How it drives: which ways it can travel holding a heading.
    pub kinematics: KinematicsModel,
    /// Its legs' settings, as its path follower drives them.
    pub tuning: LegTuning,
    /// The fork on its lift, when it works ports with one rather than a conveyor.
    pub fork: Option<Fork>,
    /// The slot the payload moves through has a load sensor of its own: one that cannot be
    /// read is then out of order, not missing. On a robot of several slots, for work not
    /// known yet, that every one of them has.
    pub senses_load: bool,
    /// A payload sensor looks into a port that trades no signals from the dock's entry
    /// node. From inside the dock it tells nothing.
    pub looks_in: bool,
}

impl Default for DockingModel {
    /// A differential robot with one conveyor at the front, which senses no load.
    fn default() -> Self {
        Self {
            sides: Vec::new(),
            charge_sides: Vec::new(),
            tolerance: None,
            kinematics: KinematicsModel::Differential,
            tuning: LegTuning::default(),
            fork: None,
            senses_load: false,
            looks_in: false,
        }
    }
}

/// How a robot works a port with the fork on its lift, heights in mm. See
/// [`ForkSection`] and ADR-094.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fork {
    /// The fork's top above the floor at the lift's down end-stop.
    pub lowered_mm: i32,
    /// The same at its up end-stop.
    pub raised_mm: i32,
    /// How far under the load surface a pick comes in and a drop sets down to.
    pub under_mm: i32,
    /// How far over the load surface a drop comes in and a pick lifts to.
    pub over_mm: i32,
    /// A height this close counts as reached.
    pub tolerance_mm: i32,
    /// The robot leaves the entry node only this close to the height it comes in
    /// at; `None` leaves at once.
    pub leave_within_mm: Option<i32>,
    /// How long the robot waits at the entry node for the lift to come within
    /// `leave_within_mm`, in ms.
    pub wait_ms: u64,
}

impl From<&ForkSection> for Fork {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the section keeps the wait between 0 and an hour"
    )]
    fn from(section: &ForkSection) -> Self {
        Self {
            lowered_mm: section.lowered_mm,
            raised_mm: section.raised_mm,
            under_mm: section.under_mm,
            over_mm: section.over_mm,
            tolerance_mm: section.tolerance_mm,
            leave_within_mm: section.leave_within_mm,
            wait_ms: (section.wait_s * 1000.0).round() as u64,
        }
    }
}

impl Fork {
    /// The lift heights to come in at and to work to at a port whose load surface
    /// stands `surface_mm` above the floor at its contact node, for a pick
    /// (`receive`) or a drop.
    ///
    /// # Errors
    /// [`OUT_OF_REACH`] when either lies outside the lift's travel.
    fn heights(&self, surface_mm: i32, receive: bool) -> Result<(i32, i32), &'static str> {
        let under = surface_mm.saturating_sub(self.under_mm + self.lowered_mm);
        let over = surface_mm.saturating_add(self.over_mm - self.lowered_mm);
        if under < 0 || over > self.raised_mm - self.lowered_mm {
            return Err(OUT_OF_REACH);
        }
        Ok(if receive {
            (under, over)
        } else {
            (over, under)
        })
    }
}

/// Why a robot with a fork refuses a port whose height above its contact node the
/// Fleet did not send.
pub const NO_OFFSET: &str = "equipment: the port's offset from its contact node is missing, so the fork has no height to work it at";
/// Why a robot refuses work at a contact node the layout draws no dock at: it has no
/// way into the equipment.
pub const NOT_A_DOCK: &str =
    "equipment: the layout draws no dock at the contact node, so this robot has no way in";
/// Why a robot refuses a port whose load surface lies too low for its fork to come
/// in under it, or too high to lift a payload over it.
pub const OUT_OF_REACH: &str =
    "equipment: the port's load surface lies outside where this robot's fork can work it";
/// Why a robot refuses work at a dock it stands inside without standing docked there, as
/// after a halt on the way in: the handshake starts at the entry node, and a robot inside
/// does not turn to get there. A drive out by the link back out comes first. One that
/// stands docked is not refused: a charge starts where it stands, and a pick or drop comes
/// out by itself first.
pub const IN_THE_DOCK: &str = "equipment: the robot stands inside the dock, past its entry node; it must drive out by the link back out before work there starts";
/// Why a robot refuses to finish a transfer from midway at a port whose protocol does not
/// say that its equipment takes one up there.
pub const MIDWAY_NOT_TAKEN_UP: &str =
    "equipment.midway: the port's protocol takes up no transfer that stopped part way";
/// Why a robot refuses to finish a transfer from midway anywhere but docked at the port: the
/// payload hangs between the two, and any drive would drag it.
pub const MIDWAY_NOT_DOCKED: &str = "equipment.midway: only a robot that stands docked at the port, with no route to drive, finishes a transfer that stopped part way";
/// Why a robot refuses to start a transfer docked since the one before: it knows one start
/// from inside a dock, which is to come out and drive in again, and the fleet asked for
/// another.
pub const NO_DOCKED_START: &str = "equipment.already_docked: this robot starts no pick or drop where the one before left it docked";
/// Why the robot refuses a transfer that follows on in the dock at a port whose protocol
/// takes none up so.
pub const NOT_FOLLOWED_ON: &str = "equipment.already_docked: the port's protocol takes up no transfer that follows on in the dock";
/// Why the robot refuses to follow on at a port that it looks into from the entry node before
/// it goes in: from inside the dock its sensor cannot tell whether the payload is there.
pub const CANNOT_LOOK_IN: &str = "equipment.already_docked: this robot looks into the port from the entry node, and cannot from inside the dock";
/// Why the robot refuses to follow on where it does not know its last work to have ended well
/// and to have been left alone since: it failed, people or an emergency stop had the robot,
/// or the robot has started since.
pub const NOT_LEFT_DOCKED: &str = "equipment.already_docked: this robot does not know its last transfer here to have ended well with nobody at it since; it is to come out of the dock and go in again";
/// Why the robot refuses to follow on where it does not stand docked for it.
pub const NOT_DOCKED: &str = "equipment.already_docked: only a robot that stands docked at the port, with no route to drive, follows on there";
/// Why a robot refuses to charge at a charger whose entry link, driven as drawn,
/// turns none of its charge contacts into the dock. The fleet does not judge it:
/// where the contacts sit is the robot model's own.
pub const CHARGE_SIDE_AWAY: &str = "equipment: driving the charger's entry link as drawn turns none of this robot's charge contacts into the dock";

impl DockingModel {
    /// Whether this robot can work a port through `dock`, and its heading on the
    /// contact node if so: it can drive the way in and the way back out as drawn,
    /// leaving with the heading it arrived with since it does not turn in the dock,
    /// and arrives with a transfer side facing into the dock, or a face its charge
    /// contacts sit on when it comes to `charge`. A way in without a rule of its
    /// own is driven forward along the link. See ADR-094.
    ///
    /// # Errors
    /// The refusal to name: [`CANNOT_DRIVE_ENTRY`], [`TRANSFER_SIDE_AWAY`] or
    /// [`CHARGE_SIDE_AWAY`].
    pub fn judge(&self, dock: &Dock, charge: bool) -> Result<f64, &'static str> {
        let mut follower = PathFollower::new(self.kinematics, 1.0, 1.0);
        follower.set_leg_tuning(self.tuning);
        let (x, y) = dock.entry;
        let inward = (dock.into.y - y).atan2(dock.into.x - x);
        let (into, out) = (ruled(&dock.into), ruled(&dock.out));
        let heading = follower
            .heading_of(dock.entry, &into)
            .map_err(|_| CANNOT_DRIVE_ENTRY)?
            .unwrap_or(inward);
        // A robot that travels along its heading closes on a fixed-heading link's
        // line by steering across it inside the dock, and whether it settles before
        // the end rests on its gains and speed: such a link must run along its
        // heading as closely as a tangent rule must.
        let tight = LegTuning {
            depart_rad: probe_robot::path_follower::OFFSET_EPS,
            ..self.tuning
        };
        let along_its_heading = |from: (f64, f64), leg: &Waypoint| match leg.leg.attitude {
            Attitude::Fixed { heading } => {
                tight.holds_heading(self.kinematics, from, (leg.x, leg.y), heading)
            }
            Attitude::Free | Attitude::Tangent { .. } => true,
        };
        if !along_its_heading(dock.entry, &into) || !along_its_heading((into.x, into.y), &out) {
            return Err(CANNOT_DRIVE_ENTRY);
        }
        follower
            .check(&[into, out], x, y, heading)
            .map_err(|_| CANNOT_DRIVE_ENTRY)?;
        let (faces, away) = if charge {
            (or_front(&self.charge_sides), CHARGE_SIDE_AWAY)
        } else {
            (self.sides(), TRANSFER_SIDE_AWAY)
        };
        faces
            .iter()
            .any(|side| {
                delta_theta(heading + side.angle_rad, inward).abs() <= self.tuning.depart_rad
            })
            .then_some(heading)
            .ok_or(away)
    }

    /// Whether this robot, standing at `at`, can finish `step`'s transfer from midway
    /// through `dock`: the port's protocol takes one up, and the robot stands docked there
    /// within the port's docking tolerance, or the model's.
    ///
    /// # Errors
    /// The refusal to name: [`MIDWAY_NOT_TAKEN_UP`] or [`MIDWAY_NOT_DOCKED`].
    pub fn judge_midway(
        &self,
        step: &EquipmentStep,
        dock: &Dock,
        at: Pose,
    ) -> Result<(), &'static str> {
        let taken_up = step.direction.is_some()
            && (step.protocol.as_ref()).is_some_and(|protocol| protocol.body.finish_midway);
        if !taken_up {
            return Err(MIDWAY_NOT_TAKEN_UP);
        }
        self.stands_docked(step, dock, at)
            .then_some(())
            .ok_or(MIDWAY_NOT_DOCKED)
    }

    /// Whether this robot, standing at `at`, can take up `step`'s transfer where the one
    /// before left it in `dock`: it follows on in a dock at all, the port's protocol takes
    /// one up so, and the robot stands docked for it within the port's docking tolerance, or
    /// the model's. One turned for another of its slots does not.
    ///
    /// # Errors
    /// The refusal to name: [`NO_DOCKED_START`], [`NOT_FOLLOWED_ON`] or [`NOT_DOCKED`].
    pub fn judge_docked(
        &self,
        step: &EquipmentStep,
        dock: &Dock,
        at: Pose,
    ) -> Result<(), &'static str> {
        if step.direction.is_none() {
            return Err(NO_DOCKED_START);
        }
        self.follows_on_at(step)?;
        self.stands_docked(step, dock, at)
            .then_some(())
            .ok_or(NOT_DOCKED)
    }

    /// Whether the robot may stay in a dock after a transfer and take the next up there. A
    /// fork stands under the payload it has just set down, and moving to the height it comes
    /// in at for the next would touch it.
    #[must_use]
    pub const fn follows_on(&self) -> bool {
        self.fork.is_none()
    }

    /// Whether the robot may stay in the dock at the port of `step` for the next transfer
    /// there, or start `step` so.
    ///
    /// # Errors
    /// The refusal to name: [`NO_DOCKED_START`], [`NOT_FOLLOWED_ON`] or [`CANNOT_LOOK_IN`].
    pub fn follows_on_at(&self, step: &EquipmentStep) -> Result<(), &'static str> {
        if !self.follows_on() {
            return Err(NO_DOCKED_START);
        }
        if !takes_next_docked(step) {
            return Err(NOT_FOLLOWED_ON);
        }
        let plan = dispatch::plan_for(step).ok().flatten();
        if self.looks_in && plan.is_some_and(|plan| !plan.signalled()) {
            return Err(CANNOT_LOOK_IN);
        }
        Ok(())
    }

    /// Whether a robot at `at` stands docked in `dock` for `step`'s transfer: as near its
    /// contact node as a precise stop ends where no tolerance is set, the node's arrival
    /// distance being for a robot that drives on to it.
    fn stands_docked(&self, step: &EquipmentStep, dock: &Dock, at: Pose) -> bool {
        let tolerance = step.dock_tolerance.or(self.tolerance);
        let near = |way: &Way| {
            tolerance.is_some() || (at.x - way.dock.x).hypot(at.y - way.dock.y) <= NODE_PRECISE_M
        };
        Way::through(dock, at, self, false)
            .is_ok_and(|way| way.comes_out && near(&way) && within(at, way.dock, tolerance))
    }

    /// How it drives into a dock, as it tells the fleet when it announces itself:
    /// the kinematics, faces and tolerance [`judge`](Self::judge) works from, so the
    /// fleet keeps it from the docks it would refuse. `None` for kinematics the
    /// contract has no name for. See ADR-094.
    #[must_use]
    pub fn announced(&self) -> Option<AnnouncedDrive> {
        let kinematics = match self.kinematics {
            KinematicsModel::Differential => Kinematics::Differential,
            KinematicsModel::Mecanum => Kinematics::Mecanum,
            KinematicsModel::SingleSteer => Kinematics::SingleSteer,
            KinematicsModel::DoubleSteer => Kinematics::DoubleSteer,
            _ => return None,
        };
        Some(AnnouncedDrive {
            kinematics,
            transfer_sides_mrad: self.sides.iter().map(|side| mrad(side.angle_rad)).collect(),
            depart_mrad: mrad(self.tuning.depart_rad).unsigned_abs(),
            // A model drives the curves it sets a lateral limit for.
            follows_curves: self.tuning.curve_lateral_accel.is_some(),
            // Every model drives a route on from the link it stands on.
            joins_links: true,
            // It stands on nodes: a release that ends between two is refused.
            stops_on_links: false,
            takes_speed_caps: true,
        })
    }

    /// The sides its transfer devices work through.
    fn sides(&self) -> &[TransferSide] {
        or_front(&self.sides)
    }
}

/// Whether the port of `step` takes up another transfer with the robot still docked.
#[must_use]
pub fn takes_next_docked(step: &EquipmentStep) -> bool {
    let protocol = step.protocol.as_ref();
    protocol.is_some_and(|protocol| protocol.body.follow_on)
}

/// `faces`, or the front for none.
fn or_front(faces: &[TransferSide]) -> &[TransferSide] {
    if faces.is_empty() {
        &[TransferSide::FRONT]
    } else {
        faces
    }
}

/// `rad` in whole milliradians.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a robot's angles are within a turn or two"
)]
fn mrad(rad: f64) -> i32 {
    (rad * 1000.0).round() as i32
}

/// The drives of one docking: the poses a drive in and a drive out end on, and
/// the waypoints each drives.
#[derive(Debug, Clone)]
struct Way {
    /// Where the robot stands docked.
    dock: Pose,
    /// Where the robot stands once out.
    undock: Pose,
    /// Onto the point the robot enters from, when it stopped off it: a drive to a
    /// node ends near it rather than on it.
    approach: Option<Waypoint>,
    into: Waypoint,
    out: Waypoint,
    /// The contact node's arrival radius, in m: within it the fork's lift must
    /// stand at its height.
    near_m: f64,
    /// How far from where it stood the robot still stands in front of the dock, m: the
    /// entry node's arrival distance.
    near_entry_m: f64,
    /// The largest heading error a drive sets off with in the dock, rad.
    depart_rad: f64,
    /// The robot stands docked at the charger it charges at, as after a restart
    /// there or a charge people stopped, or at the port whose transfer it finishes from
    /// midway or follows on with: the drive in is done where it stands, until the robot
    /// first drives out.
    in_place: bool,
    /// The robot stands docked at the port it picks from or drops at, and comes out first.
    comes_out: bool,
}

impl Way {
    /// The way through `dock`, from a robot standing at `at`: the way in and out
    /// as [`ruled`], each ending with the heading the robot holds in the dock.
    /// A robot standing [`inside`] it is refused with [`IN_THE_DOCK`], unless it stands
    /// docked already ([`at_contact`]): it then charges where it stands, and to pick or
    /// drop comes out first, from no farther off the way out than a robot people left on
    /// it may. A dock the robot comes to `charge` at is judged by its charge contacts.
    fn through(dock: &Dock, at: Pose, model: &DockingModel, charge: bool) -> Result<Self, String> {
        let heading = model.judge(dock, charge).map_err(str::to_owned)?;
        let inside = inside(dock, at);
        let docked = inside && at_contact(dock, at, heading, model);
        let (x, y) = dock.entry;
        let held = |waypoint: &Waypoint| Waypoint {
            theta: Some(heading),
            ..ruled(waypoint)
        };
        let way = Self {
            dock: Pose {
                x: dock.into.x,
                y: dock.into.y,
                theta: heading,
            },
            undock: Pose {
                x,
                y,
                theta: heading,
            },
            // One that comes out first ends on the entry node.
            approach: approach(dock, at, model).filter(|_| !inside),
            into: held(&dock.into),
            out: held(&dock.out),
            near_m: dock.into.arrival_m.unwrap_or(DEFAULT_NODE_ARRIVAL_RADIUS_M),
            near_entry_m: dock.out.arrival_m.unwrap_or(DEFAULT_NODE_ARRIVAL_RADIUS_M),
            depart_rad: model.tuning.depart_rad,
            in_place: charge && docked,
            comes_out: false,
        };
        let comes_out = !charge && docked && way.on_line_out(at);
        if inside && !way.in_place && !comes_out {
            return Err(IN_THE_DOCK.to_owned());
        }
        Ok(Self { comes_out, ..way })
    }

    /// Whether a robot people left at `at` stands on the way out of the dock, on its line
    /// between the two nodes and headed as it is driven; `None` where the way out ends,
    /// within the entry node's arrival distance.
    fn stands_on_way_out(&self, at: Pose) -> Option<bool> {
        let from = self.undock;
        let out = (at.x - from.x).hypot(at.y - from.y) <= self.near_entry_m;
        (!out).then(|| self.on_line_out(at))
    }

    /// Whether `at` lies on the line of the way out, headed as it is driven, however near
    /// the entry node.
    fn on_line_out(&self, at: Pose) -> bool {
        let (from, to) = (self.undock, self.dock);
        let (dx, dy) = (to.x - from.x, to.y - from.y);
        let length = dx.hypot(dy).max(f64::EPSILON);
        let (ox, oy) = (at.x - from.x, at.y - from.y);
        let ahead = (ox * dx + oy * dy) / length;
        let aside = (ox * dy - oy * dx).abs() / length;
        (0.0..=length + NODE_PRECISE_M).contains(&ahead)
            && aside <= NODE_PRECISE_M
            && delta_theta(at.theta, from.theta).abs() <= self.depart_rad
    }
}

/// Whether `at` stands docked on the contact node of `dock`, held at `heading`:
/// within the node's arrival radius, and turned no farther off than a leg may
/// start without a turn, as the way out starts.
fn at_contact(dock: &Dock, at: Pose, heading: f64, model: &DockingModel) -> bool {
    let reach = dock.into.arrival_m.unwrap_or(DEFAULT_NODE_ARRIVAL_RADIUS_M);
    (at.x - dock.into.x).hypot(at.y - dock.into.y) <= reach
        && delta_theta(heading, at.theta).abs() <= model.tuning.depart_rad
}

/// `waypoint` as a docking drives it: precise whatever the link says, so the robot
/// slows and stops to the millimetre beside the equipment and its safety fields
/// know the stage, and forward along the link where the link draws no rule, since a
/// leg without one turns toward its end and this one ends in the dock. The link's
/// speed limit stays: the slow end of a precise leg does not stand for it.
pub(crate) fn ruled(waypoint: &Waypoint) -> Waypoint {
    let attitude = match waypoint.leg.attitude {
        Attitude::Free => Attitude::Tangent { offset: 0.0 },
        drawn => drawn,
    };
    waypoint.clone().with_leg(Leg {
        attitude,
        precise: true,
        ..waypoint.leg
    })
}

/// Whether `at` lies past the entry node of `dock`, toward its contact node, by
/// more than the entry node's arrival radius: farther in than a drive to the entry
/// node ends, where only a docking leaves a robot.
///
/// The entry node's radius counts only short of the contact node's: one drawn to
/// reach it must not let a robot standing docked start work as if it stood outside.
/// A dock whose two radii overlap leaves the entry node itself, the promotion gate
/// refusing such a dock.
pub(crate) fn inside(dock: &Dock, at: Pose) -> bool {
    let (x, y) = dock.entry;
    let length = (dock.into.x - x).hypot(dock.into.y - y);
    let contact = dock.into.arrival_m.unwrap_or(DEFAULT_NODE_ARRIVAL_RADIUS_M);
    let reach = dock
        .out
        .arrival_m
        .unwrap_or(DEFAULT_NODE_ARRIVAL_RADIUS_M)
        .min((length - contact).max(0.0));
    along(dock, at).is_some_and(|(ahead, _)| ahead > reach)
}

/// Where `at` lies against the entry line of `dock`, in m: how far past the entry
/// node toward the contact node, and how far to either side. `None` for a dock
/// whose two nodes coincide.
fn along(dock: &Dock, at: Pose) -> Option<(f64, f64)> {
    let (x, y) = dock.entry;
    let (dx, dy) = (dock.into.x - x, dock.into.y - y);
    let length = dx.hypot(dy);
    let (ox, oy) = (at.x - x, at.y - y);
    (length > 0.0).then(|| {
        (
            (ox * dx + oy * dy) / length,
            (ox * dy - oy * dx).abs() / length,
        )
    })
}

/// A precise leg onto the entry node of `dock` for a robot standing at `at` off
/// it. None for one that stopped past it on the entry line: that robot drives in
/// from where it stands, where going back would turn it round twice.
fn approach(dock: &Dock, at: Pose, model: &DockingModel) -> Option<Waypoint> {
    let (x, y) = dock.entry;
    let off = model.tuning.arrive_offset_m;
    let on_the_line = along(dock, at).is_some_and(|(ahead, aside)| ahead > 0.0 && aside <= off);
    ((x - at.x).hypot(y - at.y) > off && !on_the_line).then(|| {
        Waypoint::new(x, y).with_leg(Leg {
            attitude: Attitude::Tangent { offset: 0.0 },
            turn_at_start: true,
            precise: true,
            speed_limit: None,
        })
    })
}

/// Who moves the robot, for the handshake executor. A robot on automatic that does not know
/// its place is nobody's to drive: what waits for automatic waits for its place too, its
/// step's time standing still.
pub(crate) const fn mode_of(duty: &DutySample) -> Mode {
    if duty.mode.is_taken_over() {
        Mode::People
    } else if duty.mode.is_automatic() && duty.localized {
        Mode::Automatic
    } else {
        Mode::Unknown
    }
}

/// Whether `pose` stands at `goal` within `tolerance`; anywhere does without one.
fn within(pose: Pose, goal: Pose, tolerance: Option<DockTolerance>) -> bool {
    tolerance.is_none_or(|t| {
        (pose.x - goal.x).hypot(pose.y - goal.y) <= t.position_m
            && delta_theta(pose.theta, goal.theta).abs() <= t.heading_rad
    })
}

/// The robot process's ends that a handshake drives.
pub struct Robot<'a> {
    /// Paths and stages of work.
    pub control: ControlSender,
    /// Where the robot stands.
    pub motion: &'a watch::Receiver<MotionSample>,
    /// What the robot's runtime is doing.
    pub duty: &'a watch::Receiver<DutySample>,
    /// The runtime's events, subscribed before the handshake begins.
    pub events: broadcast::Receiver<RuntimeEvent>,
    /// The PIO module.
    pub pio: Option<&'a mut PioHandle>,
    /// The transfer device, if the robot has one.
    pub transfer: Option<&'a AttachmentEnds>,
    /// The transfer device has a load sensor of its own. Without one, its load flag
    /// says nothing, and a transfer is judged without it.
    pub senses_load: bool,
    /// The payload sensors that check the upstream at equipment that trades no
    /// signals.
    pub sensing: TransferSensing,
    /// The charge contactor, if the robot has one to charge with.
    pub charge: Option<ChargeContactor>,
    /// Set by the fleet's cancel to stop the charge under way.
    pub stop: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    /// The marker telling the next start that the robot stood docked, when the robot
    /// has a data directory to keep it in.
    pub dock_marker: Option<DockMarker>,
    /// The robot's raised alarms and how this model grades them, for the alarms on
    /// which it ends a charge itself.
    pub alarms: Option<(&'a watch::Receiver<ActiveAlarms>, &'a AlarmTable)>,
    /// The fleet keeps the robot docked once the work ends: it does not drive out. See
    /// [`Executor::stay_docked`].
    pub stays: bool,
    /// The robot checks its charge contactor after the charge. See
    /// [`PortWork::check_contactor_after_charge`].
    pub checks_contactor: bool,
    /// The robot checks its steering after the charge, its runtime's check taking at
    /// most this long, in ms. See [`PortWork::check_steering_after_charge`].
    pub checks_steer: Option<u64>,
    /// Where the check after the charge is shown, every cycle from its start: the
    /// last one stands there once the handshake is over, until the next one starts.
    pub after_charge: Option<&'a watch::Sender<Option<SelfCheck>>>,
    /// Set once the robot stands docked on the contact node, for the fleet to read
    /// how far along its route it has got.
    pub docked: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    /// Told once, as the payload may first move: the transfer device is told to
    /// run, or a load sensor sees the payload leave where it stood. Driving into
    /// the dock moves no payload; dropped untold, the handshake ended first.
    pub payload_moves: Option<tokio::sync::oneshot::Sender<()>>,
    /// Told once, as the payload has landed, the robot still in the dock. Dropped
    /// untold, the handshake ended before it did.
    pub payload_landed: Option<tokio::sync::oneshot::Sender<()>>,
    /// What the robot's last work left it with in the dock that ended in: read as this
    /// work ends, and written over by what it leaves. See [`PortWork::stands_with`].
    pub in_dock: Option<&'a std::sync::Mutex<Option<LeftInDock>>>,
    /// The slot that work was for, where the robot has it.
    pub left: Option<&'a DeckSlot>,
    /// The robot's slots, and the one this work is for.
    pub deck: Option<(&'a Deck, Option<&'a str>)>,
    /// What the fleet says is aboard for this work, in every slot.
    pub told: LoadAboard,
    /// Whether the robot's link still holds the task the handshake is for; `None`
    /// for a handshake no link runs, which always does.
    pub on_task: Option<&'a (dyn Fn() -> bool + Send + Sync)>,
}

/// How a handshake ended.
#[derive(Debug, Clone)]
pub struct Ended {
    /// Done, or failed as the Fleet reads it.
    pub result: Result<(), HandshakeFailure>,
    /// Who stopped the charge before the charger ended it, if anyone did.
    pub stopped: Option<ChargeStop>,
    /// The robot was pulled off the charger.
    pub moved_off: bool,
    /// A person moved the robot from in front of the dock before it drove in: the
    /// handshake ended there, failed, with nothing done.
    pub turned_back: bool,
    /// The robot stands in the dock its work ended in. See [`PortWork::stands_with`].
    pub in_dock: Option<LeftInDock>,
    /// It halted where it stands, its PIO lines as its last cycle left them until people
    /// reset it.
    pub halted: bool,
}

impl<'a> Robot<'a> {
    /// The ends of the robot process behind `control`, with its PIO module and
    /// transfer device.
    #[must_use]
    pub fn of(
        control: &'a AsyncHandle,
        pio: Option<&'a mut PioHandle>,
        transfer: Option<&'a AttachmentEnds>,
    ) -> Self {
        Self {
            control: control.sender(),
            motion: &control.motion_rx,
            duty: &control.duty_rx,
            events: control.subscribe_events(),
            pio,
            transfer,
            senses_load: false,
            sensing: TransferSensing::default(),
            charge: None,
            stop: None,
            dock_marker: None,
            alarms: None,
            stays: false,
            checks_contactor: false,
            checks_steer: None,
            after_charge: None,
            docked: None,
            payload_moves: None,
            payload_landed: None,
            in_dock: None,
            left: None,
            deck: None,
            told: LoadAboard::Unknown,
            on_task: None,
        }
    }

    /// Has `work` end its charge as this robot is told to, and run the checks after
    /// it that the robot's model asks for.
    fn set_up(&self, work: &mut PortWork) {
        if self.stays {
            work.stay_docked();
        }
        if self.checks_contactor {
            work.check_contactor_after_charge();
        }
        if let Some(limit_ms) = self.checks_steer {
            work.check_steering_after_charge(limit_ms);
        }
        if let Some(before) = self.left_in_dock() {
            work.goes_on_from(&before, self.told.clone());
        }
    }

    /// What the last work left the robot with in the dock it stands in still.
    fn left_in_dock(&self) -> Option<LeftInDock> {
        let at = self.motion.borrow().pose;
        let kept = self.in_dock?.lock().unwrap_or_else(PoisonError::into_inner);
        kept.clone().filter(|before| before.holds(at))
    }
}

/// The paths the runtime said the end of since the last cycle.
#[derive(Debug, Default)]
struct PathEnds {
    completed: Vec<Uuid>,
    /// Refused or failed.
    dropped: Vec<Uuid>,
    /// Of `dropped`, the stops missed for this work to retry.
    missed: Vec<Uuid>,
    /// Let go for a stop.
    stopped: Vec<Uuid>,
}

/// Takes the runtime's events since the last cycle into `ends`.
fn drain_paths(events: &mut broadcast::Receiver<RuntimeEvent>, ends: &mut PathEnds) {
    let PathEnds {
        completed,
        dropped,
        missed,
        stopped,
    } = ends;
    completed.clear();
    dropped.clear();
    missed.clear();
    stopped.clear();
    loop {
        match events.try_recv() {
            Ok(RuntimeEvent::NavigationCompleted { task_id }) => completed.push(task_id),
            Ok(RuntimeEvent::NavigationDropped { task_id, .. }) => stopped.push(task_id),
            Ok(RuntimeEvent::NavigationFailed {
                task_id,
                retried: true,
                ..
            }) => {
                dropped.push(task_id);
                missed.push(task_id);
            }
            Ok(
                RuntimeEvent::NavigationRefused { task_id }
                | RuntimeEvent::NavigationFailed { task_id, .. },
            ) => dropped.push(task_id),
            Ok(_) | Err(tokio::sync::broadcast::error::TryRecvError::Lagged(_)) => {}
            Err(_) => break,
        }
    }
}

/// Writes the dock marker when the robot may stand on the dock, removes it when it
/// has driven out. A marker that cannot be written does not stop the work; the robot
/// says its store is failing until a write succeeds again.
pub(crate) async fn mark_dock(
    marker: Option<&DockMarker>,
    docked_at: Option<&str>,
    control: &ControlSender,
) {
    let Some(marker) = marker else {
        return;
    };
    match docked_at {
        Some(contact) => report_marker(marker.set(contact).await, "write it", control),
        None => report_marker(marker.clear().await, "remove it", control),
    }
}

/// Removes the dock marker for a drive the fleet sent that left node `leaves` and
/// ran to its end, as [`DockMarker::clear_left`] decides from `writes`, the count
/// read as the drive ended. A marker it leaves is no write, and says nothing of
/// the store.
pub(crate) async fn unmark_left(
    marker: &DockMarker,
    writes: u64,
    leaves: Option<&str>,
    control: &ControlSender,
) {
    match marker.clear_left(writes, leaves).await {
        Ok(false) => {}
        done => report_marker(done.map(drop), "remove it", control),
    }
}

/// Says the marker's store is failing or not, from a write or removal (`doing`).
fn report_marker(done: std::io::Result<()>, doing: &str, control: &ControlSender) {
    control.set_data_store_failed(DataStore::DockMarker, done.is_err());
    if let Err(e) = done {
        tracing::warn!("dock marker: cannot {doing}: {e}");
    }
}

/// The transfer device's mode, snapshot and the commands it had taken up, all from one
/// publish: a lift is judged on its mode and its height together, after the command
/// it was sent, and the mode read apart may already be the next cycle's while the
/// height is still this one's. See ADR-108.
fn transfer_reading(
    device: Option<&AttachmentEnds>,
) -> (
    Option<RuntimeMode>,
    Option<AttachmentSnapshot>,
    Option<Answered>,
) {
    match device.map(AttachmentEnds::state_answering) {
        Some((mode, snapshot, answered)) => (Some(mode), Some(snapshot), Some(answered)),
        None => (None, None, None),
    }
}

/// What `robot` senses at `now_ms`, with the paths that ended since the last cycle.
fn sense<'a>(robot: &mut Robot<'_>, now_ms: u64, ends: &'a PathEnds) -> Sensed<'a> {
    // Asked before the duty is borrowed: the check takes the link, whose holder may
    // be waiting to read the duty.
    let left = robot.on_task.is_some_and(|on_task| !on_task());
    let (transfer_device, transfer, transfer_answers) = transfer_reading(robot.transfer);
    let own_load =
        probe_robot::Load::sensed(robot.senses_load, transfer.and_then(|t| t.loaded)).reported();
    Sensed {
        left,
        now_ms,
        pio: robot
            .pio
            .as_mut()
            .map_or_else(PioHeard::default, |pio| pio.heard()),
        own_load,
        left_load: robot.left.map_or(own_load, |slot| slot.load().reported()),
        others_agree: robot
            .deck
            .is_none_or(|(deck, own)| deck.agrees_beside(own, &robot.told)),
        pose: robot.motion.borrow().pose,
        duty: *robot.duty.borrow(),
        completed: &ends.completed,
        dropped: &ends.dropped,
        missed: &ends.missed,
        stopped: &ends.stopped,
        transfer_device,
        transfer_answers,
        lift_mm: transfer.and_then(|t| t.lift_height_mm),
        charge_contactor: robot.charge.as_ref().map(ChargeContactor::conducting),
        charge_open: robot
            .charge
            .as_ref()
            .and_then(ChargeContactor::open_confirmed),
        stops_charge: robot
            .alarms
            .and_then(|(alarms, table)| table.stops_charge(&alarms.borrow())),
        before_entry: Layer::of(robot.sensing.before_entry.as_ref()),
        before_lift: Layer::of(robot.sensing.before_lift.as_ref()),
    }
}

/// What the work tells the runtime ahead of this cycle's path, in order: the
/// cancel, which goes ahead of a new path it would otherwise stop, then the hold
/// on the path when it changes from `sent`, the hold as last sent. Stopping a path
/// lets go of the hold as well, so after a cancel a hold still wanted is asked for
/// again.
fn ahead_of_path(cancel: bool, wanted: bool, sent: &mut bool) -> [Option<ControlCommand>; 2] {
    let cancel = cancel.then(|| {
        *sent = false;
        ControlCommand::CancelTask
    });
    let hold = (wanted != *sent).then(|| {
        *sent = wanted;
        ControlCommand::HoldForWork(wanted)
    });
    [cancel, hold]
}

/// Tells the safety loop what alarms the work raises or settles this cycle, after
/// the PIO lines went out: a settling counts on the lines being down.
fn report_alarms(control: &ControlSender, commands: &Commands, run: PioRun) {
    use probe_runtime::safety_thread::WorkFault;
    if commands.lift_short {
        control.report_work_fault(WorkFault::LiftShort);
    }
    if commands.load_mismatch {
        control.report_work_fault(WorkFault::LoadMismatch);
    }
    if let Some(stage) = commands.stage_timeout {
        control.report_stage_timeout(run, usize::from(stage));
    }
    if commands.payload_absent {
        control.report_payload_absent();
    }
    control.set_equipment_paused(commands.equipment_paused);
    control.set_charger_live(commands.charger_live);
    if commands.settle_timeouts {
        control.settle_at_entry_node();
    }
    if commands.halted_in_dock {
        control.report_work_fault(WorkFault::HaltedInDock);
    }
    if commands.moved_off_way {
        control.report_work_fault(WorkFault::LegDeviated);
    }
    if let Some(found) = commands.contactor_check {
        let (fault, unconfirmed) = check_alarms(found);
        if let Some(fault) = fault {
            control.report_work_fault(fault);
        }
        control.set_contactor_open_unconfirmed(unconfirmed);
    }
    if let Some(found) = commands.steer_check {
        let (fault, unconfirmed) = steer_alarms(found);
        if let Some(fault) = fault {
            control.report_work_fault(fault);
        }
        control.set_steer_check_unconfirmed(unconfirmed);
    }
}

/// What the steering's check after a charge that found `found` tells the safety
/// loop, as [`check_alarms`] does for the contactor's.
fn steer_alarms(found: SteerOutcome) -> (Option<probe_runtime::safety_thread::WorkFault>, bool) {
    use probe_runtime::safety_thread::WorkFault;
    match found {
        SteerOutcome::Failed { .. } => (Some(WorkFault::SteerCheckFailed), false),
        SteerOutcome::Passed => (None, false),
        SteerOutcome::Unconfirmed(_) => (None, true),
    }
}

/// Asks the runtime for the steering's check when `commands` say so, and logs what
/// the check found once it has. A runtime that cannot be asked finds nothing.
async fn ask_steering(control: &ControlSender, commands: &Commands, work: &mut PortWork) {
    if let Some(found) = commands.steer_check {
        log_steer_check(found);
    }
    if commands.check_steering && control.send(ControlCommand::CheckSteering).await.is_err() {
        work.steering_refused();
    }
}

/// Logs what the check of the steering after a charge found: a failure names the
/// wheel and what it read, for the people who see to it.
fn log_steer_check(found: SteerOutcome) {
    match found {
        SteerOutcome::Passed => tracing::info!("steering check after the charge: passed"),
        SteerOutcome::Failed {
            wheel,
            failure,
            asked_rad,
            read_rad,
        } => tracing::warn!(
            "steering check after the charge: wheel {wheel} failed ({failure:?}): asked {:.2} deg, read {:.2} deg",
            asked_rad.to_degrees(),
            read_rad.to_degrees(),
        ),
        SteerOutcome::Unconfirmed(why) => {
            tracing::warn!("steering check after the charge: unconfirmed ({why:?})");
        }
    }
}

/// What the check after a charge that found `found` tells the safety loop: the work
/// fault to report, if any, and whether the contactor stands unconfirmed. Any
/// finding but an unconfirmed one clears the warning a check before left.
fn check_alarms(found: ContactorCheck) -> (Option<probe_runtime::safety_thread::WorkFault>, bool) {
    use probe_runtime::safety_thread::WorkFault;
    match found {
        ContactorCheck::Failed => (Some(WorkFault::ChargeContactorNotOpen), false),
        ContactorCheck::Passed => (None, false),
        ContactorCheck::Unconfirmed => (None, true),
    }
}

/// Sends what [`ahead_of_path`] gives, in order. A closed channel means the runtime
/// is gone, and the path with it.
async fn send_ahead_of_path(robot: &Robot<'_>, commands: &Commands, held: &mut bool) {
    for command in ahead_of_path(commands.cancel_navigation, commands.fork.hold, held)
        .into_iter()
        .flatten()
    {
        let _ = robot.control.send(command).await;
    }
}

/// Lets the alarms the work keeps standing go as it is dropped: the equipment's
/// pause and a charger left live.
struct Unpause(ControlSender);

impl Drop for Unpause {
    fn drop(&mut self) {
        self.0.set_equipment_paused(false);
        self.0.set_charger_live(false);
    }
}

/// Sends the lift to the height the fork's part asks for, or stops it, at `now_ms`.
fn apply_lift(robot: &Robot<'_>, command: ForkCommand, work: &mut PortWork, now_ms: u64) {
    if command.stop
        && let Some(device) = robot.transfer
    {
        if let Ok(turn) = device.send(AttachmentCommand::Cancel) {
            work.device_sent(turn, now_ms);
        } else {
            tracing::warn!("fork: the lift cannot be told to stop");
        }
    }
    if let Some(height_mm) = command.lift {
        let lift = AttachmentCommand::Action(AttachmentAction::LiftTo { height_mm });
        match robot.transfer.map(|device| device.send(lift)) {
            Some(Ok(turn)) => work.device_sent(turn, now_ms),
            _ => work.lift_refused(),
        }
    }
}

/// Sets `docked` once `work` stands docked; it is never cleared, as the robot
/// has reached its route's last node however it drives out after.
fn mark_docked(docked: Option<&std::sync::atomic::AtomicBool>, work: &PortWork) {
    if let Some(docked) = docked
        && work.docked()
    {
        docked.store(true, std::sync::atomic::Ordering::Release);
    }
}

/// Shows the check after the charge on `shown`, once it has started.
fn show_check(shown: Option<&watch::Sender<Option<SelfCheck>>>, work: &PortWork, now_ms: u64) {
    if let Some(shown) = shown
        && let Some(check) = work.after_charge_check(now_ms)
    {
        shown.send_replace(Some(check));
    }
}

/// Tells, once each, that the payload may move, as `commands` first tell the transfer
/// device to run or see the payload moving, and that it has landed. See
/// [`Robot::payload_moves`] and [`Robot::payload_landed`].
fn tell_payload(robot: &mut Robot<'_>, commands: &Commands, work: &PortWork) {
    let starts = matches!(commands.transfer, Some(AttachmentCommand::Action(_)));
    if (starts || commands.transferring)
        && let Some(moves) = robot.payload_moves.take()
    {
        let _ = moves.send(());
    }
    if work.landed()
        && let Some(landed) = robot.payload_landed.take()
    {
        // Nobody listens where the work asks for no reading of the payload.
        let _ = landed.send(());
    }
}

/// Asks `charge`, if the robot has one, for what `command` says.
fn apply_charger(charge: Option<&ChargeContactor>, command: ChargerCommand) {
    if let Some(charge) = charge {
        charge.want(command.close);
        charge.hold(command.hold);
    }
}

/// Keeps the robot held at the charger it halted at until people take it out of
/// automatic: the charger's contacts may still be out, and the next task must not
/// drive it off them.
fn hold_until_taken_over(charge: ChargeContactor, duty: watch::Receiver<DutySample>) {
    tokio::spawn(async move {
        taken_over(duty).await;
        charge.hold(false);
    });
}

/// Waits until people take the robot out of automatic, or its control loop is gone.
async fn taken_over(mut duty: watch::Receiver<DutySample>) {
    let _ = duty.wait_for(|d| d.mode.is_taken_over()).await;
}

/// Writes what `work`, ended, leaves the robot standing in the dock with over what its
/// work before did, and returns it.
fn leave_in_dock(robot: &Robot<'_>, work: &PortWork) -> Option<LeftInDock> {
    let Some(kept) = robot.in_dock else {
        return work.stands_with(None);
    };
    let at = robot.motion.borrow().pose;
    let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
    let before = kept.take().filter(|before| before.holds(at));
    let left = work.stands_with(before.as_ref());
    kept.clone_from(&left);
    left
}

/// How `work` ended on `robot`, with `result`.
fn ended(robot: &Robot<'_>, work: &PortWork, result: Result<(), HandshakeFailure>) -> Ended {
    Ended {
        result,
        stopped: work.stopped(),
        moved_off: work.moved_off(),
        turned_back: work.turned_back(),
        in_dock: leave_in_dock(robot, work),
        halted: work.executor.is_halted(),
    }
}

/// Shows what `work`'s last cycle did, `now` ms into the handshake: the steps it
/// entered in the log, and the check after the charge on `shown`.
fn show_cycle(shown: Option<&watch::Sender<Option<SelfCheck>>>, work: &PortWork, now: u64) {
    log_steps(work, now);
    show_check(shown, work, now);
}

/// Logs each step `work` entered on its last cycle, `now` ms into the handshake:
/// once a step, not once a cycle, so many robots in one process stay readable.
/// The caller's span names the robot and the task.
fn log_steps(work: &PortWork, now: u64) {
    for (number, action) in work.steps_entered() {
        if let Some(action) = action {
            tracing::info!("handshake: step {number} ({action:?}), {now} ms in");
        } else {
            tracing::info!("handshake: step {number}, {now} ms in");
        }
    }
}

/// Runs the handshake `step` asks for on `robot`, from where the robot stands now
/// near the contact node at `contact`, to its end. Returns `Ok(None)` when the robot runs no handshake at the port.
///
/// A failure that leaves the robot halted for people, such as one while the payload
/// moved, returns with the PIO lines and the payload marked moving exactly as the
/// last cycle left them; whoever clears the robot lowers them. A charge halted at
/// the charger leaves the robot held there until people take it out of automatic,
/// and the charge contactor asked open.
///
/// # Errors
/// Why the protocol cannot run; nothing has moved then.
pub async fn run(
    mut robot: Robot<'_>,
    step: &EquipmentStep,
    dock: &Dock,
    model: &DockingModel,
) -> Result<Option<Ended>, String> {
    let started = tokio::time::Instant::now();
    let now_ms = || u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let at = robot.motion.borrow().pose;
    let Some(mut work) = PortWork::start(step, at, dock, model, now_ms())? else {
        return Ok(None);
    };
    robot.set_up(&mut work);
    // However the handshake ends, at its end or dropped with its task, no pause of
    // the equipment is left standing.
    let _unpause = Unpause(robot.control.clone());
    let mut ends = PathEnds::default();
    let mut stage = None;
    let mut on_dock = false;
    let mut held = false;
    let mut ticker = tokio::time::interval(std::time::Duration::from_millis(CYCLE_MS));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        ticker.tick().await;
        if robot
            .stop
            .as_ref()
            .is_some_and(|stop| stop.load(std::sync::atomic::Ordering::Acquire))
        {
            work.stop_charge(ChargeStop::Fleet);
        }
        drain_paths(&mut robot.events, &mut ends);
        let now = now_ms();
        let commands = work.cycle(&sense(&mut robot, now, &ends));
        show_cycle(robot.after_charge, &work, now);
        mark_docked(robot.docked.as_deref(), &work);
        apply_charger(robot.charge.as_ref(), commands.charger);
        if let Some(pio) = robot.pio.as_mut() {
            pio.command(commands.pio);
            pio.set_transferring(commands.transferring);
            if commands.transfer_fault {
                pio.report_transfer_fault();
            }
        }
        report_alarms(&robot.control, &commands, work.run_kind());
        ask_steering(&robot.control, &commands, &mut work).await;
        tell_payload(&mut robot, &commands, &work);
        send_ahead_of_path(&robot, &commands, &mut held).await;
        // Before the drive in starts: the marker must be on disk before the robot is.
        if work.on_dock() != on_dock {
            on_dock = work.on_dock();
            mark_dock(
                robot.dock_marker.as_ref(),
                on_dock.then_some(step.contact_node.as_str()),
                &robot.control,
            )
            .await;
        }
        // Before the path: a robot that must wait for its lift never starts moving.
        apply_lift(&robot, commands.fork, &mut work, now);
        if let Some((task_id, waypoints)) = commands.navigate
            && robot
                .control
                .send(ControlCommand::StartNavigation {
                    task_id,
                    waypoints,
                    released: None,
                })
                .await
                .is_err()
        {
            work.drive_refused();
        }
        // After the path it belongs to: starting a path does not clear it.
        if commands.stage != stage {
            stage = commands.stage;
            let _ = robot
                .control
                .send(ControlCommand::SetWorkStage(stage))
                .await;
        }
        if let Some(command) = commands.transfer {
            match robot.transfer.map(|device| device.send(command)) {
                Some(Ok(turn)) => work.transfer_sent(turn, now),
                _ => work.transfer_refused(),
            }
        }
        if let Some(result) = commands.finished {
            if stage.is_some() {
                let _ = robot.control.send(ControlCommand::SetWorkStage(None)).await;
            }
            if held {
                let _ = robot.control.send(ControlCommand::HoldForWork(false)).await;
            }
            if let Some(charge) = &robot.charge {
                charge.want(false);
                if commands.charger.hold {
                    hold_until_taken_over(charge.clone(), robot.duty.clone());
                }
            }
            return Ok(Some(ended(&robot, &work, result)));
        }
    }
}

#[cfg(test)]
mod tests;
