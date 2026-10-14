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
//! - **Where the robot docks** is worked out here from the port and the robot
//!   model: the dispatch's docking pose is the port's position and the way it
//!   faces, and the robot stands with the transfer side that needs the least
//!   turn against it, among the sides its kinematics can drive straight into
//!   from the contact node ([`DockingModel`], ADR-089). A port no side can be
//!   driven into is refused before anything moves.
//! - **Drive into the dock** is one straight leg to that docking pose with
//!   the docking heading held: the robot turns, if at all, at the contact node
//!   before entering, and ends with the model's precise approach. A drive to a
//!   node ends near it rather than on it, so a robot that stopped off the contact
//!   node, where the layout places it, first drives a precise leg onto it.
//!   **Back to the contact node** is the same line driven the other way with the
//!   heading kept and no turn, to the contact node (where the robot stood when
//!   the layout does not place the node), moved onto the docking axis when it
//!   stands in front of or behind the dock, so the robot never steers inside the
//!   equipment. A drive is done when the runtime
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
//! - **Charge** asks for the robot's charge contactor closed or open. From the
//!   touch of the charger's contacts until it lets the robot go, the robot is
//!   held at the charger whatever its mode. People taking the robot out of
//!   automatic there stop the charge, which ends the usual way out short of the
//!   robot driving anywhere, as they move it now; a robot
//!   found outside the docking tolerance for [`MOVED_OFF_MS`] was pulled off the
//!   charger, and its charge ends at once with nothing driven. Without a docking
//!   tolerance that cannot be told, and the charger's own loss of contact ends the
//!   charge instead.
//!
//! See ADR-085.

use crate::dock_marker::DockMarker;
use crate::layout_store::Dock;
use probe_device::PioSample;
use probe_fleet_interface::equipment::dock_refusal::{CANNOT_DRIVE_ENTRY, TRANSFER_SIDE_AWAY};
use probe_fleet_interface::equipment::{
    DockTolerance, EquipmentStep, HandshakeFailure, TransferDirection,
};
use probe_handshake::{
    ActionFailure, DriveTo, Event, Executor, Inputs, Progress, Report, TransferCommand, dispatch,
};
use probe_math::angle::delta_theta;
use probe_robot::runtime::RuntimeEvent;
use probe_robot::types::{Attitude, KinematicsModel, Leg, Pose, TransferSide, Waypoint};
use probe_robot::{
    ActiveAlarms, AlarmCode, AlarmTable, LegTuning, PathFollower, RobotFaultState, RobotModeState,
    RobotRunState, WorkStage,
};
use probe_runtime::attachment_runtime::{AttachmentCommand, AttachmentEnds};
use probe_runtime::control_runtime::RuntimeMode;
use probe_runtime::control_thread::{ControlCommand, DutySample, MotionSample};
use probe_runtime::pio_binding::{PioCommand, PioHandle, PioHeard};
use probe_runtime::teleop::AttachmentAction;
use probe_runtime::{AsyncHandle, ChargeContactor, ControlSender, DataStore};
use probe_world::protocol::PinnedProtocol;
use tokio::sync::{broadcast, watch};
use uuid::Uuid;

/// How often the executor runs, in ms.
pub const CYCLE_MS: u64 = 20;
/// A PIO module whose read count stands still this long has fallen silent, in ms.
pub const PIO_SILENT_MS: u64 = probe_runtime::process::DEVICE_STALE_MS as u64;
/// How long the runtime may take to take up a path before the drive counts as
/// refused, in ms.
pub const DRIVE_TAKE_UP_MS: u64 = 1_000;
/// How long the transfer device may take to start before a stopped device counts
/// as having run, in ms. A run whose sensor already reads its goal never starts.
pub const TRANSFER_START_MS: u64 = 500;
/// How long a robot held at a charger may stand outside the docking tolerance
/// before it counts as pulled off the charger, in ms: longer than the pose
/// estimate jumps.
pub const MOVED_OFF_MS: u64 = 1_000;

