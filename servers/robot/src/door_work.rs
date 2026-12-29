//! The robot's pass through a door on its route: the door's protocol run by the
//! handshake executor against the robot's own PIO module, and the drive through.
//!
//! [`DoorWork`] is the whole decision, one cycle at a time and with no I/O, as
//! [`crate::port_work::PortWork`] is at a dock. [`run`] carries it out against a
//! running robot process every [`CYCLE_MS`].
//!
//! # What the executor's orders become
//!
//! - **Drive through** sends the route from the node before the door to the node
//!   past it, as the dispatch drew it. The pass is done once the runtime reports
//!   that path completed.
//! - **A door shown not open** while the robot drives through raises
//!   `DOOR_NOT_OPEN_ON_PASS`, whose grade pauses the robot where it stands; its
//!   lines stay up, and it goes on once the door shows itself open again.
//! - **An emergency stop** drops the robot's path, as every stop does. Inside the
//!   door the pass waits for it: once a person has reset the robot and it is
//!   automatic again, it drives on along the leg it stood on, its lines up all
//!   along. The pass stage's time runs meanwhile, so a stop that outlasts it halts
//!   the pass. A path the runtime gives up on itself, a leg it cannot drive or a
//!   stray from it, fails the pass at once, and so does a stop on a task the robot
//!   has left: no one wants it through the door any more.
//! - **Off automatic** the robot stands on the path it drives and goes on once it is
//!   back; a path not sent yet waits, and one the runtime refused as the switch turned is
//!   sent again. The pass stage's time stands still meanwhile, and in the door the lines
//!   stay up.
//! - **Alarms**: a stage that outlasts its time raises its `PIO_TIMEOUT_DOOR_NN`; a
//!   run that ends in front of the door or past it, its lines down, settles them;
//!   one that halts inside raises `PIO_HALTED_IN_DOOR`, and its lines stay up until
//!   a person has reset the robot.
//!
//! See ADR-102.

use std::sync::atomic::{AtomicBool, Ordering};

use probe_device::PioSample;
use probe_fleet_interface::equipment::{DoorFailure, DoorPass};
use probe_handshake::{
    ActionFailure, DriveTo, Event, Executor, Inputs, Mode, Plan, Progress, Report, dispatch,
};
use probe_robot::RobotFaultState;
use probe_robot::alarm::PioRun;
use probe_robot::runtime::RuntimeEvent;
use probe_robot::types::Waypoint;
use probe_runtime::ControlSender;
use probe_runtime::control_thread::{ControlCommand, DutySample};
use probe_runtime::pio_binding::{PioCommand, PioHandle, PioHeard};
use probe_runtime::safety_thread::WorkFault;
use tokio::sync::{broadcast, watch};
use uuid::Uuid;

use crate::port_work::{DRIVE_TAKE_UP_MS, PIO_SILENT_MS, mode_of};

/// How often the executor runs, in ms.
pub const CYCLE_MS: u64 = 20;

/// How long after the event of an emergency stop the robot's fault may take to show it,
/// in ms: the two reach the door's work apart, a cycle of the bridge between them.
const STOP_SHOWS_MS: u64 = 100;

/// What the robot senses on one cycle.
#[derive(Debug, Clone, Copy)]
pub struct DoorSensed<'a> {
    /// Monotonic time, in ms.
    pub now_ms: u64,
    /// What the PIO module last heard.
    pub pio: PioHeard,
    /// What the robot's runtime is doing.
    pub duty: DutySample,
    /// Paths the runtime reported completed since the last cycle.
    pub completed: &'a [Uuid],
    /// Paths the runtime refused, or gave up on at a leg, since the last cycle.
    pub dropped: &'a [Uuid],
    /// Paths the runtime let go for a stop since the last cycle, with the stop.
    pub stopped: &'a [(Uuid, RobotFaultState)],
    /// The robot is no longer on the task the pass belongs to.
    pub left: bool,
    /// Where the robot stands before its pass.
    pub stands: Stands,
}

/// Where a robot that waits for a door stands: a person may have moved it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stands {
    /// Where it waits.
    InFront,
    /// Where it may have the door shut on it ([`in_the_way`]).
    InTheWay,
    /// Clear of the door, and not where it waits.
    Elsewhere,
}

/// How far from the way through a door a robot's centre stands clear of it, m: more than
/// the largest robot reaches from its centre.
const CLEAR_OF_WAY_M: f64 = 2.0;

