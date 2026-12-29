//! Whole handshakes through [`PortWork`] on a simulated robot: the robot's PIO
//! module talks to the world's equipment, a path takes a few cycles, and the
//! conveyor moves the payload in four, crossing halfway.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use probe_device::{Connectable, DeviceDriver, PioCapability, PioPort};
use probe_device_pio_virtual::VirtualPio;
use probe_device_pio_virtual::world::{EquipmentWorld, PortSpec, WorldPio};
use probe_fleet_interface::equipment::{
    DockTolerance, EquipmentStep, HandshakeCause, HandshakeFailure, PayloadHolder,
    TransferDirection, TransferPhase,
};
use probe_handshake::Scenario;
use probe_robot::alarm::PioRun;
use probe_robot::types::{Attitude, Leg, Pose, Waypoint};
use probe_robot::{RobotFaultState, RobotRunState, WorkStage};
use probe_runtime::attachment_runtime::{Answered, AttachmentCommand};
use probe_runtime::control_runtime::RuntimeMode;
use probe_runtime::control_thread::DutySample;
use probe_runtime::pio_binding::{PioCommand, PioHeard};
use probe_runtime::teleop::AttachmentAction;
use probe_runtime::write_turn::WriteTurn;
use probe_world::protocol::{PinnedProtocol, ProtocolBody};
use uuid::Uuid;

use super::{CYCLE_MS, ContactorCheck, DockingModel, IN_THE_DOCK, Layer, PortWork, Sensed};
use crate::layout_store::Dock;
use probe_fleet_interface::equipment::dock_refusal::{CANNOT_DRIVE_ENTRY, TRANSFER_SIDE_AWAY};

/// Longer than any standard protocol's run, retries and all, and than a docking
/// step that times out followed by the drive back that times out after it.
const GIVE_UP_MS: u64 = 1_200_000;
/// The bound the simulated runtime reports for a steering check it takes, in ms: a
/// start warning of 2 s and three turns of 1 s.
const STEER_BOUND_MS: u64 = 5_000;
const CONTACT: Pose = Pose {
    x: 0.0,
    y: 0.0,
    theta: 0.0,
};
/// The contact node inside the equipment, 1.5 m ahead of the entry node along +x.
const DOCK: (f64, f64) = (1.5, 0.0);
const TIGHT: DockTolerance = DockTolerance {
    position_m: 0.01,
    heading_rad: 0.02,
};

/// Transfer, load and bidirectional, as seeded.
fn seeded_bodies() -> [ProtocolBody; 3] {
    const SEED: &str = probe_world::seeded::SOLUTION_MIGRATIONS;
    [
        "Probe standard transfer IR",
        "Probe standard load IR",
        "Probe standard bidirectional IR",
    ]
    .map(|name| probe_world::protocol::seeded_body(SEED, name).unwrap())
}

fn port(body: ProtocolBody, material: bool) -> PortSpec {
    PortSpec {
        id: "A1".into(),
        protocol: PinnedProtocol::new("p-1".into(), 2, "RF".into(), false, body),
        comm_id: Some("STK02A".into()),
        material,
    }
}

/// A world with `spec` on a clock the robots move, in ms: its equipment answers
/// late by that clock, not the wall's.
fn clocked(spec: &PortSpec) -> (Arc<EquipmentWorld>, Arc<AtomicU64>) {
    let now = Arc::new(AtomicU64::new(0));
    let clock = Arc::clone(&now);
    let world =
        EquipmentWorld::with_clock([spec.clone()], move || clock.load(Ordering::Relaxed)).unwrap();
    (Arc::new(world), now)
}

fn step(spec: &PortSpec, direction: TransferDirection, retries: u8) -> EquipmentStep {
    EquipmentStep {
        slot: None,
        midway: false,
        already_docked: false,
        equipment_id: "stocker-1".into(),
        port: spec.id.clone(),
        contact_node: "N1".into(),
        level: None,
        contact_offset: None,
        dock_tolerance: Some(TIGHT),
        direction: Some(direction),
        protocol: Some(spec.protocol.clone()),
        comm_id: spec.comm_id.clone(),
        retries,
    }
}

/// How the charge contactor's auxiliary contact behaves.
#[derive(Debug, Clone, Copy)]
enum Aux {
    /// It agrees with the contactor, `after_ms` after the contactor is asked open.
    Agrees { after_ms: u64 },
    /// It never agrees with the contactor open, as one whose contacts hang does.
    Disagrees,
    /// It says nothing.
    Silent,
    /// The whole bank falls silent as the contactor is asked open: its last report,
    /// the contactor closed, stands.
    BankFallsSilent,
}

/// A slot of the robot but the one its work is for, and what its load sensor reads.
#[derive(Debug, Clone, Copy)]
struct OtherSlot(Option<bool>);