/// What the robot senses on one cycle.
#[derive(Debug, Clone, Copy)]
pub struct Sensed<'a> {
    /// Monotonic time, in ms.
    pub now_ms: u64,
    /// What the PIO module last heard.
    pub pio: PioHeard,
    /// The robot's own load sensor, or `None` when the robot has none.
    pub own_load: Option<bool>,
    /// Where the robot stands.
    pub pose: Pose,
    /// What the robot's runtime is doing.
    pub duty: DutySample,
    /// Paths the runtime reported completed since the last cycle.
    pub completed: &'a [Uuid],
    /// Paths the runtime refused, or dropped at a leg it cannot drive, since the
    /// last cycle.
    pub dropped: &'a [Uuid],
    /// The transfer device's mode, or `None` when the robot has none.
    pub transfer_device: Option<RuntimeMode>,
    /// The robot's charge contactor reads closed (`true`) or open; `None` when the
    /// robot has none.
    pub charge_contactor: Option<bool>,
    /// A raised alarm on which the robot ends a charge itself
    /// ([`AlarmTable::stops_charge`]).
    pub stops_charge: Option<AlarmCode>,
}

/// What the robot should do after one cycle.
#[derive(Debug, Clone, PartialEq)]
pub struct Commands {
    /// The peer and lines for the PIO module.
    pub pio: PioCommand,
    /// The payload is moving: the safety thread stops the robot if the PIO link drops.
    pub transferring: bool,
    /// The payload was moving when the handshake failed: raise the emergency.
    pub transfer_fault: bool,
    /// A path to start.
    pub navigate: Option<(Uuid, Vec<Waypoint>)>,
    /// Stop the path in progress: no drive is ordered any more.
    pub cancel_navigation: bool,
    /// A command for the transfer device.
    pub transfer: Option<AttachmentCommand>,
    /// The stage of work the step's action puts the robot in.
    pub stage: Option<WorkStage>,
    /// The handshake is over: done, or failed as the Fleet reads it.
    pub finished: Option<Result<(), HandshakeFailure>>,
    /// What the robot's charge contactor and its hold at a charger should be.
    pub charger: ChargerCommand,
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

/// A drive order being carried out.
#[derive(Debug, Clone, Copy)]
struct Drive {
    order: u32,
    to: DriveTo,
    path: Uuid,
    since: u64,
    /// The runtime has taken the path up.
    taken_up: bool,
    progress: Progress,
}

/// A transfer order being carried out.
#[derive(Debug, Clone, Copy)]
struct Transfer {
    order: u32,
    command: TransferCommand,
    since: u64,
    started: bool,
    progress: Progress,
}

/// One handshake at one port. See the module documentation.
#[derive(Debug)]
pub struct PortWork {
    executor: Executor,
    protocol: PinnedProtocol,
    receive: bool,
    way: Way,
    tolerance: Option<DockTolerance>,
    drive: Option<Drive>,
    transfer: Option<Transfer>,
    /// The robot stands docked: the docking drive is done and no drive out has
    /// begun.
    docked: bool,
    /// See [`PortWork::on_dock`].
    on_dock: bool,
    /// The PIO module's read count and when it last moved.
    reads: (u64, u64),
    events: Vec<Event>,
    /// `None` for work that moves a payload.
    charge: Option<ChargeWatch>,
}

impl PortWork {
    /// The handshake `step` asks for, begun at `now_ms` with the robot standing at
    /// `at` where it docks from (`place`); `None` when the robot runs no handshake
    /// at the port. The port's docking tolerance wins over the robot model's; with
    /// neither, a docking is not judged.
    ///
    /// # Errors
    /// Why the protocol cannot run or the robot cannot dock, for the robot to
    /// refuse the task with before anything has moved.
    pub fn start(
        step: &EquipmentStep,
        at: Pose,
        place: &Place,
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
        let executor =
            Executor::new(plan, now_ms).map_err(|e| format!("equipment.protocol: {e}"))?;
        let way = match place {
            Place::Dock(dock) => Way::through(dock, at, model)?,
            Place::Legacy(contact) => Way::legacy(step, at, *contact, model)?,
        };
        Ok(Some(Self {
            executor,
            protocol,
            receive: step.direction == Some(TransferDirection::Receive),
            way,
            tolerance: step.dock_tolerance.or(model.tolerance),
            drive: None,
            transfer: None,
            docked: false,
            on_dock: false,
            reads: (0, now_ms),
            events: Vec::new(),
            charge: step.direction.is_none().then(ChargeWatch::default),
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

    /// Who stopped the charge before the charger ended it, if anyone did.
    #[must_use]
    pub fn stopped(&self) -> Option<ChargeStop> {
        self.charge.and_then(|watch| watch.stopped)
    }

    /// Whether the robot was pulled off the charger.
    #[must_use]
    pub fn moved_off(&self) -> bool {
        self.charge.is_some_and(|watch| watch.moved_off)
    }

    /// Stops the charge once people take the robot out of automatic, and ends it
    /// once the robot has stood outside the docking tolerance at the charger for
    /// [`MOVED_OFF_MS`].
    fn watch_charge(&mut self, sensed: &Sensed<'_>) {
        let Some(watch) = self.charge else {
            return;
        };
        if sensed.duty.mode != RobotModeState::Automatic {
            self.stop_charge(ChargeStop::Person);
        }
        if let Some(code) = sensed.stops_charge {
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

    /// Runs one cycle. See the module documentation.
    pub fn cycle(&mut self, sensed: &Sensed<'_>) -> Commands {
        let now = sensed.now_ms;
        self.watch_drive(sensed);
        self.watch_transfer(sensed);
        self.watch_charge(sensed);
        let inputs = Inputs {
            now_ms: now,
            pio: self.pio(sensed.pio, now),
            own_load: sensed.own_load,
            drive: self.drive.map(|d| Report {
                id: d.order,
                progress: d.progress,
            }),
            transfer: self.transfer.map(|t| Report {
                id: t.order,
                progress: t.progress,
            }),
            emergency_stop: sensed.duty.fault == RobotFaultState::EmergencyStop,
            charge_contactor: sensed.charge_contactor,
        };
        self.events.clear();
        let out = self.executor.step(&inputs, &mut self.events);

        let mut commands = Commands {
            pio: PioCommand {
                peer: out.peer,
                lines: out.lines,
            },
            transferring: out.transferring,
            transfer_fault: false,
            navigate: None,
            cancel_navigation: false,
            transfer: None,
            stage: None,
            finished: None,
            charger: ChargerCommand {
                close: out.charge,
                hold: out.at_charger,
            },
        };
        if let Some(watch) = &mut self.charge {
            watch.at_charger = out.at_charger;
        }
        match out.drive {
            Some(order) if self.drive.is_none_or(|d| d.order != order.id) => {
                commands.navigate = Some(self.start_drive(order.id, order.kind, now));
            }
            Some(_) => {}
            None => {
                if let Some(drive) = self.drive.take() {
                    commands.cancel_navigation = sensed.duty.task == Some(drive.path);
                }
            }
        }
        if let Some(order) = out.transfer
            && self.transfer.is_none_or(|t| t.order != order.id)
        {
            let run = order.kind == TransferCommand::Run;
            self.transfer = Some(Transfer {
                order: order.id,
                command: order.kind,
                since: now,
                started: false,
                progress: if run {
                    Progress::Running
                } else {
                    Progress::Done
                },
            });
            commands.transfer = Some(if !run {
                AttachmentCommand::Cancel
            } else if self.receive {
                AttachmentCommand::Action(AttachmentAction::ConveyorForward)
            } else {
                AttachmentCommand::Action(AttachmentAction::ConveyorReverse)
            });
        }
        for event in &self.events {
            match event {
                Event::TransferFault(_) => commands.transfer_fault = true,
                Event::Finished(result) => {
                    commands.finished =
                        Some(result.map_err(|failure| dispatch::report(&failure, &self.protocol)));
                }
                Event::StepEntered(_) | Event::Retrying { .. } => {}
            }
        }
        commands.stage = self.stage();
        commands
    }

    /// The robot may stand on the dock: from the start of the drive in until the
    /// drive out is done. The dock marker follows it.
    #[must_use]
    pub fn on_dock(&self) -> bool {
        self.on_dock
    }

    /// The drive in progress could not be handed to the runtime.
    pub fn drive_refused(&mut self) {
        if let Some(drive) = &mut self.drive {
            drive.progress = Progress::Failed(ActionFailure::Blocked);
        }
    }

    /// The transfer order could not be handed to the transfer device.
    pub fn transfer_refused(&mut self) {
        if let Some(transfer) = &mut self.transfer {
            transfer.progress = Progress::Failed(ActionFailure::Blocked);
        }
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
        if to == DriveTo::EntryNode {
            self.docked = false;
        } else {
            self.on_dock = true;
        }
        self.drive = Some(Drive {
            order,
            to,
            path,
            since: now,
            taken_up: false,
            progress: Progress::Running,
        });
        let waypoints = match to {
            DriveTo::Dock => self
                .way
                .approach
                .iter()
                .chain([&self.way.into])
                .cloned()
                .collect(),
            // TODO: hold the drive out here while the fleet asks the robot to stay
            // in the dock, its entry node being a traffic lane; the executor's
            // undock stage must pause its time-out for as long, as it does while
            // equipment pauses a stage.
            DriveTo::EntryNode => vec![self.way.out.clone()],
        };
        (path, waypoints)
    }

    /// The stage of work the robot is in, for its safety fields.
    fn stage(&self) -> Option<WorkStage> {
        match self.drive {
            Some(drive) if drive.to == DriveTo::EntryNode => Some(WorkStage::Undocking),
            Some(drive) if drive.to == DriveTo::Dock && drive.progress == Progress::Running => {
                Some(WorkStage::Docking)
            }
            _ => self.docked.then_some(WorkStage::Transfer),
        }
    }

    fn goal(&self, to: DriveTo) -> Pose {
        match to {
            DriveTo::Dock => self.way.dock,
            DriveTo::EntryNode => self.way.undock,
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
        if drive.progress != Progress::Running {
            return;
        }
        if sensed.dropped.contains(&drive.path) {
            drive.progress = Progress::Failed(ActionFailure::Blocked);
            return;
        }
        let completed = sensed.completed.contains(&drive.path);
        if sensed.duty.task == Some(drive.path) {
            drive.taken_up = true;
        }
        drive.progress = if completed
            // The completion was missed, but the robot rests where the path ended.
            // Only a tolerance can say so: without one, a path dropped short of its
            // goal looks the same.
            || (drive.taken_up
                && sensed.duty.task != Some(drive.path)
                && sensed.duty.run == RobotRunState::Idle
                && self.tolerance.is_some()
                && within(sensed.pose, goal, self.tolerance))
        {
            if drive.to == DriveTo::Dock && !within(sensed.pose, goal, self.tolerance) {
                Progress::Failed(ActionFailure::PoseTolerance)
            } else {
                Progress::Done
            }
        } else if (drive.taken_up && sensed.duty.task != Some(drive.path))
            || (!drive.taken_up && sensed.now_ms.saturating_sub(drive.since) >= DRIVE_TAKE_UP_MS)
        {
            // Dropped without completing, or never taken up.
            Progress::Failed(ActionFailure::Blocked)
        } else {
            Progress::Running
        };
        if drive.to == DriveTo::Dock && drive.progress == Progress::Done {
            self.docked = true;
        }
        if drive.to == DriveTo::EntryNode && drive.progress == Progress::Done {
            self.on_dock = false;
        }
    }

    fn watch_transfer(&mut self, sensed: &Sensed<'_>) {
        let Some(transfer) = &mut self.transfer else {
            return;
        };
        if transfer.command != TransferCommand::Run || transfer.progress != Progress::Running {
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
        let at_goal = sensed.own_load.is_none_or(|loaded| loaded == self.receive);
        transfer.progress = if at_goal {
            Progress::Done
        } else {
            Progress::Failed(ActionFailure::Blocked)
        };
    }
}

/// What a robot model brings to a docking. See ADR-089.
#[derive(Debug, Clone)]
pub struct DockingModel {
    /// The faces its transfer devices work through. None is one device at the
    /// front, worked from the body centre ([`TransferSide::FRONT`]).
    pub sides: Vec<TransferSide>,
    /// Its own docking tolerance, where the port sets none.
    pub tolerance: Option<DockTolerance>,
    /// How it drives: which ways it can travel holding a heading.
    pub kinematics: KinematicsModel,
    /// Its legs' settings, as its path follower drives them.
    pub tuning: LegTuning,
}

impl Default for DockingModel {
    /// A differential robot with one device at the front.
    fn default() -> Self {
        Self {
            sides: Vec::new(),
            tolerance: None,
            kinematics: KinematicsModel::Differential,
            tuning: LegTuning::default(),
        }
    }
}

impl DockingModel {
    /// Whether this robot can work a port through `dock`, and its heading on the
    /// contact node if so: it can drive the way in and the way back out as drawn,
    /// leaving with the heading it arrived with since it does not turn in the dock,
    /// and arrives with a transfer side facing into the dock. A way in without a
    /// rule of its own is driven forward along the link. See ADR-094.
    ///
    /// # Errors
    /// The refusal to name: [`CANNOT_DRIVE_ENTRY`] or [`TRANSFER_SIDE_AWAY`].
    pub fn judge(&self, dock: &Dock) -> Result<f64, &'static str> {
        let mut follower = PathFollower::new(self.kinematics, 1.0, 1.0);
        follower.set_leg_tuning(self.tuning);
        let (x, y) = dock.entry;
        let inward = (dock.into.y - y).atan2(dock.into.x - x);
        let (into, out) = (ruled(&dock.into), ruled(&dock.out));
        let heading = follower
            .heading_of(dock.entry, &into)
            .map_err(|_| CANNOT_DRIVE_ENTRY)?
            .unwrap_or(inward);
        follower
            .check(&[into, out], x, y, heading)
            .map_err(|_| CANNOT_DRIVE_ENTRY)?;
        self.sides()
            .iter()
            .any(|side| {
                delta_theta(heading + side.angle_rad, inward).abs() <= self.tuning.depart_rad
            })
            .then_some(heading)
            .ok_or(TRANSFER_SIDE_AWAY)
    }

    /// The sides its transfer devices work through.
    fn sides(&self) -> &[TransferSide] {
        if self.sides.is_empty() {
            &[TransferSide::FRONT]
        } else {
            &self.sides
        }
    }

    /// Where a robot standing at `at` docks to work the port at `port`, which
    /// faces `port.theta`: through the side whose docking heading needs the least
    /// turn from `at`, the turn the robot makes before entering, among the sides
    /// it can drive into straight from `at` holding that heading. `None` when it
    /// can drive into none, as a differential robot cannot slide sideways into
    /// a port beside it.
    #[must_use]
    pub fn docking_pose(&self, port: Pose, at: Pose) -> Option<Pose> {
        let turn = |pose: &Pose| delta_theta(at.theta, pose.theta).abs();
        self.docks(port, (at.x, at.y))
            .min_by(|a, b| turn(a).total_cmp(&turn(b)))
    }

    /// Whether a robot at `contact` can drive into the port at `port` through
    /// any of its sides.
    #[must_use]
    pub fn can_dock(&self, port: Pose, contact: (f64, f64)) -> bool {
        self.docks(port, contact).next().is_some()
    }

    /// The docking poses of the sides a robot at `from` can drive straight into.
    fn docks(&self, port: Pose, from: (f64, f64)) -> impl Iterator<Item = Pose> + '_ {
        self.sides()
            .iter()
            .map(move |side| side.docking_pose(port))
            .filter(move |dock| {
                self.tuning
                    .holds_heading(self.kinematics, from, (dock.x, dock.y), dock.theta)
            })
    }
}

/// Where a port's work docks from.
#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    /// A dock the layout draws: the robot drives its links in and out.
    Dock(Dock),
    /// A contact node in front of the equipment, at its place on the layout when
    /// the layout has it: the robot works out where to dock from the port's pose.
    /// For layouts that draw no docks yet; it goes once they all do. See ADR-094.
    Legacy(Option<(f64, f64)>),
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
}

impl Way {
    /// The way through `dock`, from a robot standing at `at`: the way in and out
    /// as [`ruled`], each ending with the heading the robot holds in the dock.
    fn through(dock: &Dock, at: Pose, model: &DockingModel) -> Result<Self, String> {
        let heading = model.judge(dock).map_err(str::to_owned)?;
        let (x, y) = dock.entry;
        let held = |waypoint: &Waypoint| Waypoint {
            theta: Some(heading),
            ..ruled(waypoint)
        };
        Ok(Self {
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
            approach: approach(
                Pose {
                    x,
                    y,
                    theta: at.theta,
                },
                at,
                model,
            ),
            into: held(&dock.into),
            out: held(&dock.out),
        })
    }

    /// The way from a contact node in front of the equipment (`contact`, else
    /// where the robot stands) into the docking pose the port's pose gives, and
    /// back out along the docking axis.
    fn legacy(
        step: &EquipmentStep,
        at: Pose,
        contact: Option<(f64, f64)>,
        model: &DockingModel,
    ) -> Result<Self, String> {
        let entry = contact.map_or(at, |(x, y)| Pose { x, y, ..at });
        let port = port_pose(step).ok_or_else(|| CANNOT_DOCK.to_owned())?;
        let dock = model.docking_pose(port, entry).ok_or_else(|| {
            tracing::warn!(
                "cannot dock at {}: robot at ({:.4}, {:.4}, {:.4}), port at ({:.4}, {:.4}, {:.4})",
                step.port,
                at.x,
                at.y,
                at.theta,
                port.x,
                port.y,
                port.theta
            );
            CANNOT_DOCK.to_owned()
        })?;
        let undock = undock_goal(dock, entry);
        let held = |turn_at_start| Leg {
            attitude: Attitude::Fixed {
                heading: dock.theta,
            },
            turn_at_start,
            precise: true,
        };
        let to = |pose: Pose, leg| Waypoint {
            theta: Some(pose.theta),
            ..Waypoint::new(pose.x, pose.y).with_leg(leg)
        };
        Ok(Self {
            dock,
            undock,
            approach: approach(entry, at, model),
            into: to(dock, held(true)),
            out: to(undock, held(false)),
        })
    }
}

/// `waypoint` as a docking drives it: precise whatever the link says, so the robot
/// slows and stops to the millimetre beside the equipment and its safety fields
/// know the stage, and forward along the link where the link draws no rule, since a
/// leg without one turns toward its end and this one ends in the dock.
fn ruled(waypoint: &Waypoint) -> Waypoint {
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

/// A precise leg onto `entry` for a robot standing at `at` off it.
fn approach(entry: Pose, at: Pose, model: &DockingModel) -> Option<Waypoint> {
    ((entry.x - at.x).hypot(entry.y - at.y) > model.tuning.arrive_offset_m).then(|| {
        Waypoint::new(entry.x, entry.y).with_leg(Leg {
            attitude: Attitude::Tangent { offset: 0.0 },
            turn_at_start: true,
            precise: true,
        })
    })
}

/// Why a robot refuses a port it can drive into through none of its sides.
pub const CANNOT_DOCK: &str = "equipment.dock_pose: no side of this robot drives straight into the port from the contact node";

/// The pose of the port `step` works at, facing the robots that come to it.
/// `None` when the Fleet sent none, which this docking cannot work without.
#[must_use]
pub fn port_pose(step: &EquipmentStep) -> Option<Pose> {
    step.dock_pose.map(|p| Pose {
        x: p.x,
        y: p.y,
        theta: p.theta,
    })
}

/// Where a robot docked at `dock` backs out to, having begun at `contact`.
///
/// A robot that came in from in front of or behind the dock backs out along the
/// docking axis, the line through the docking pose along its heading, to the
/// point level with `contact`: a differential robot docked on that axis, and
/// steering back to a contact node beside it would turn inside the equipment.
/// One that came in from the side, sliding sideways, backs out to `contact`
/// along the line it came in on. The robot keeps the docking heading either way.
fn undock_goal(dock: Pose, contact: Pose) -> Pose {
    let (sin_h, cos_h) = dock.theta.sin_cos();
    let (dx, dy) = (contact.x - dock.x, contact.y - dock.y);
    let along = dx * cos_h + dy * sin_h;
    let across = dy * cos_h - dx * sin_h;
    let (x, y) = if along.abs() >= across.abs() {
        (dock.x + along * cos_h, dock.y + along * sin_h)
    } else {
        (contact.x, contact.y)
    };
    Pose {
        x,
        y,
        theta: dock.theta,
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
    pub pio: &'a mut PioHandle,
    /// The transfer device, if the robot has one.
    pub transfer: Option<&'a AttachmentEnds>,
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
}

impl<'a> Robot<'a> {
    /// The ends of the robot process behind `control`, with its PIO module and
    /// transfer device.
    #[must_use]
    pub fn of(
        control: &'a AsyncHandle,
        pio: &'a mut PioHandle,
        transfer: Option<&'a AttachmentEnds>,
    ) -> Self {
        Self {
            control: control.sender(),
            motion: &control.motion_rx,
            duty: &control.duty_rx,
            events: control.subscribe_events(),
            pio,
            transfer,
            charge: None,
            stop: None,
            dock_marker: None,
            alarms: None,
        }
    }
}

/// Takes the runtime's events since the last cycle: the paths completed, and those
/// refused or failed.
fn drain_paths(
    events: &mut broadcast::Receiver<RuntimeEvent>,
    completed: &mut Vec<Uuid>,
    dropped: &mut Vec<Uuid>,
) {
    completed.clear();
    dropped.clear();
    loop {
        match events.try_recv() {
            Ok(RuntimeEvent::NavigationCompleted { task_id }) => completed.push(task_id),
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
    let done = match docked_at {
        Some(contact) => marker.set(contact).await,
        None => marker.clear().await,
    };
    control.set_data_store_failed(DataStore::DockMarker, done.is_err());
    if let Err(e) = done {
        tracing::warn!(
            "dock marker: cannot {}: {e}",
            if docked_at.is_some() {
                "write it"
            } else {
                "remove it"
            }
        );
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
fn hold_until_taken_over(charge: ChargeContactor, mut duty: watch::Receiver<DutySample>) {
    tokio::spawn(async move {
        let _ = duty.wait_for(|d| d.mode != RobotModeState::Automatic).await;
        charge.hold(false);
    });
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
    place: &Place,
    model: &DockingModel,
) -> Result<Option<Ended>, String> {
    let started = tokio::time::Instant::now();
    let now_ms = || u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let at = robot.motion.borrow().pose;
    let Some(mut work) = PortWork::start(step, at, place, model, now_ms())? else {
        return Ok(None);
    };
    let mut completed = Vec::new();
    let mut dropped = Vec::new();
    let mut stage = None;
    let mut on_dock = false;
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
        drain_paths(&mut robot.events, &mut completed, &mut dropped);
        let sensed = Sensed {
            now_ms: now_ms(),
            pio: robot.pio.heard(),
            own_load: robot.transfer.map(|t| t.snapshot().loaded),
            pose: robot.motion.borrow().pose,
            duty: *robot.duty.borrow(),
            completed: &completed,
            dropped: &dropped,
            transfer_device: robot.transfer.map(AttachmentEnds::mode),
            charge_contactor: robot.charge.as_ref().map(ChargeContactor::conducting),
            stops_charge: robot
                .alarms
                .and_then(|(alarms, table)| table.stops_charge(&alarms.borrow())),
        };
        let commands = work.cycle(&sensed);
        apply_charger(robot.charge.as_ref(), commands.charger);
        robot.pio.command(commands.pio);
        robot.pio.set_transferring(commands.transferring);
        if commands.transfer_fault {
            robot.pio.report_transfer_fault();
        }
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
        if let Some((task_id, waypoints)) = commands.navigate
            && robot
                .control
                .send(ControlCommand::StartNavigation { task_id, waypoints })
                .await
                .is_err()
        {
            work.drive_refused();
        }
        if commands.cancel_navigation {
            // A closed channel means the runtime is gone, and the path with it.
            let _ = robot.control.send(ControlCommand::CancelTask).await;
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
            match robot.transfer {
                Some(device) if device.send(command).is_ok() => {}
                _ => work.transfer_refused(),
            }
        }
        if let Some(result) = commands.finished {
            if stage.is_some() {
                let _ = robot.control.send(ControlCommand::SetWorkStage(None)).await;
            }
            if let Some(charge) = &robot.charge {
                charge.want(false);
                if commands.charger.hold {
                    hold_until_taken_over(charge.clone(), robot.duty.clone());
                }
            }
            return Ok(Some(Ended {
                result,
                stopped: work.stopped(),
                moved_off: work.moved_off(),
            }));
        }
    }
}

#[cfg(test)]
mod tests;