/// Whether a robot at `at` may stand in a door it waits for at `from` and passes along
/// `through`: past where it waits by more than `within`, short of the node past the door,
/// and near the way between. Where on that way the door is nobody tells the robot.
#[must_use]
pub fn in_the_way(at: (f64, f64), from: (f64, f64), within: f64, through: &[Waypoint]) -> bool {
    // The nearest point of the way: how far it is, and how far along.
    let (mut nearest, mut along) = (f64::INFINITY, 0.0);
    let (mut start, mut done) = (from, 0.0);
    for end in through.iter().map(|waypoint| (waypoint.x, waypoint.y)) {
        let (dx, dy) = (end.0 - start.0, end.1 - start.1);
        let length = dx.hypot(dy);
        if length > 0.0 {
            let ahead = ((at.0 - start.0) * dx + (at.1 - start.1) * dy) / length;
            let ahead = ahead.clamp(0.0, length);
            let point = (start.0 + dx * ahead / length, start.1 + dy * ahead / length);
            let distance = (at.0 - point.0).hypot(at.1 - point.1);
            if distance < nearest {
                (nearest, along) = (distance, done + ahead);
            }
        }
        done += length;
        start = end;
    }
    nearest <= CLEAR_OF_WAY_M && along > within && along < done
}

/// What the robot should do after one cycle.
#[derive(Debug, Clone, PartialEq, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is a separate word to a separate part of the robot"
)]
pub struct DoorCommands {
    /// The peer and lines for the PIO module.
    pub pio: PioCommand,
    /// A path to start.
    pub navigate: Option<(Uuid, Vec<Waypoint>)>,
    /// Stop the path the pass gave up on. Sent ahead of
    /// [`navigate`](Self::navigate), so it never stops this cycle's new path.
    pub cancel_navigation: bool,
    /// A stage outlasted its time: raise its timeout alarm, by its number.
    pub stage_timeout: Option<u16>,
    /// The run ended in front of the door or past it with its lines down after a
    /// stage timed out: settle those alarms.
    pub settle_timeouts: bool,
    /// The door shows itself not open while the robot drives through it.
    pub door_not_open: bool,
    /// The run failed with the robot inside the door: raise `PIO_HALTED_IN_DOOR`.
    pub halted_in_door: bool,
    /// The run is over: done, or failed as the Fleet reads it.
    pub finished: Option<Result<(), DoorFailure>>,
}

/// The drive through the door.
#[derive(Debug, Clone)]
struct Pass {
    /// The executor's order it carries out.
    order: u32,
    /// The path the runtime knows it by now: a new one each time it is sent again.
    path: Uuid,
    /// When `path` was sent, in ms.
    since: u64,
    /// How far the runtime has taken `path` up.
    take_up: TakeUp,
    /// The waypoint of the route through the door the robot last drove toward.
    leg: usize,
    /// An emergency stop dropped the path, or the runtime refused it for the switch,
    /// turned while it waited in the command queue; it is sent again once the robot may
    /// drive.
    stopped: bool,
    /// Until when, in ms, a fault that reads clear does not mean the stop was reset: the
    /// runtime's event of the stop may be read before its fault shows it.
    stop_shows_by: u64,
    /// A stop took the path, and the fault has yet to show it: a path sent again is
    /// refused for that stop, however late the fault comes.
    stop_unseen: bool,
    progress: Progress,
    /// The runtime may still hold the path: stop it if the pass gives up on it.
    may_run: bool,
}

/// How far the runtime has taken a pass's path up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TakeUp {
    /// Sent, not taken up yet.
    Sent,
    /// Not taken up within [`DRIVE_TAKE_UP_MS`], which is logged; still waited for.
    LateTold,
    /// Taken up.
    TakenUp,
}

/// One pass through a door. See the module documentation.
#[derive(Debug)]
pub struct DoorWork {
    executor: Executor,
    equipment_id: String,
    /// The route through the door, from the node before it to the node past it.
    through: Vec<Waypoint>,
    /// The runtime's id for the first drive through, until it is sent.
    first_path: Option<Uuid>,
    pass: Option<Pass>,
    /// The module's read count and when it last moved, in ms.
    reads: (u64, u64),
    events: Vec<Event>,
    timed_out: bool,
    /// See [`Self::turned_back`].
    turned_back: bool,
    /// The fleet wants the pass called off.
    called_off: bool,
}