/// A robot around [`PortWork`], with knobs for the ways its own parts fail.
#[allow(
    clippy::struct_excessive_bools,
    reason = "each knob is an independent way a part fails"
)]
struct SimRobot {
    pio: VirtualPio<WorldPio>,
    reads: u64,
    pose: Pose,
    duty: DutySample,
    loaded: bool,
    /// The port's material.
    material: Arc<AtomicBool>,
    world: Arc<EquipmentWorld>,
    /// The world's clock, which each cycle sets to its time.
    clock: Arc<AtomicU64>,
    /// The path in progress: its id, goal and cycles left.
    path: Option<(Uuid, Pose, u32)>,
    completed: Vec<Uuid>,
    /// The conveyor's run: forward or not, and cycles left.
    conveyor: Option<(bool, u32)>,
    mode: RuntimeMode,
    /// Lands this far off the contact node along x.
    dock_off_m: f64,
    /// The robot's link has left the task the handshake is for.
    left: bool,
    /// The runtime refuses every path and says so.
    refuses_aloud: bool,
    /// The runtime takes no path up and says nothing of it.
    never_takes_paths: bool,
    /// A fault takes the robot as it reaches the end of a path to here along x, ahead
    /// of the path's completion.
    faults_at_x: Option<f64>,
    /// The work never hears that the runtime let a path go for a stop.
    loses_stops: bool,
    /// The runtime takes each path up and lets it go for a stop before it is seen.
    drops_paths_unseen: bool,
    stopped: Vec<Uuid>,
    /// Paths and cancels wait this long in the command queue, in order, before the
    /// runtime takes them, in ms.
    queue_ms: u64,
    /// What waits in the command queue, and when the runtime takes it.
    queue: std::collections::VecDeque<(u64, PathCommand)>,
    dropped: Vec<Uuid>,
    missed: Vec<Uuid>,
    /// How many drives to the dock end their precise stop off its heading.
    misses_dock: u8,
    /// The path under way leaves a missed stop to the work to retry.
    retries_miss: bool,
    /// When the handshake ended, ms.
    ended_ms: u64,
    /// The runtime drops completion events.
    loses_completions: bool,
    /// Every path ends short of its goal, where it began, with no completion.
    stops_short: bool,
    /// The conveyor stops without the payload moving.
    conveyor_stalls: bool,
    /// The equipment falls silent once the conveyor starts.
    silent_while_moving: bool,
    /// The conveyor faults as the payload leaves the equipment, before the robot's
    /// sensor reads it on.
    faults_as_it_moves: bool,
    /// The leg of every path the robot was told to drive, in order.
    legs: Vec<Leg>,
    /// Every path the robot was told to drive, in order.
    paths: Vec<Vec<Waypoint>>,
    /// The dock it works the port through.
    dock: Dock,
    /// Every change of the stage of work, in order.
    stages: Vec<Option<WorkStage>>,
    /// The charge contactor reads closed: it follows the request a cycle later.
    charge_closed: bool,
    /// What the charge contactor's auxiliary contact says.
    charge_aux: Aux,
    /// Since when the charge contactor was asked open again, in ms.
    charge_opened_at: Option<u64>,
    /// What the checks after a charge found.
    contactor_checks: Vec<ContactorCheck>,
    /// When the last check after a charge found what it found, in ms.
    contactor_checked_ms: u64,
    /// When a check after a charge failed, in ms.
    contactor_failed_ms: Option<u64>,
    /// The check after the charge as the work showed it, every cycle it showed one,
    /// with the cycle's time.
    shown_checks: Vec<(u64, probe_robot::SelfCheck)>,
    /// What the runtime's steering check finds, and how long after it is asked for,
    /// in ms; `None` for a runtime that never reports one.
    steer_answer: Option<(probe_robot::steer_check::SteerOutcome, u64)>,
    /// When the runtime was last asked to check the steering, while it runs.
    steer_asked_at: Option<u64>,
    /// How many times it was asked.
    steer_asks: u32,
    /// What the work found of the steering, and when.
    steer_checks: Vec<(u64, probe_robot::steer_check::SteerOutcome)>,
    /// The work holds the robot at a charger.
    held: bool,
    /// An alarm on which the robot ends a charge itself.
    stops_charge: Option<probe_robot::AlarmCode>,
    /// Every change of [`PortWork::on_dock`], from its first value.
    on_dock: Vec<bool>,
    /// [`PortWork::on_dock`] as each path was ordered.
    on_dock_at_paths: Vec<bool>,
    /// The robot model the work starts with.
    model: DockingModel,
    /// The robot's lift, when it has one in place of the conveyor.
    lift: Option<SimLift>,
    /// Paths take this many cycles.
    path_cycles: u32,
    /// The robot moves along a path a step a cycle rather than landing at its end.
    glides: bool,
    /// Where the path in progress began.
    path_from: Pose,
    /// The work holds the robot on its path, as of the last cycle.
    work_held: bool,
    /// Where the robot stood on each cycle the work held it on its path.
    held_at: Vec<Pose>,
    /// Every lift height the robot was told to go to, in order.
    lift_orders: Vec<i32>,
    /// The work reported the lift short of its height.
    lift_short: bool,
    /// The cycle the handshake ended on stopped the path in progress.
    cancelled_at_end: bool,
    /// The robot has a payload sensor looking from the entry node.
    scans: bool,
    /// The robot has a payload sensor at the fork's root.
    seats: bool,
    /// Its payload sensors talk and cannot tell.
    sensors_unsure: bool,
    /// Its payload sensors are silent until this time, in ms.
    sensors_silent_until: u64,
    /// Its PIO module never writes the lines the work declares, so every sample
    /// answers the lines before.
    pio_stale: bool,
    /// The transfer device has a load sensor of its own.
    senses_load: bool,
    /// The slot the last work in the dock was for, where that is another.
    left_slot: Option<OtherSlot>,
    /// Its other slots hold what the fleet says they do.
    others_agree: bool,
    /// The work reported a load otherwise than the transfer.
    load_mismatch: bool,
    /// The work reported no payload at the port.
    payload_absent: bool,
    /// The steps whose timeouts the work raised, in order.
    stage_timeouts: Vec<u16>,
    /// The work settled its entry-node alarms.
    settled: bool,
    /// The work raised `PIO_HALTED_IN_DOCK`.
    halted_in_dock: bool,
    moved_off_way: bool,
    /// What the work asked of the PIO module on its last cycle.
    pio_out: PioCommand,
    /// The work said, on its last cycle, that the charger is left live.
    charger_live: bool,
    /// Commands sent to the transfer device, and those it has taken up.
    device_sent: u64,
    device_handled: u64,
    /// How long the device takes to take a command up, in ms; zero takes it up in
    /// the cycle it was sent, as a device a cycle ahead of the robot's reads does.
    device_lag_ms: u64,
    /// Commands sent and not yet taken up, with when they are.
    device_queue: std::collections::VecDeque<(u64, DeviceCommand)>,
    /// The conveyor takes a run up and never moves.
    conveyor_never_runs: bool,
    /// The conveyor runs, and goes on whatever it is told.
    conveyor_runs_on: bool,
    /// The conveyor is still ending a run the other way when the transfer's run is
    /// sent.
    ends_a_run_before: bool,
}

/// What the work sends the transfer device.
#[derive(Debug, Clone)]
enum DeviceCommand {
    /// Stop the lift where it stands.
    LiftStop,
    /// Send the lift to a height on the way in, in mm.
    LiftTo(i32),
    /// The transfer order's command.
    Transfer(AttachmentCommand),
}

/// A path for the runtime to start, or for `None`, the path in progress to stop.
type PathCommand = Option<(Uuid, Vec<Waypoint>)>;

/// A lift moving a fixed step a cycle toward its target, in mm.
#[derive(Debug, Clone, Copy)]
struct SimLift {
    mm: i32,
    target: i32,
    rate_mm: i32,
    /// The lift stops here on its way, whatever its target.
    stalls_at: Option<i32>,
    /// The move under way is the transfer: the payload moves once it ends.
    transfer: bool,
}

impl SimRobot {
    fn new(spec: &PortSpec, loaded: bool) -> Self {
        let (world, clock) = clocked(spec);
        Self::in_world(world, clock, spec, loaded)
    }

    /// A robot working at `spec` in a world other robots share, on its `clock`.
    fn in_world(
        world: Arc<EquipmentWorld>,
        clock: Arc<AtomicU64>,
        spec: &PortSpec,
        loaded: bool,
    ) -> Self {
        let mut pio = VirtualPio::new(
            "pio",
            PioCapability::IR | PioCapability::RF,
            2,
            world.robot(),
        );
        pio.connect(Duration::ZERO).unwrap();
        Self {
            pio,
            reads: 0,
            pose: CONTACT,
            duty: DutySample {
                run: RobotRunState::Idle,
                mode: probe_robot::RobotModeState::Automatic,
                localized: true,
                ..DutySample::START
            },
            loaded,
            material: world.material(&spec.id).unwrap(),
            world,
            clock,
            path: None,
            completed: Vec::new(),
            conveyor: None,
            mode: RuntimeMode::Idle,
            dock_off_m: 0.0,
            legs: Vec::new(),
            paths: Vec::new(),
            dock: drawn_dock(),
            stages: Vec::new(),
            refuses_aloud: false,
            never_takes_paths: false,
            faults_at_x: None,
            loses_stops: false,
            drops_paths_unseen: false,
            stopped: Vec::new(),
            queue_ms: 0,
            queue: std::collections::VecDeque::new(),
            dropped: Vec::new(),
            missed: Vec::new(),
            misses_dock: 0,
            retries_miss: false,
            ended_ms: 0,
            loses_completions: false,
            stops_short: false,
            conveyor_stalls: false,
            silent_while_moving: false,
            faults_as_it_moves: false,
            charge_closed: false,
            charge_aux: Aux::Agrees { after_ms: 0 },
            charge_opened_at: None,
            contactor_checks: Vec::new(),
            contactor_checked_ms: 0,
            contactor_failed_ms: None,
            shown_checks: Vec::new(),
            steer_answer: Some((probe_robot::steer_check::SteerOutcome::Passed, 800)),
            steer_asked_at: None,
            steer_asks: 0,
            steer_checks: Vec::new(),
            held: false,
            stops_charge: None,
            on_dock: Vec::new(),
            on_dock_at_paths: Vec::new(),
            left: false,
            model: DockingModel::default(),
            lift: None,
            path_cycles: 3,
            glides: false,
            path_from: CONTACT,
            work_held: false,
            held_at: Vec::new(),
            lift_orders: Vec::new(),
            lift_short: false,
            cancelled_at_end: false,
            scans: false,
            seats: false,
            sensors_unsure: false,
            sensors_silent_until: 0,
            pio_stale: false,
            senses_load: true,
            left_slot: None,
            others_agree: true,
            load_mismatch: false,
            payload_absent: false,
            stage_timeouts: Vec::new(),
            settled: false,
            halted_in_dock: false,
            moved_off_way: false,
            pio_out: PioCommand::default(),
            charger_live: false,
            device_sent: 0,
            device_handled: 0,
            device_lag_ms: 0,
            device_queue: std::collections::VecDeque::new(),
            conveyor_never_runs: false,
            conveyor_runs_on: false,
            ends_a_run_before: false,
        }
    }