impl DoorWork {
    /// Starts passing `door` at `now_ms`, driving `through` from the node before
    /// it to the node past it, the first time by the runtime's id `path`.
    ///
    /// # Errors
    /// Why the door's protocol cannot run; nothing has moved then.
    pub fn start(
        door: &DoorPass,
        through: Vec<Waypoint>,
        path: Uuid,
        now_ms: u64,
    ) -> Result<Self, String> {
        let plan: Plan = dispatch::door_plan(door)
            .map_err(|e| format!("doors: `{}`: {e}", door.equipment_id))?;
        let executor = Executor::new(plan, now_ms)
            .map_err(|e| format!("doors: `{}`: {e}", door.equipment_id))?;
        Ok(Self {
            executor,
            equipment_id: door.equipment_id.clone(),
            through,
            first_path: Some(path),
            pass: None,
            reads: (0, now_ms),
            events: Vec::new(),
            timed_out: false,
            turned_back: false,
            called_off: false,
        })
    }

    /// Calls the pass off: see [`Executor::call_off_door`].
    pub fn call_off(&mut self) {
        self.called_off = true;
    }

    /// Whether the run was called off as a person moved the robot from in front of
    /// the door: ended as done, it has passed nothing, and the door is to be passed
    /// anew once the robot stands there again.
    #[must_use]
    pub fn turned_back(&self) -> bool {
        self.turned_back
    }

    /// Runs one cycle on what the robot senses.
    ///
    /// Policy TP-20.
    pub fn cycle(&mut self, sensed: &DoorSensed<'_>) -> DoorCommands {
        let now = sensed.now_ms;
        let mut commands = DoorCommands::default();
        // Sent through from where a person left it, the robot would cross the floor
        // to the door on no way the fleet gave it.
        let moved = self.pass.is_none()
            && sensed.stands != Stands::InFront
            && mode_of(&sensed.duty) == Mode::Automatic;
        // A task the robot left before its pass, to an emergency stop, is no longer
        // its own to drive: the run is called off before the door can let it in,
        // so a reset and a door opening after it send the robot nowhere.
        let left = sensed.left && self.pass.is_none();
        if self.called_off || left || moved {
            // Called off, the door is asked shut: not on a robot that stands in it.
            if self.pass.is_none() && sensed.stands == Stands::InTheWay {
                self.executor.halt_in_door();
            } else {
                self.executor.call_off_door();
                self.turned_back |= moved;
            }
        }
        self.watch_pass(sensed, &mut commands);
        let inputs = Inputs {
            now_ms: now,
            pio: self.pio(sensed.pio, now),
            pio_current: !sensed.pio.stale,
            pio_read: sensed.pio.reads,
            own_load: None,
            drive: self.pass.as_ref().map(|p| Report {
                id: p.order,
                progress: p.progress,
            }),
            transfer: None,
            device_at_goal: true,
            docked: true,
            full_stop: !sensed.duty.fault.is_clear(),
            mode: mode_of(&sensed.duty),
            charge_contactor: None,
        };
        self.events.clear();
        let out = self.executor.step(&inputs, &mut self.events);
        commands.pio = PioCommand {
            peer: out.peer,
            lines: out.lines,
        };
        commands.door_not_open = out.door_shut;
        match out.drive {
            Some(order) if self.pass.as_ref().is_none_or(|p| p.order != order.id) => {
                if order.kind == DriveTo::Pass {
                    let path = self.first_path.take().unwrap_or_else(Uuid::new_v4);
                    commands.navigate = Some((path, self.through.clone()));
                    self.pass = Some(Pass {
                        order: order.id,
                        path,
                        since: now,
                        take_up: TakeUp::Sent,
                        leg: 0,
                        stopped: false,
                        stop_shows_by: 0,
                        stop_unseen: false,
                        progress: Progress::Running,
                        may_run: true,
                    });
                }
            }
            Some(_) => {}
            // The executor withdrew the drive through: the robot stays where it is.
            None => {
                if let Some(pass) = self.pass.as_mut() {
                    commands.cancel_navigation |= std::mem::take(&mut pass.may_run);
                }
            }
        }
        for event in &self.events {
            match event {
                Event::TimedOut(stage) => {
                    self.timed_out = true;
                    commands.stage_timeout = Some(*stage);
                }
                // The lines are down in front of the door before a retry.
                Event::Retrying { .. } => commands.settle_timeouts = self.timed_out,
                Event::Finished(result) => {
                    let halted = self.executor.is_over()
                        && result.is_err_and(|f| f.phase == probe_handshake::Phase::During);
                    commands.halted_in_door = halted;
                    commands.settle_timeouts = self.timed_out && !halted;
                    commands.finished =
                        Some(result.map_err(|f| dispatch::door_report(&f, &self.equipment_id)));
                }
                Event::StepEntered(_)
                | Event::TransferFault(_)
                | Event::PayloadAstray
                | Event::DeviceAstray => {}
            }
        }
        commands
    }

    /// Follows the drive through: done once the runtime completes it, failed once it
    /// refuses or gives the path up, waiting while an emergency stop or its operating
    /// switch holds the robot, and sent again along the leg the robot stands on once it
    /// may drive.
    fn watch_pass(&mut self, sensed: &DoorSensed<'_>, commands: &mut DoorCommands) {
        let now = sensed.now_ms;
        let through = &self.through;
        let Some(pass) = self
            .pass
            .as_mut()
            .filter(|p| p.progress == Progress::Running)
        else {
            return;
        };
        let duty = &sensed.duty;
        if sensed.dropped.contains(&pass.path) {
            let for_the_stop = pass.take_up != TakeUp::TakenUp && pass.stop_unseen;
            if !for_the_stop && (pass.take_up == TakeUp::TakenUp || duty.mode.is_automatic()) {
                pass.progress = Progress::Failed(ActionFailure::Blocked);
                pass.may_run = false;
                return;
            }
            pass.stopped = true;
            pass.stop_shows_by = now + STOP_SHOWS_MS;
        }
        if sensed.completed.contains(&pass.path) {
            pass.progress = Progress::Done;
            pass.may_run = false;
            return;
        }
        // Taken up and let go again, though it may never have been seen in the
        // runtime.
        if let Some((_, stop)) = sensed.stopped.iter().find(|(path, _)| *path == pass.path) {
            pass.take_up = TakeUp::TakenUp;
            if *stop == RobotFaultState::EmergencyStop {
                pass.stopped = true;
                pass.stop_shows_by = now + STOP_SHOWS_MS;
                pass.stop_unseen = true;
            }
        }
        if duty.task == Some(pass.path) {
            pass.take_up = TakeUp::TakenUp;
            if let Some((_, leg)) = duty.path.filter(|&(id, _)| id == pass.path) {
                pass.leg = pass.leg.max(leg);
            }
            // A person moved the robot off its way through the door: no route the
            // fleet gives starts in one, and the door is held open until a person has
            // seen to it.
            if duty.awaits_route {
                pass.progress = Progress::Failed(ActionFailure::Blocked);
            }
            return;
        }
        let stopped = duty.fault == RobotFaultState::EmergencyStop;
        pass.stop_unseen &= !stopped;
        if pass.stopped || (pass.take_up == TakeUp::TakenUp && stopped) {
            pass.stopped = true;
            pass.may_run = false;
            if sensed.left {
                pass.progress = Progress::Failed(ActionFailure::Blocked);
            } else if !stopped && now >= pass.stop_shows_by && mode_of(duty) == Mode::Automatic {
                let path = Uuid::new_v4();
                commands.navigate = Some((path, rest_of(through, pass.leg)));
                *pass = Pass {
                    path,
                    since: now,
                    take_up: TakeUp::Sent,
                    stopped: false,
                    may_run: true,
                    ..pass.clone()
                };
            }
            return;
        }
        if pass.take_up == TakeUp::TakenUp {
            // Dropped without completing.
            pass.progress = Progress::Failed(ActionFailure::Blocked);
            pass.may_run = false;
        } else if pass.take_up == TakeUp::Sent && now.saturating_sub(pass.since) >= DRIVE_TAKE_UP_MS
        {
            pass.take_up = TakeUp::LateTold;
            tracing::warn!(
                "door pass: path {} not taken up by the runtime within {DRIVE_TAKE_UP_MS} ms, \
                 still waiting",
                pass.path
            );
        }
    }