    /// What the charge contactor's auxiliary contact tells of it open at `now`.
    fn charge_open(&self, now: u64) -> Option<bool> {
        match self.charge_aux {
            Aux::Agrees { after_ms } => Some(
                !self.charge_closed
                    && self
                        .charge_opened_at
                        .is_none_or(|at| now.saturating_sub(at) >= after_ms),
            ),
            Aux::Disagrees => Some(false),
            Aux::Silent => None,
            // Its last report, from before the contactor was asked open.
            Aux::BankFallsSilent => Some(self.charge_opened_at.is_none() && !self.charge_closed),
        }
    }

    /// What a payload sensor reads of the port at `now`, if the robot has one there.
    fn layer(&self, fitted: bool, now: u64) -> Layer {
        if !fitted {
            Layer::Unfitted
        } else if now < self.sensors_silent_until {
            Layer::Silent
        } else if self.sensors_unsure {
            Layer::Unread
        } else {
            Layer::Reads(self.material.load(Ordering::Acquire))
        }
    }

    /// Runs `step` to its end; returns the result and whether the transfer fault was
    /// raised.
    fn run(&mut self, step: &EquipmentStep) -> (Result<(), HandshakeFailure>, bool) {
        let mut now = 0;
        let mut work = self.begin(step, now);
        let mut faulted = false;
        while now < GIVE_UP_MS {
            if let Some(result) = self.cycle(&mut work, now, &mut faulted) {
                return (result, faulted);
            }
            now += CYCLE_MS;
        }
        panic!("the handshake did not end in {GIVE_UP_MS} ms");
    }

    fn begin(&self, step: &EquipmentStep, now: u64) -> PortWork {
        PortWork::start(step, self.pose, &self.dock, &self.model, now)
            .unwrap()
            .unwrap()
    }

    /// What the robot senses at `now`.
    fn sensed(&self, now: u64) -> Sensed<'_> {
        Sensed {
            now_ms: now,
            pio: PioHeard {
                sample: self.pio.latest_sample(),
                reads: self.reads,
                refused: false,
                stale: self.pio_stale,
                ..PioHeard::default()
            },
            own_load: self.senses_load.then_some(self.loaded),
            left_load: match self.left_slot {
                Some(OtherSlot(load)) => load,
                None => self.senses_load.then_some(self.loaded),
            },
            others_agree: self.others_agree,
            pose: self.pose,
            duty: self.duty,
            completed: &self.completed,
            dropped: &self.dropped,
            missed: &self.missed,
            stopped: &self.stopped,
            transfer_device: Some(self.mode),
            transfer_answers: Some(Answered::after(self.device_handled)),
            lift_mm: self.lift.map(|lift| lift.mm),
            charge_contactor: Some(self.charge_closed),
            charge_open: self.charge_open(now),
            stops_charge: self.stops_charge,
            before_entry: self.layer(self.scans, now),
            before_lift: self.layer(self.seats, now),
            left: self.left,
        }
    }

    /// One cycle at `now`; the handshake's result once it ends.
    fn cycle(
        &mut self,
        work: &mut PortWork,
        now: u64,
        faulted: &mut bool,
    ) -> Option<Result<(), HandshakeFailure>> {
        {
            self.clock.store(now, Ordering::Relaxed);
            self.pio.write().unwrap();
            self.pio.read().unwrap();
            self.reads += 1;
            self.take_up_device_commands(now);
            let commands = work.cycle(&self.sensed(now));
            if self.on_dock.last() != Some(&work.on_dock()) {
                self.on_dock.push(work.on_dock());
            }
            if commands.navigate.is_some() {
                self.on_dock_at_paths.push(work.on_dock());
            }
            self.completed.clear();
            self.dropped.clear();
            self.missed.clear();
            self.stopped.clear();
            *faulted |= commands.transfer_fault;
            self.lift_short |= commands.lift_short;
            self.load_mismatch |= commands.load_mismatch;
            self.payload_absent |= commands.payload_absent;
            self.stage_timeouts.extend(commands.stage_timeout);
            self.settled |= commands.settle_timeouts;
            self.halted_in_dock |= commands.halted_in_dock;
            if commands.moved_off_way {
                // The alarm it raises is an emergency stop.
                self.moved_off_way = true;
                self.duty.fault = RobotFaultState::EmergencyStop;
            }
            self.charger_live = commands.charger_live;
            if self.charge_closed && !commands.charger.close {
                self.charge_opened_at = Some(now);
            }
            self.charge_closed = commands.charger.close;
            if let Some(check) = work.after_charge_check(now) {
                self.shown_checks.push((now, check));
            }
            if let Some(found) = commands.steer_check {
                self.steer_checks.push((now, found));
            }
            self.answer_steering(commands.check_steering, now);
            if let Some(found) = commands.contactor_check {
                self.contactor_checks.push(found);
                self.contactor_checked_ms = now;
                if found == ContactorCheck::Failed {
                    self.contactor_failed_ms = Some(now);
                }
            }
            self.held = commands.charger.hold;
            self.work_held = commands.fork.hold;
            if commands.fork.stop && self.lift.is_some() {
                self.send_device(work, now, DeviceCommand::LiftStop);
            }
            if let Some(mm) = commands.fork.lift {
                self.send_device(work, now, DeviceCommand::LiftTo(mm));
            }
            // As the work sends them: the cancel ahead of the path.
            if commands.cancel_navigation {
                self.queue.push_back((now + self.queue_ms, None));
            }
            self.pio_out = commands.pio;
            self.pio.select_peer(commands.pio.peer).unwrap();
            self.pio.set_outputs(commands.pio.lines);
            if let Some(path) = commands.navigate {
                self.queue.push_back((now + self.queue_ms, Some(path)));
            }
            while self.queue.front().is_some_and(|(due, _)| *due <= now) {
                let (_, command) = self.queue.pop_front().unwrap();
                self.take_command(command);
            }
            if self.stages.last() != Some(&commands.stage) {
                self.stages.push(commands.stage);
            }
            if let Some(command) = commands.transfer {
                self.send_device(work, now, DeviceCommand::Transfer(command));
            }
            // Last, as the robot's handshake ends once it has sent the cycle's own.
            if let Some(result) = commands.finished {
                self.ended_ms = now;
                self.cancelled_at_end = commands.cancel_navigation;
                return Some(result);
            }
            self.advance();
        }
        None
    }

    /// Sends `command` to the transfer device at `now`, telling the work its turn,
    /// and takes it up at once without a lag.
    fn send_device(&mut self, work: &mut PortWork, now: u64, command: DeviceCommand) {
        if self.ends_a_run_before
            && matches!(
                command,
                DeviceCommand::Transfer(AttachmentCommand::Action(_))
            )
        {
            self.ends_a_run_before = false;
            self.conveyor = Some((false, 3));
        }
        self.device_sent += 1;
        let turn = WriteTurn::nth(self.device_sent);
        if matches!(command, DeviceCommand::Transfer(_)) {
            work.transfer_sent(turn, now);
        } else {
            work.device_sent(turn, now);
        }
        self.device_queue
            .push_back((now + self.device_lag_ms, command));
        if self.device_lag_ms == 0 {
            self.take_up_device_commands(now);
        }
    }

    /// The transfer device takes up the commands due by `now`, in the order sent.
    fn take_up_device_commands(&mut self, now: u64) {
        while self
            .device_queue
            .front()
            .is_some_and(|(due, _)| *due <= now)
        {
            let (_, command) = self.device_queue.pop_front().unwrap();
            self.device_handled += 1;
            self.act_on(command);
        }
    }

    /// What the transfer device does on `command`.
    fn act_on(&mut self, command: DeviceCommand) {
        match command {
            DeviceCommand::LiftStop => {
                if let Some(lift) = &mut self.lift {
                    lift.target = lift.mm;
                }
            }
            DeviceCommand::LiftTo(mm) => self.lift_to(mm, false),
            DeviceCommand::Transfer(command) => match command {
                AttachmentCommand::Action(AttachmentAction::ConveyorForward) => {
                    if !self.conveyor_never_runs {
                        self.conveyor = Some((true, 4));
                    }
                }
                AttachmentCommand::Action(AttachmentAction::ConveyorReverse) => {
                    if !self.conveyor_never_runs {
                        self.conveyor = Some((false, 4));
                    }
                }
                AttachmentCommand::Action(AttachmentAction::LiftTo { height_mm }) => {
                    self.lift_to(height_mm, true);
                }
                AttachmentCommand::Cancel => {
                    self.conveyor = None;
                    if let Some(lift) = &mut self.lift {
                        lift.target = lift.mm;
                    }
                }
                other => panic!("unexpected transfer command {other:?}"),
            },
        }
    }

    /// The runtime takes a steering check asked for at `now`, as a new round with
    /// nothing found yet, counts it on while it runs, and finds
    /// [`steer_answer`](Self::steer_answer) its time after. With no answer it takes
    /// the check and goes quiet on it.
    fn answer_steering(&mut self, asked: bool, now: u64) {
        if asked {
            self.steer_asks += 1;
            self.steer_asked_at = Some(now);
            self.duty.steer_check.round += 1;
            self.duty.steer_check.outcome = None;
            self.duty.steer_check.elapsed_ms = 0;
            self.duty.steer_check.limit_ms = STEER_BOUND_MS;
        }
        if let (Some(at), Some((found, after))) = (self.steer_asked_at, self.steer_answer) {
            if now >= at + after {
                self.duty.steer_check.outcome = Some(found);
                self.steer_asked_at = None;
            } else {
                self.duty.steer_check.elapsed_ms = now - at;
            }
        }
    }

    /// The runtime takes `command` from its queue: a path to start, or `None` to
    /// stop the one in progress.
    fn take_command(&mut self, command: PathCommand) {
        match command {
            None => {
                self.path = None;
                self.duty.task = None;
                self.duty.run = RobotRunState::Idle;
            }
            Some((id, _)) if self.refuses_aloud || !self.duty.mode.is_automatic() => {
                self.dropped.push(id);
            }
            Some(_) if self.never_takes_paths => {}
            Some((id, _)) if self.drops_paths_unseen => self.stopped.push(id),
            Some((id, waypoints)) => {
                let goal = waypoints.last().unwrap();
                self.retries_miss = goal.retry_miss;
                self.legs.push(goal.leg);
                self.paths.push(waypoints.clone());
                let goal = Pose {
                    x: goal.x,
                    y: goal.y,
                    theta: goal.theta.unwrap(),
                };
                self.path = Some((id, goal, self.path_cycles));
                self.path_from = self.pose;
                self.duty.task = Some(id);
                self.duty.run = RobotRunState::Navigating;
            }
        }
    }

    /// The runtime takes whatever still waits in its command queue, as it would
    /// once the handshake has ended.
    fn settle(&mut self) {
        while let Some((_, command)) = self.queue.pop_front() {
            self.take_command(command);
        }
    }

    /// Sends the lift to `mm`, for the transfer or not.
    fn lift_to(&mut self, mm: i32, transfer: bool) {
        self.lift_orders.push(mm);
        let lift = self.lift.as_mut().expect("a robot with a lift");
        lift.target = mm;
        lift.transfer = transfer;
    }

    fn advance(&mut self) {
        if !self.duty.mode.is_automatic() {
            // The path stays the robot's, which stands where it is.
        } else if self.work_held && self.path.is_some() {
            self.held_at.push(self.pose);
        } else if let Some((id, goal, left)) = self.path {
            if left == 0 && self.stops_short {
                self.path = None;
                self.duty.task = None;
                self.duty.run = RobotRunState::Idle;
            } else if left == 0 && self.misses_dock > 0 && (goal.x - DOCK.0).abs() < 1e-9 {
                // The precise stop ends off its heading: the runtime drops the path,
                // and reports no work fault when the path leaves the miss to retry.
                self.misses_dock -= 1;
                self.pose = Pose {
                    theta: goal.theta + 0.2,
                    ..goal
                };
                self.path = None;
                self.duty.task = None;
                self.duty.run = RobotRunState::Idle;
                self.dropped.push(id);
                if self.retries_miss {
                    self.missed.push(id);
                }
            } else if left == 0
                && self
                    .faults_at_x
                    .take_if(|x| (goal.x - *x).abs() < 1e-9)
                    .is_some()
            {
                self.pose = goal;
                self.path = None;
                self.duty.task = None;
                self.duty.run = RobotRunState::Idle;
                self.duty.fault = probe_robot::RobotFaultState::Fault;
                if !self.loses_stops {
                    self.stopped.push(id);
                }
            } else if left == 0 {
                self.pose = goal;
                if (goal.x - DOCK.0).abs() < 1e-9 {
                    self.pose.x += self.dock_off_m;
                }
                self.path = None;
                self.duty.task = None;
                self.duty.run = RobotRunState::Idle;
                if !self.loses_completions {
                    self.completed.push(id);
                }
            } else {
                self.path = Some((id, goal, left - 1));
                if self.glides {
                    let done = f64::from(self.path_cycles - left + 1) / f64::from(self.path_cycles);
                    self.pose = Pose {
                        x: self.path_from.x + (goal.x - self.path_from.x) * done,
                        y: self.path_from.y + (goal.y - self.path_from.y) * done,
                        theta: goal.theta,
                    };
                }
            }
        }
        self.mode = if let Some(lift) = &mut self.lift {
            lift.advance(&mut self.loaded, &self.material)
        } else if self.conveyor.is_some() || self.conveyor_runs_on {
            RuntimeMode::Active
        } else {
            RuntimeMode::Idle
        };
        if let Some((forward, left)) = self.conveyor {
            if self.silent_while_moving {
                self.world.set_scenario("A1", Scenario::Silent);
            }
            if left == 2 && self.faults_as_it_moves {
                self.material.store(!forward, Ordering::Release);
                self.conveyor = None;
                self.mode = RuntimeMode::Error;
                return;
            }
            if left == 2 && !self.conveyor_stalls && self.loaded != forward {
                self.loaded = forward;
                self.material.store(!forward, Ordering::Release);
            }
            self.conveyor = left.checked_sub(1).map(|left| (forward, left));
        }
    }
}

/// Samples read before the work's lines were written answer the lines before, so
/// no step takes its answer from them: the robot never docks, and the step times
/// out with nothing moved. See ADR-108.
#[test]
fn samples_that_answer_the_lines_before_answer_no_step() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.pio_stale = true;

    let (result, faulted) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    let failure = result.unwrap_err();
    assert_eq!(failure.phase, TransferPhase::Before);
    assert!(failure.stage <= 1, "stage {}", failure.stage);
    assert!(!faulted);
    assert!(robot.legs.is_empty(), "never docked");
    assert!(robot.material.load(Ordering::Acquire), "nothing moved");
}

#[test]
fn a_pick_docks_takes_the_payload_and_comes_back_to_the_contact_node() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);

    let (result, faulted) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert_eq!(result, Ok(()));
    assert!(!faulted);
    assert!(robot.loaded);
    assert!(!robot.material.load(Ordering::Acquire));
    assert_eq!(robot.pose, CONTACT);
}