    /// The path the runtime could not take up: the pass fails as the robot's own.
    pub fn drive_refused(&mut self) {
        if let Some(pass) = self.pass.as_mut() {
            pass.progress = Progress::Failed(ActionFailure::Blocked);
            pass.may_run = false;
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
}

/// The route through the door from the leg toward waypoint `leg` on: that leg
/// driven on from where the robot stands on it, as a path that starts on its
/// link is.
fn rest_of(through: &[Waypoint], leg: usize) -> Vec<Waypoint> {
    let leg = leg.min(through.len().saturating_sub(1));
    let mut rest = through[leg..].to_vec();
    if leg > 0
        && let Some(first) = rest.first_mut()
    {
        let from = &through[leg - 1];
        *first = crate::fleet_link::joined(first, (from.x, from.y));
    }
    rest
}

/// The robot process's ends that a door pass drives.
pub struct DoorRobot<'a> {
    /// Paths, and the alarms the pass raises.
    pub control: ControlSender,
    /// What the robot's runtime is doing.
    pub duty: &'a watch::Receiver<DutySample>,
    /// The runtime's events, subscribed before the pass begins.
    pub events: broadcast::Receiver<RuntimeEvent>,
    /// The PIO module.
    pub pio: &'a mut PioHandle,
    /// Set by the fleet's cancel to call the pass off.
    pub call_off: &'a AtomicBool,
    /// Whether the robot is still on the task the pass belongs to.
    pub on_task: &'a (dyn Fn() -> bool + Send + Sync),
    /// Where the robot stands, before its pass.
    pub stands: &'a (dyn Fn() -> Stands + Send + Sync),
}

/// How a pass ended, and whether it was called off for a robot a person moved from in
/// front of the door ([`DoorWork::turned_back`]).
#[derive(Debug)]
pub struct Passed {
    pub result: Result<(), DoorFailure>,
    pub turned_back: bool,
}

/// Takes the runtime's events since the last cycle: the paths completed, those
/// refused or given up on, and those let go for a stop.
fn drain_paths(
    events: &mut broadcast::Receiver<RuntimeEvent>,
    completed: &mut Vec<Uuid>,
    dropped: &mut Vec<Uuid>,
    stopped: &mut Vec<(Uuid, RobotFaultState)>,
) {
    completed.clear();
    dropped.clear();
    stopped.clear();
    loop {
        match events.try_recv() {
            Ok(RuntimeEvent::NavigationCompleted { task_id }) => completed.push(task_id),
            Ok(
                RuntimeEvent::NavigationRefused { task_id }
                | RuntimeEvent::NavigationFailed { task_id, .. },
            ) => dropped.push(task_id),
            Ok(RuntimeEvent::NavigationDropped { task_id, stop }) => stopped.push((task_id, stop)),
            Ok(_) | Err(broadcast::error::TryRecvError::Lagged(_)) => {}
            Err(_) => break,
        }
    }
}

/// Tells the safety loop what alarms the pass raises or settles this cycle, after
/// the PIO lines went out: a settling counts on the lines being down.
fn report_alarms(control: &ControlSender, commands: &DoorCommands) {
    if let Some(stage) = commands.stage_timeout {
        control.report_stage_timeout(PioRun::Door, usize::from(stage));
    }
    control.set_door_not_open(commands.door_not_open);
    if commands.settle_timeouts {
        control.settle_at_entry_node();
    }
    if commands.halted_in_door {
        control.report_work_fault(WorkFault::HaltedInDoor);
    }
}

/// Passes `door` on `robot`, from where the robot stands now on the node before it,
/// driving `through` to the node past it, the first time by the runtime's id `path`.
/// Returns how the run ended.
///
/// A run that halts inside the door returns with the PIO lines as the last cycle
/// left them, up, so the door stays open over the robot; whoever holds the module
/// drops them once a person has reset the robot.
///
/// # Errors
/// Why the door's protocol cannot run; nothing has moved then.
pub async fn run(
    mut robot: DoorRobot<'_>,
    door: &DoorPass,
    through: Vec<Waypoint>,
    path: Uuid,
) -> Result<Passed, String> {
    let started = tokio::time::Instant::now();
    let now_ms = || u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let mut work = DoorWork::start(door, through, path, now_ms())?;
    let mut completed = Vec::new();
    let mut dropped = Vec::new();
    let mut stopped = Vec::new();
    let mut called_off = false;
    let mut ticker = tokio::time::interval(std::time::Duration::from_millis(CYCLE_MS));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        ticker.tick().await;
        if !called_off && robot.call_off.load(Ordering::Acquire) {
            called_off = true;
            work.call_off();
        }
        drain_paths(
            &mut robot.events,
            &mut completed,
            &mut dropped,
            &mut stopped,
        );
        // Copied apart from the task check: a borrow held while that takes the link
        // waits on whoever holds the link to read the duty, and once the runtime is
        // waiting to write it, neither read goes ahead.
        let duty = *robot.duty.borrow();
        let left = !(robot.on_task)();
        let sensed = DoorSensed {
            now_ms: now_ms(),
            pio: robot.pio.heard(),
            duty,
            completed: &completed,
            dropped: &dropped,
            stopped: &stopped,
            left,
            stands: (robot.stands)(),
        };
        let commands = work.cycle(&sensed);
        robot.pio.command(commands.pio);
        report_alarms(&robot.control, &commands);
        if commands.cancel_navigation {
            let _ = robot.control.send(ControlCommand::CancelTask).await;
        }
        if let Some((task_id, waypoints)) = commands.navigate.clone()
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
        if let Some(result) = commands.finished {
            robot.control.set_door_not_open(false);
            return Ok(Passed {
                result,
                turned_back: work.turned_back(),
            });
        }
    }
}

#[cfg(test)]
mod tests;