/// A handshake whose task the robot left to an emergency stop moves nothing once
/// the stop is reset: no drive into the dock and no transfer, and it ends as
/// failed where the robot stands. The robot never counts as on the dock, so no
/// dock marker is written for it, and its lines go down as a failed one's do
/// rather than staying up as a halt in the dock leaves them.
#[test]
fn a_handshake_on_a_task_the_robot_left_moves_nothing_after_the_reset() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    let mut work = robot.begin(&step(&spec, TransferDirection::Receive, 0), 0);
    let mut faulted = false;
    robot.left = true;
    robot.duty.fault = probe_robot::RobotFaultState::EmergencyStop;
    let mut now = 0;
    for _ in 0..10 {
        assert!(robot.cycle(&mut work, now, &mut faulted).is_none());
        now += CYCLE_MS;
    }
    robot.duty.fault = probe_robot::RobotFaultState::None;
    let result = loop {
        if let Some(result) = robot.cycle(&mut work, now, &mut faulted) {
            break result;
        }
        now += CYCLE_MS;
        assert!(now < GIVE_UP_MS, "the handshake did not end");
    };

    assert!(result.is_err(), "{result:?}");
    assert!(robot.on_dock_at_paths.is_empty(), "never drove");
    assert_eq!(robot.on_dock, [false], "never on the dock");
    assert_eq!(robot.pio_out, PioCommand::default(), "its lines are down");
    assert!(!robot.loaded, "nothing moved onto the robot");
    assert!(
        robot.material.load(Ordering::Acquire),
        "the payload stays at the port"
    );
}

#[test]
fn the_robot_is_on_the_dock_from_ordering_the_drive_in_until_the_drive_out_is_done() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);

    let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert_eq!(result, Ok(()));
    assert_eq!(robot.on_dock, [false, true, false]);
    // Set before the drive in is handed on, so the marker is written before the robot
    // moves; still set as the drive out starts.
    assert_eq!(robot.on_dock_at_paths, [true, true]);
}

#[test]
fn a_robot_halted_on_the_dock_stays_on_it() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.silent_while_moving = true;

    let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert!(result.is_err());
    assert_eq!(robot.on_dock, [false, true]);
}

#[test]
fn a_drop_at_a_bidirectional_port_hands_the_payload_over() {
    let [_, _, both] = seeded_bodies();
    let spec = port(both, false);
    let mut robot = SimRobot::new(&spec, true);

    let (result, _) = robot.run(&step(&spec, TransferDirection::Deliver, 0));

    assert_eq!(result, Ok(()));
    assert!(!robot.loaded);
    assert!(robot.material.load(Ordering::Acquire));
}

#[test]
fn equipment_raising_its_error_at_stage_four_fails_before_the_transfer_with_the_payload_on_it() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.world.set_scenario("A1", Scenario::ErrorAt(4));

    let (result, faulted) = robot.run(&step(&spec, TransferDirection::Receive, 2));

    let failure = result.unwrap_err();
    assert_eq!(
        (
            failure.phase,
            failure.stage,
            failure.cause,
            failure.payload,
            failure.retries_used
        ),
        (
            TransferPhase::Before,
            4,
            Some(HandshakeCause::Interlock),
            PayloadHolder::Equipment,
            0
        )
    );
    assert!(!faulted);
    assert!(robot.material.load(Ordering::Acquire));
}

#[test]
fn a_docking_outside_the_tolerance_backs_out_and_fails_on_the_pose() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.dock_off_m = 0.05;

    let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    let failure = result.unwrap_err();
    assert_eq!(failure.cause, Some(HandshakeCause::PoseTolerance));
    assert_eq!(failure.phase, TransferPhase::Before);
    assert_eq!(robot.pose, CONTACT, "backed out to the contact node");
}

/// A stop missed off its heading in the dock, before any transfer, is a docking
/// outside the tolerance: it backs out and fails on the pose, as one off position
/// does, and only the drive in leaves a miss to retry.
#[test]
fn a_docking_that_misses_its_stop_backs_out_and_fails_on_the_pose() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.misses_dock = 1;

    let (result, faulted) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    let failure = result.unwrap_err();
    assert_eq!(failure.cause, Some(HandshakeCause::PoseTolerance));
    assert_eq!(failure.phase, TransferPhase::Before);
    assert!(!faulted, "no transfer fault");
    assert_eq!(robot.pose, CONTACT, "backed out to the contact node");
    let [into, out] = [&robot.paths[0], robot.paths.last().unwrap()];
    assert!(into.iter().all(|w| w.retry_miss), "the drive in");
    assert!(out.iter().all(|w| !w.retry_miss), "the drive out");
}

#[test]
fn a_docking_that_misses_its_stop_is_retried_from_the_entry_node() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.misses_dock = 1;

    let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 1));

    assert_eq!(result, Ok(()));
    assert!(robot.loaded);
}

#[test]
fn a_cancel_goes_ahead_of_the_hold_and_lets_it_be_asked_for_again() {
    let sent = |cancel, hold, held: &mut bool| {
        super::ahead_of_path(cancel, hold, held)
            .into_iter()
            .flatten()
            .map(|c| format!("{c:?}"))
            .collect::<Vec<_>>()
    };
    let mut held = true;
    assert_eq!(
        sent(true, true, &mut held),
        ["CancelTask", "HoldForWork(true)"],
        "the cancel let go of it"
    );
    assert!(held);
    assert!(
        sent(false, true, &mut held).is_empty(),
        "sent when it changes"
    );
    assert_eq!(sent(true, false, &mut held), ["CancelTask"]);
    assert!(!held);
    assert_eq!(sent(false, true, &mut held), ["HoldForWork(true)"]);
}

/// A path the runtime takes up late, as on a loaded host, is waited for: load
/// makes the work slow, never failed. The runtime refuses a path it will not
/// drive with an event of its own.
#[test]
fn a_path_taken_up_late_is_waited_for_and_the_work_goes_on() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.queue_ms = super::DRIVE_TAKE_UP_MS + 500;

    let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert!(result.is_ok(), "{result:?}");
    assert!(
        robot.ended_ms > super::DRIVE_TAKE_UP_MS,
        "ended at {} ms",
        robot.ended_ms
    );
}

/// A path the runtime never takes up, and says nothing of, is waited for no
/// longer than the step's own time: the step times out with its alarm, so the
/// work never stands silent on it.
#[test]
fn a_path_never_taken_up_ends_by_its_steps_time_with_the_timeout_alarm() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.never_takes_paths = true;

    let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    let failure = result.unwrap_err();
    let stage = u16::try_from(failure.stage).unwrap();
    assert_eq!(
        robot.stage_timeouts,
        [stage, stage],
        "the docking step, then the drive back out of it"
    );
    assert!(robot.halted_in_dock, "left where it stands for a person");
    assert!(
        robot.ended_ms > super::DRIVE_TAKE_UP_MS,
        "waited past the take-up time: ended at {} ms",
        robot.ended_ms
    );
}

#[test]
fn a_path_the_runtime_refuses_fails_at_once_not_after_the_take_up_wait() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.refuses_aloud = true;

    let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert_eq!(result.unwrap_err().cause, Some(HandshakeCause::RobotAction));
    assert!(
        robot.ended_ms < super::DRIVE_TAKE_UP_MS,
        "ended at {} ms",
        robot.ended_ms
    );
}

/// A path the runtime took up and let go for a stop between two cycles was never
/// seen in it: its event fails the drive at once, as one seen there and then gone,
/// rather than after the step's own time.
#[test]
fn a_path_let_go_before_it_was_seen_fails_at_once_not_by_its_steps_time() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.drops_paths_unseen = true;

    let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert_eq!(result.unwrap_err().cause, Some(HandshakeCause::RobotAction));
    assert!(robot.stage_timeouts.is_empty(), "no step ran out of time");
    assert!(
        robot.ended_ms < super::DRIVE_TAKE_UP_MS,
        "ended at {} ms",
        robot.ended_ms
    );
}

#[test]
fn a_missed_completion_still_counts_once_the_robot_rests_at_the_goal() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.loses_completions = true;

    let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert_eq!(result, Ok(()));
    assert!(robot.loaded);
}

#[test]
fn without_a_tolerance_a_path_dropped_short_of_the_dock_fails_and_nothing_is_transferred() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut dispatch = step(&spec, TransferDirection::Receive, 0);
    dispatch.dock_tolerance = None;
    let mut robot = SimRobot::new(&spec, false);
    robot.stops_short = true;

    let (result, _) = robot.run(&dispatch);

    assert_eq!(result.unwrap_err().cause, Some(HandshakeCause::RobotAction));
    assert!(!robot.loaded);
    assert!(robot.material.load(Ordering::Acquire));
}

#[test]
fn without_a_tolerance_a_dropped_dock_path_is_no_completion_wherever_the_robot_rests() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut dispatch = step(&spec, TransferDirection::Receive, 0);
    dispatch.dock_tolerance = None;
    let mut work = PortWork::start(
        &dispatch,
        CONTACT,
        &drawn_dock(),
        &DockingModel::default(),
        0,
    )
    .unwrap()
    .unwrap();
    work.drive = Some(super::Drive {
        order: 1,
        to: probe_handshake::DriveTo::Dock,
        path: Uuid::new_v4(),
        since: 0,
        take_up: super::TakeUp::TakenUp,
        may_run: true,
        progress: probe_handshake::Progress::Running,
    });
    for pose in [CONTACT, work.way.dock] {
        work.drive.as_mut().unwrap().progress = probe_handshake::Progress::Running;
        work.watch_drive(&Sensed {
            now_ms: CYCLE_MS,
            pio: PioHeard::default(),
            own_load: Some(false),
            left_load: Some(false),
            others_agree: true,
            pose,
            duty: DutySample {
                run: RobotRunState::Idle,
                task: None,
                ..DutySample::START
            },
            completed: &[],
            dropped: &[],
            missed: &[],
            stopped: &[],
            transfer_device: Some(RuntimeMode::Idle),
            transfer_answers: None,
            lift_mm: None,
            charge_contactor: None,
            charge_open: None,
            stops_charge: None,
            before_entry: Layer::Unfitted,
            before_lift: Layer::Unfitted,
            left: false,
        });
        assert_eq!(
            work.drive.unwrap().progress,
            probe_handshake::Progress::Failed(probe_handshake::ActionFailure::Blocked),
            "resting at {pose:?}"
        );
    }
}

#[test]
fn without_a_tolerance_a_completed_docking_is_not_judged() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut dispatch = step(&spec, TransferDirection::Receive, 0);
    dispatch.dock_tolerance = None;
    let mut robot = SimRobot::new(&spec, false);
    robot.dock_off_m = 0.05;

    let (result, _) = robot.run(&dispatch);

    assert_eq!(result, Ok(()));
    assert!(robot.loaded);
}

#[test]
fn a_conveyor_that_stops_short_of_its_goal_fails_the_transfer_as_the_robots_own_action() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.conveyor_stalls = true;

    let (result, faulted) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert_eq!(result.unwrap_err().cause, Some(HandshakeCause::RobotAction));
    assert!(!faulted);
    assert!(robot.material.load(Ordering::Acquire), "nothing moved");
}

/// A conveyor that takes the run up and stands still, on a robot with no load sensor
/// to say otherwise, never showed the payload moving: the transfer fails as the
/// robot's own action rather than pass for done with the payload where it was. See
/// ADR-108.
#[test]
fn a_conveyor_that_never_ran_is_no_transfer_done_without_a_load_sensor() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.senses_load = false;
    robot.conveyor_never_runs = true;

    let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert_eq!(result.unwrap_err().cause, Some(HandshakeCause::RobotAction));
    assert!(robot.material.load(Ordering::Acquire), "nothing moved");
}

/// A conveyor still finishing the run before, slow to take the next one up, shows
/// running and then stopping before it has the new run at all: read as the new run's,
/// the transfer would be judged over with nothing moved. Judged only once the device
/// has taken the run up, the transfer waits for the run it asked for and the payload
/// moves. See ADR-108.
#[test]
fn a_run_before_still_ending_is_not_taken_for_the_one_asked_for() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.ends_a_run_before = true;
    robot.device_lag_ms = 300;

    let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert!(result.is_ok(), "{result:?}");
    assert!(robot.loaded, "the payload came on");
    assert!(
        !robot.material.load(Ordering::Acquire),
        "and left the equipment"
    );
}

/// A transfer device that never takes the run up fails the transfer as the robot's
/// own action once it has been silent too long: waiting for its answer never waits
/// for good.
#[test]
fn a_device_that_never_takes_the_run_up_fails_the_transfer() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.device_lag_ms = u64::MAX / 2;

    let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert_eq!(result.unwrap_err().cause, Some(HandshakeCause::RobotAction));
    assert!(robot.material.load(Ordering::Acquire), "nothing moved");
}

#[test]
fn equipment_falling_silent_while_the_payload_moves_raises_the_transfer_fault() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.silent_while_moving = true;

    let (result, faulted) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert_eq!(result.unwrap_err().phase, TransferPhase::During);
    assert!(faulted);
}

/// A conveyor that faults as the payload leaves the equipment, the robot's sensor
/// not yet reading it on, fails the transfer while the payload moves: the robot
/// raises the transfer fault and stays where it stands, never backing out with the
/// payload between it and the equipment.
#[test]
fn a_conveyor_faulting_as_the_payload_moves_raises_the_transfer_fault_where_it_stands() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.faults_as_it_moves = true;

    let (result, faulted) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert_eq!(result.unwrap_err().phase, TransferPhase::During);
    assert!(faulted);
    assert_eq!(robot.legs.len(), 1, "in, and not out");
}

#[test]
fn the_handshake_reports_each_stage_of_work_in_turn() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);

    let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert_eq!(result, Ok(()));
    // Docked from the end of the drive in to the start of the drive out, with no gap
    // between the steps that move the payload. `run` clears the stage once the work
    // ends.
    assert_eq!(
        robot.stages,
        [
            None,
            Some(WorkStage::Docking),
            Some(WorkStage::Transfer),
            Some(WorkStage::Undocking),
        ]
    );
}

#[test]
fn a_port_another_robot_is_working_answers_nothing_and_the_second_robot_moves_nothing() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let (world, clock) = clocked(&spec);
    let mut first = SimRobot::in_world(Arc::clone(&world), Arc::clone(&clock), &spec, false);
    let mut second = SimRobot::in_world(Arc::clone(&world), clock, &spec, false);
    let step = step(&spec, TransferDirection::Receive, 0);

    // The second robot starts while the first holds the port.
    let late = 100;
    let mut first_work = first.begin(&step, 0);
    let mut second_work = None;
    let (mut first_faulted, mut second_faulted) = (false, false);
    let (mut first_result, mut second_result) = (None, None);
    let mut now = 0;
    while now < GIVE_UP_MS && (first_result.is_none() || second_result.is_none()) {
        if first_result.is_none() {
            first_result = first.cycle(&mut first_work, now, &mut first_faulted);
        }
        if now >= late && second_result.is_none() {
            let work = second_work.get_or_insert_with(|| second.begin(&step, now));
            second_result = second.cycle(work, now, &mut second_faulted);
        }
        now += CYCLE_MS;
    }

    assert_eq!(first_result, Some(Ok(())), "the first robot is undisturbed");
    assert!(first.ended_ms > late, "the two overlapped");
    assert!(first.loaded);
    let refused = second_result
        .expect("the second handshake ends")
        .unwrap_err();
    // It heard no signal: the port answered only the first robot, then had no payload
    // to hand over.
    assert_eq!(refused.cause, Some(HandshakeCause::NoSignal), "{refused:?}");
    assert!(second.legs.is_empty(), "it never drove in");
    assert!(!second.loaded);
    assert!(!first_faulted && !second_faulted);
    assert!(!first.material.load(Ordering::Acquire), "taken once");
}

mod again;
mod charge;
mod error_signal;
mod follow_on;
mod fork;
mod leaving;
mod midway;
#[cfg(feature = "virtual")]
mod on_a_robot;
mod taken_over;

impl SimLift {
    /// One cycle of the lift; returns its mode. A transfer move that ends moves the
    /// payload: onto the robot when it went up under one, off it when it went down
    /// carrying one.
    fn advance(&mut self, loaded: &mut bool, material: &AtomicBool) -> RuntimeMode {
        let goal = self.stalls_at.map_or(self.target, |stall| {
            if (self.mm..=self.target).contains(&stall) || (self.target..=self.mm).contains(&stall)
            {
                stall
            } else {
                self.target
            }
        });
        let before = self.mm;
        self.mm += (goal - self.mm).clamp(-self.rate_mm, self.rate_mm);
        if self.transfer && self.mm == self.target {
            self.transfer = false;
            let up = self.mm > before;
            if up && material.load(Ordering::Acquire) {
                *loaded = true;
                material.store(false, Ordering::Release);
            } else if self.mm < before && *loaded {
                *loaded = false;
                material.store(true, Ordering::Release);
            }
        }
        if self.mm != goal {
            RuntimeMode::Active
        } else if self.mm > 0 {
            RuntimeMode::Holding
        } else {
            RuntimeMode::Idle
        }
    }
}

/// A dock the layout draws: the entry node at the origin and the contact node
/// where the port's dock lies, driven in forward and backed out.
fn drawn_dock() -> Dock {
    Dock {
        entry: (CONTACT.x, CONTACT.y),
        into: Waypoint::new(DOCK.0, 0.0).with_leg(drawn(0.0, true)),
        out: Waypoint::new(CONTACT.x, CONTACT.y).with_leg(drawn(std::f64::consts::PI, false)),
    }
}

fn drawn(offset: f64, turn_at_start: bool) -> Leg {
    Leg {
        attitude: Attitude::Tangent { offset },
        turn_at_start,
        precise: true,
        speed_limit: None,
    }
}

#[test]
fn through_a_drawn_dock_the_robot_drives_its_links_in_and_out() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);

    let (result, faulted) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert_eq!(result, Ok(()));
    assert!(!faulted);
    assert!(robot.loaded);
    let dock = drawn_dock();
    assert_eq!(
        robot.paths,
        [
            vec![Waypoint {
                theta: Some(0.0),
                retry_miss: true,
                ..dock.into
            }],
            vec![Waypoint {
                theta: Some(0.0),
                ..dock.out
            }],
        ],
        "the links' legs as drawn"
    );
    assert_eq!(robot.pose, CONTACT, "back on the entry node");
}

/// A docking drives its links no faster than they allow: making a link's leg
/// precise keeps its speed limit.
#[test]
fn a_docking_keeps_the_speed_limits_of_its_links() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    let limited = |waypoint: Waypoint, limit| {
        let leg = Leg {
            speed_limit: Some(limit),
            ..waypoint.leg
        };
        waypoint.with_leg(leg)
    };
    let drawn = drawn_dock();
    robot.dock = Dock {
        into: limited(drawn.into, 0.02),
        out: limited(drawn.out, 0.03),
        ..drawn
    };

    let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert_eq!(result, Ok(()));
    let limits: Vec<_> = robot
        .paths
        .iter()
        .map(|path| path.iter().map(|w| w.leg.speed_limit).collect::<Vec<_>>())
        .collect();
    assert_eq!(limits, [vec![Some(0.02)], vec![Some(0.03)]]);
}

#[test]
fn a_failure_in_a_drawn_dock_backs_out_by_its_link_to_the_entry_node() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.dock_off_m = 0.05;

    let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    let failure = result.unwrap_err();
    assert_eq!(failure.cause, Some(HandshakeCause::PoseTolerance));
    assert_eq!(robot.legs.last(), Some(&drawn_dock().out.leg));
    assert_eq!(robot.pose, CONTACT, "backed out to the entry node");
}

/// A drive to a node ends near it: a robot that stopped off the entry node steps
/// onto it before the link in, so it enters on the link's line.
#[test]
fn a_robot_stopped_off_the_entry_node_steps_onto_it_before_the_way_in() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.pose = Pose {
        x: -0.1,
        y: 0.05,
        theta: 1.0,
    };

    let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert_eq!(result, Ok(()));
    let onto = &robot.paths[0][0];
    assert_eq!((onto.x, onto.y), (CONTACT.x, CONTACT.y));
    assert!(onto.leg.precise);
    assert!((robot.paths[0][1].x - DOCK.0).abs() < 1e-12);
}

/// A robot that stopped past the entry node on the entry line drives in from where
/// it stands; going back onto the node would turn it round there and again. Off
/// the line it steps onto the node first.
#[test]
fn a_robot_stopped_past_the_entry_node_on_the_entry_line_drives_straight_in() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let first_path = |y: f64| {
        let mut robot = SimRobot::new(&spec, false);
        robot.pose = Pose {
            x: 0.1,
            y,
            theta: 0.0,
        };
        let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 0));
        assert_eq!(result, Ok(()));
        robot.paths[0]
            .iter()
            .map(|w| (w.x, w.y))
            .collect::<Vec<_>>()
    };

    assert_eq!(first_path(0.0), [DOCK], "on the line");
    assert_eq!(
        first_path(0.05),
        [(CONTACT.x, CONTACT.y), DOCK],
        "off the line"
    );
}

/// A robot standing inside the dock short of the contact node, as after a halt on its
/// way in, or off the way out, as people left it, is refused before anything moves: its
/// way onto the entry node would start with a turn in the equipment. Docked it is taken,
/// and within the entry node's arrival radius past it, it stands at the entry node.
#[test]
fn a_robot_standing_inside_the_dock_undocked_is_refused_before_it_moves() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let dispatch = step(&spec, TransferDirection::Receive, 0);
    let from = |x: f64, y: f64, theta: f64| {
        let at = Pose { x, y, theta };
        PortWork::start(&dispatch, at, &drawn_dock(), &DockingModel::default(), 0)
            .map(|work| work.is_some())
    };
    let refused = || Err(IN_THE_DOCK.to_owned());

    assert_eq!(from(DOCK.0, 0.0, 0.0), Ok(true), "docked");
    assert_eq!(from(DOCK.0 / 2.0, 0.0, 0.0), refused(), "halfway in");
    assert_eq!(from(DOCK.0, 0.1, 0.0), refused(), "beside the way out");
    assert_eq!(from(DOCK.0, 0.0, 0.5), refused(), "turned in the dock");
    assert_eq!(
        from(0.15, 0.0, 0.0),
        Ok(true),
        "within the entry node's arrival radius"
    );
}

/// An entry node drawn with an arrival radius past the contact node does not make a
/// robot standing on the contact node one outside the dock: it comes out first.
#[test]
fn an_entry_radius_reaching_the_contact_does_not_let_a_robot_start_inside() {
    let [transfer, _, _] = seeded_bodies();
    let dispatch = step(&port(transfer, true), TransferDirection::Receive, 0);
    let mut dock = drawn_dock();
    dock.out.arrival_m = Some(2.0);
    let at = |x: f64| Pose {
        x,
        y: 0.0,
        theta: 0.0,
    };
    let in_dock = |x: f64| {
        PortWork::start(&dispatch, at(x), &dock, &DockingModel::default(), 0)
            .map(|work| work.expect("work at the port").on_dock())
    };
    assert_eq!(in_dock(DOCK.0), Ok(true));
    assert_eq!(in_dock(0.15), Ok(false), "at the entry node");
}

/// A differential robot drives a fixed-heading dock link only along its heading:
/// drawn a couple of degrees off, the robot would steer across the line inside the
/// dock and may miss the contact node. An omnidirectional robot slides along it.
#[test]
fn a_fixed_heading_dock_link_takes_a_differential_robot_only_along_its_heading() {
    let fixed = |heading: f64, turn_at_start: bool| Leg {
        attitude: Attitude::Fixed { heading },
        turn_at_start,
        precise: true,
        speed_limit: None,
    };
    let drawn_at = |heading: f64| Dock {
        into: Waypoint::new(DOCK.0, 0.0).with_leg(fixed(heading, true)),
        out: Waypoint::new(CONTACT.x, CONTACT.y).with_leg(fixed(heading, false)),
        ..drawn_dock()
    };
    let differential = DockingModel::default();
    let off = 2.4_f64.to_radians();

    assert_eq!(differential.judge(&drawn_at(0.0), false), Ok(0.0));
    assert_eq!(
        differential.judge(&drawn_at(0.0005), false),
        Ok(0.0005),
        "within a milliradian"
    );
    assert_eq!(
        differential.judge(&drawn_at(off), false),
        Err(CANNOT_DRIVE_ENTRY),
        "off by as little as it can miss at"
    );
    let omni = DockingModel {
        kinematics: probe_robot::types::KinematicsModel::Mecanum,
        ..DockingModel::default()
    };
    assert_eq!(omni.judge(&drawn_at(off), false), Ok(off));
}

#[test]
fn a_drawn_dock_is_judged_by_its_links_and_the_robots_sides() {
    use std::f64::consts::{FRAC_PI_2, PI};
    let front = DockingModel::default();
    assert_eq!(front.judge(&drawn_dock(), false), Ok(0.0));

    let backed_in = Dock {
        into: Waypoint::new(DOCK.0, 0.0).with_leg(drawn(PI, true)),
        out: Waypoint::new(0.0, 0.0).with_leg(drawn(0.0, false)),
        ..drawn_dock()
    };
    assert_eq!(
        front.judge(&backed_in, false),
        Err(TRANSFER_SIDE_AWAY),
        "the device at the front would face out of the dock"
    );
    let rear = DockingModel {
        sides: vec![probe_robot::types::TransferSide { angle_rad: PI }],
        ..DockingModel::default()
    };
    assert!(
        rear.judge(&backed_in, false)
            .is_ok_and(|heading| probe_math::angle::delta_theta(heading, PI).abs() < 1e-9)
    );

    let out_forward = Dock {
        out: Waypoint::new(0.0, 0.0).with_leg(drawn(0.0, false)),
        ..drawn_dock()
    };
    assert_eq!(
        front.judge(&out_forward, false),
        Err(CANNOT_DRIVE_ENTRY),
        "it would have to turn in the dock"
    );
    let sideways = Dock {
        into: Waypoint::new(DOCK.0, 0.0).with_leg(drawn(FRAC_PI_2, true)),
        ..drawn_dock()
    };
    assert_eq!(front.judge(&sideways, false), Err(CANNOT_DRIVE_ENTRY));

    let free_in = Dock {
        into: Waypoint::new(DOCK.0, 0.0),
        ..drawn_dock()
    };
    assert_eq!(
        front.judge(&free_in, false),
        Ok(0.0),
        "a way in without a rule is forward"
    );
}

/// A pick at a port whose equipment never gets to step `stall`.
fn stalled_pick(stall: u16, retries: u8) -> (SimRobot, Result<(), HandshakeFailure>, bool) {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.world.set_scenario("A1", Scenario::StallAt(stall));
    let (result, faulted) = robot.run(&step(&spec, TransferDirection::Receive, retries));
    (robot, result, faulted)
}

#[test]
fn a_step_timing_out_before_the_dock_raises_its_alarm_and_settles_it_at_the_entry_node() {
    let (robot, result, faulted) = stalled_pick(1, 0);

    let failure = result.unwrap_err();
    assert_eq!((failure.stage, failure.phase), (2, TransferPhase::Before));
    assert_eq!(robot.stage_timeouts, [2], "the step that timed out");
    assert!(robot.settled, "the lines are down off the dock");
    assert!(!robot.halted_in_dock && !faulted);
    assert_eq!(robot.on_dock, [false], "never drove in");
}

#[test]
fn a_step_timing_out_in_the_dock_before_the_transfer_settles_once_backed_out() {
    let (robot, result, faulted) = stalled_pick(4, 1);

    let failure = result.unwrap_err();
    assert_eq!((failure.stage, failure.phase), (5, TransferPhase::Before));
    assert_eq!(robot.stage_timeouts, [5, 5], "the first try and the retry");
    assert!(robot.settled);
    assert!(!robot.halted_in_dock && !faulted);
    assert_eq!(robot.on_dock.last(), Some(&false), "backed out");
}

#[test]
fn a_step_timing_out_on_the_transfer_halts_in_the_dock_beside_the_transfer_fault() {
    let (robot, result, faulted) = stalled_pick(6, 0);

    let failure = result.unwrap_err();
    assert_eq!((failure.stage, failure.phase), (6, TransferPhase::During));
    assert_eq!(robot.stage_timeouts, [6]);
    assert!(faulted, "the transfer fault stands too");
    assert!(robot.halted_in_dock, "stopped in the dock for a person");
    assert!(!robot.settled, "nothing settles it in the dock");
}

#[test]
fn the_last_release_timing_out_at_the_entry_node_settles_there() {
    let (robot, result, _) = stalled_pick(8, 0);

    let failure = result.unwrap_err();
    assert_eq!((failure.stage, failure.phase), (9, TransferPhase::After));
    assert_eq!(robot.stage_timeouts, [9]);
    assert!(robot.settled && !robot.halted_in_dock);
    assert!(robot.loaded, "the payload was handed over");
}

#[test]
fn a_robot_that_cannot_back_out_in_time_stays_halted_in_the_dock_under_the_steps_alarm() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.world.set_scenario("A1", Scenario::StallAt(4));
    let step = step(&spec, TransferDirection::Receive, 0);
    let mut work = robot.begin(&step, 0);
    let mut faulted = false;
    let mut now = 0;
    let result = loop {
        assert!(now < GIVE_UP_MS, "the handshake did not end");
        // Docked: the drive out never gets there.
        if robot.legs.len() == 1 && robot.path.is_none() {
            robot.path_cycles = u32::MAX;
        }
        if let Some(result) = robot.cycle(&mut work, now, &mut faulted) {
            break result;
        }
        now += CYCLE_MS;
    };

    let failure = result.unwrap_err();
    assert_eq!(failure.phase, TransferPhase::Before);
    assert_eq!(robot.stage_timeouts, [5, 5], "the step, then the drive out");
    assert!(robot.halted_in_dock);
    assert!(!robot.settled);
}

#[test]
fn a_run_names_its_steps_timeout_codes_by_what_it_does() {
    let [transfer, _, both] = seeded_bodies();
    for (spec, direction, run) in [
        (
            port(transfer, true),
            Some(TransferDirection::Receive),
            PioRun::Receive,
        ),
        (
            port(both, false),
            Some(TransferDirection::Deliver),
            PioRun::Deliver,
        ),
    ] {
        let mut dispatch = step(&spec, TransferDirection::Receive, 0);
        dispatch.direction = direction;
        let work = PortWork::start(
            &dispatch,
            CONTACT,
            &drawn_dock(),
            &DockingModel::default(),
            0,
        )
        .unwrap()
        .unwrap();
        assert_eq!(work.run_kind(), run);
    }
}

/// Between the attachment runtime's two stores of a publish its mode alone is a cycle
/// ahead: a lift read holding there would carry the height it had before it got
/// there, a false height failure. The work reads the mode and the height of one
/// publish. See ADR-108.
#[test]
fn the_work_reads_a_lifts_mode_and_height_from_one_publish() {
    use probe_runtime::attachment_runtime::{AttachmentEnds, SharedRuntimeMode, SharedSnapshot};
    use probe_runtime::teleop_interlock::AttachmentSnapshot;

    let (mode, snapshot) = (SharedRuntimeMode::new(), SharedSnapshot::default());
    let short = AttachmentSnapshot {
        lift_height_mm: Some(990),
        ..AttachmentSnapshot::default()
    };
    snapshot.set_with_mode(RuntimeMode::Active, short);
    mode.set(RuntimeMode::Holding);
    let ends = AttachmentEnds::detached(mode, snapshot);
    assert_eq!(ends.mode(), RuntimeMode::Holding, "the next publish begun");

    let (device, transfer, _) = super::transfer_reading(Some(&ends));
    assert_eq!(device, Some(RuntimeMode::Active));
    assert_eq!(transfer.and_then(|t| t.lift_height_mm), Some(990));
    assert_eq!(super::transfer_reading(None), (None, None, None));
}
