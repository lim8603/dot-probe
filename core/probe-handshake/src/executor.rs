//! The state machine that runs one handshake.
//!
//! [`Executor::step`] is called on every cycle with what the robot knows now and
//! returns what it should be doing: the PIO peer and lines, the drive and transfer
//! orders, and whether the payload is moving. It never blocks, reads no clock and
//! owns no device, so the robot server and a simulated robot drive it alike.
//!
//! # Where a handshake stands
//!
//! - **Before the transfer** a failure is not dangerous: the robot backs out to the
//!   contact node with its lines held, drops them, waits for the equipment to drop
//!   its own, and either starts again from step 1 (a retry) or reports the failure.
//!   Dropping the lines inside the equipment would re-arm a muted light curtain
//!   around the robot, which is why the way out comes first, from wherever the
//!   docking got to. Only a failure the docking caused is retried, and only while
//!   both load sensors still read as they started.
//! - **During the transfer** (either side's load sensor has left its starting
//!   state) a failure is an emergency: the executor reports a transfer fault for
//!   the safety path to latch and holds everything as it is for people to sort out.
//! - **After the transfer** the payload has arrived; a failure is reported, with
//!   the lines held while the robot is still docked.
//!
//! The executor stops nothing itself: it only says the payload is moving, and the
//! safety thread, which watches the PIO link at its own rate, stops the robot when
//! the link drops in that window. See ADR-085.

use probe_device::{PioLink, PioPeer, PioSample};

use crate::plan::{Plan, PlanError, StepAction};

/// Where the handshake stood when it failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// No payload has moved.
    Before,
    /// The payload is moving.
    During,
    /// The payload has arrived.
    After,
}

/// Why the handshake failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// A step timed out with nothing heard from the equipment: no link, or every
    /// line low.
    NoSignal,
    /// A step timed out while the equipment was talking but not as the step waits.
    EquipmentDelay,
    /// The robot docked outside its tolerance.
    PoseTolerance,
    /// The equipment raised its error signal.
    Interlock,
    /// The robot's own drive or transfer device failed.
    RobotAction,
    /// The equipment asked to move the payload the other way than the task.
    DirectionMismatch,
}

/// Where the payload is, as the sensors tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Payload {
    /// The robot's own load sensor reads loaded.
    Robot,
    /// The robot reads empty and the equipment reports its material.
    Equipment,
    /// The sensors cannot tell: no load sensor, no link, or the two disagree.
    Unknown,
}

/// A failed handshake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Failure {
    /// Where it stood.
    pub phase: Phase,
    /// The step it failed in, 0-based, a branch's steps numbered on from the shared.
    pub step: u16,
    /// The branch it had taken, if any.
    pub branch: Option<u16>,
    /// Why.
    pub cause: Cause,
    /// Retries already spent.
    pub retries_used: u8,
    /// Where the payload is.
    pub payload: Payload,
}

/// Where a drive order sends the robot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveTo {
    /// Into the docking pose.
    Dock,
    /// Back to the contact node.
    ContactNode,
}

/// What a transfer order asks of the transfer device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferCommand {
    /// Run until the robot's own load sensor reads its goal.
    Run,
    /// Stop now.
    Stop,
}

/// An order with the id its reports answer to. A new order gets a new id, so a
/// report about an earlier order is never taken for this one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Order<K> {
    /// Unique within one executor.
    pub id: u32,
    /// What is ordered.
    pub kind: K,
}

/// How a drive or transfer order failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionFailure {
    /// The robot docked outside its tolerance.
    PoseTolerance,
    /// The robot could not carry the order out.
    Blocked,
}

/// How far an order has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    /// Under way.
    Running,
    /// Carried out.
    Done,
    /// Given up.
    Failed(ActionFailure),
}

/// A report about the order with `id`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Report {
    /// The order this report is about.
    pub id: u32,
    /// How far it has got.
    pub progress: Progress,
}

/// What the robot knows on one cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Inputs {
    /// Monotonic time, in ms.
    pub now_ms: u64,
    /// The PIO module's latest sample, or `None` when it has fallen silent.
    pub pio: Option<PioSample>,
    /// The robot's own load sensor, or `None` when the robot has none.
    pub own_load: Option<bool>,
    /// The latest report about a drive order.
    pub drive: Option<Report>,
    /// The latest report about a transfer order.
    pub transfer: Option<Report>,
    /// The robot is in an emergency stop.
    pub emergency_stop: bool,
}

/// What the robot should be doing after one cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Outputs {
    /// The PIO peer to talk to.
    pub peer: Option<PioPeer>,
    /// The robot's lines, as wired.
    pub lines: u8,
    /// The drive order in force.
    pub drive: Option<Order<DriveTo>>,
    /// The transfer order in force.
    pub transfer: Option<Order<TransferCommand>>,
    /// The payload is moving: the safety thread stops the robot if the PIO link drops.
    pub transferring: bool,
    /// The step the handshake is in.
    pub step: Option<u16>,
    /// What the robot does in that step, for choosing the scanner's field set.
    pub action: Option<StepAction>,
}

/// Something that happened on a cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// A step began.
    StepEntered(u16),
    /// A failure before the transfer is being retried from step 1.
    Retrying {
        /// Retries spent, this one included.
        attempt: u8,
    },
    /// The payload was moving when the handshake failed: an emergency.
    TransferFault(Cause),
    /// The handshake is over.
    Finished(Result<(), Failure>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// Waiting for the PIO link, since the given time.
    Connect { since: u64 },
    /// In a step.
    Run {
        index: usize,
        entered: u64,
        /// Time the equipment held its pause, already over.
        paused_ms: u64,
        /// When the pause in progress began.
        pause_from: Option<u64>,
        /// The step's action has been ordered.
        acted: bool,
    },
    /// Driving back to the contact node with the lines held, after a failure before
    /// the transfer.
    Retreat {
        failure: Failure,
        retry: bool,
        since: u64,
    },
    /// At the contact node with the lines down, waiting for the equipment's.
    AllOff {
        failure: Failure,
        retry: bool,
        since: u64,
    },
    /// Failed where the lines must stay as they are; nothing changes until the
    /// executor is dropped.
    Halted,
    /// Over; the lines are down and the peer released.
    Finished,
}

/// How far the payload has got in the current attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Carry {
    /// The transfer device has not been told to run.
    Idle,
    /// The device runs; neither load sensor has left its starting state yet.
    Started,
    /// A load sensor has left its starting state: the payload is moving.
    Moving,
    /// The device has stopped with the robot's sensor at its goal.
    Arrived,
}

/// Runs one handshake. See the module documentation.
#[derive(Debug, Clone)]
pub struct Executor {
    plan: Plan,
    state: State,
    branch: Option<usize>,
    retries_used: u8,
    /// The robot may stand away from the contact node: a docking has been ordered
    /// and no drive back to the node has finished since. A docking that fails or
    /// stops partway still leaves the robot inside the equipment.
    away: bool,
    carry: Carry,
    peer: Option<PioPeer>,
    /// The robot's signals, as meanings.
    bits: u8,
    drive: Option<Order<DriveTo>>,
    transfer: Option<Order<TransferCommand>>,
    next_id: u32,
}

/// What one cycle saw of the equipment.
#[derive(Debug, Clone, Copy)]
struct Seen {
    /// The equipment's signals as meanings; `0` without a link.
    bits: u8,
    link_up: bool,
}

impl Executor {
    /// Starts a handshake at the contact node, at `now_ms`. The PIO module is told to
    /// pick its peer at once.
    ///
    /// # Errors
    /// [`PlanError`] when the plan's shape is refused.
    pub fn new(plan: Plan, now_ms: u64) -> Result<Self, PlanError> {
        plan.check()?;
        let peer = Some(plan.peer);
        Ok(Self {
            plan,
            state: State::Connect { since: now_ms },
            branch: None,
            retries_used: 0,
            away: false,
            carry: Carry::Idle,
            peer,
            bits: 0,
            drive: None,
            transfer: None,
            next_id: 1,
        })
    }

    /// Whether the handshake is over or halted for people.
    #[must_use]
    pub fn is_over(&self) -> bool {
        matches!(self.state, State::Finished | State::Halted)
    }

    /// Runs one cycle and pushes what happened to `events`.
    pub fn step(&mut self, inputs: &Inputs, events: &mut Vec<Event>) -> Outputs {
        let seen = self.see(inputs);
        self.watch_load(inputs, seen);
        match self.state {
            State::Connect { since } => self.connect(inputs, seen, since, events),
            State::Run { .. } => self.run(inputs, seen, events),
            State::Retreat {
                failure,
                retry,
                since,
            } => self.retreat(inputs, failure, retry, since, events),
            State::AllOff {
                failure,
                retry,
                since,
            } => self.all_off(inputs, seen, failure, retry, since, events),
            State::Halted | State::Finished => {}
        }
        self.outputs(inputs)
    }

    fn see(&self, inputs: &Inputs) -> Seen {
        match inputs.pio {
            Some(PioSample {
                inputs: lines,
                link: PioLink::Connected,
            }) => Seen {
                bits: self.plan.from_lines(lines),
                link_up: true,
            },
            _ => Seen {
                bits: 0,
                link_up: false,
            },
        }
    }

    /// Marks the payload moving once the transfer device has run and either load
    /// sensor has left its starting state. Before the device runs a sensor reading
    /// means nothing about this transfer; a sensor that cannot be read counts as moved.
    fn watch_load(&mut self, inputs: &Inputs, seen: Seen) {
        if self.carry != Carry::Started {
            return;
        }
        let direction = self.plan.direction;
        let own_moved = inputs
            .own_load
            .is_none_or(|loaded| loaded != direction.loaded_before());
        let material_moved = !seen.link_up
            || (seen.bits & self.plan.roles.material != 0) != direction.material_before();
        if own_moved || material_moved {
            self.carry = Carry::Moving;
        }
    }

    /// Whether both load sensors read as they did before the transfer: the robot's
    /// own and the equipment's material signal. A sensor that cannot be read does not,
    /// and a protocol whose signals give no material role leaves the equipment's
    /// unread.
    fn at_start(&self, inputs: &Inputs, seen: Seen) -> bool {
        let direction = self.plan.direction;
        inputs.own_load == Some(direction.loaded_before())
            && self.plan.roles.material != 0
            && seen.link_up
            && (seen.bits & self.plan.roles.material != 0) == direction.material_before()
    }

    fn phase(&self) -> Phase {
        match self.carry {
            Carry::Idle | Carry::Started => Phase::Before,
            Carry::Moving => Phase::During,
            Carry::Arrived => Phase::After,
        }
    }

    fn payload(&self, inputs: &Inputs, seen: Seen) -> Payload {
        match inputs.own_load {
            Some(true) => Payload::Robot,
            Some(false) if seen.link_up && seen.bits & self.plan.roles.material != 0 => {
                Payload::Equipment
            }
            _ => Payload::Unknown,
        }
    }

    fn order_drive(&mut self, to: DriveTo) {
        self.drive = Some(Order {
            id: self.next_id,
            kind: to,
        });
        self.next_id += 1;
    }

    fn order_transfer(&mut self, command: TransferCommand) {
        self.transfer = Some(Order {
            id: self.next_id,
            kind: command,
        });
        self.next_id += 1;
    }

    /// The latest report about the drive order in force.
    fn drive_progress(&self, inputs: &Inputs) -> Option<Progress> {
        let order = self.drive?;
        inputs
            .drive
            .filter(|r| r.id == order.id)
            .map(|r| r.progress)
    }

    /// The latest report about the transfer order in force.
    fn transfer_progress(&self, inputs: &Inputs) -> Option<Progress> {
        let order = self.transfer?;
        inputs
            .transfer
            .filter(|r| r.id == order.id)
            .map(|r| r.progress)
    }

    #[expect(
        clippy::expect_used,
        reason = "callers enter only an index below the plan's length with the branch chosen"
    )]
    fn enter(&mut self, index: usize, now: u64, events: &mut Vec<Event>) {
        let step = *self
            .plan
            .step(index, self.branch)
            .expect("entered steps exist");
        self.bits = step.outputs;
        self.state = State::Run {
            index,
            entered: now,
            paused_ms: 0,
            pause_from: None,
            acted: false,
        };
        events.push(Event::StepEntered(number(index)));
    }

    fn connect(&mut self, inputs: &Inputs, seen: Seen, since: u64, events: &mut Vec<Event>) {
        if seen.link_up {
            self.enter(0, inputs.now_ms, events);
        } else if inputs.now_ms >= since.saturating_add(self.plan.steps[0].timeout_ms) {
            let failure = self.failure(inputs, seen, 0, Cause::NoSignal);
            self.finish(Err(failure), events);
        }
    }

    #[allow(
        clippy::too_many_lines,
        reason = "one step's rules read best in one place"
    )]
    #[expect(
        clippy::expect_used,
        reason = "the run state holds only an index that `enter` found in the plan"
    )]
    fn run(&mut self, inputs: &Inputs, seen: Seen, events: &mut Vec<Event>) {
        let State::Run {
            index,
            entered,
            mut paused_ms,
            mut pause_from,
            mut acted,
        } = self.state
        else {
            return;
        };
        let now = inputs.now_ms;
        let step = *self
            .plan
            .step(index, self.branch)
            .expect("the step in progress exists");

        if seen.link_up && seen.bits & self.plan.roles.error != 0 {
            return self.fail(inputs, seen, index, Cause::Interlock, events);
        }
        if let Some(Progress::Failed(_)) = self.transfer_progress(inputs) {
            return self.fail(inputs, seen, index, Cause::RobotAction, events);
        }

        // The equipment's pause stops the step's clock.
        if seen.link_up && seen.bits & self.plan.roles.pause != 0 {
            pause_from.get_or_insert(now);
        } else if let Some(from) = pause_from.take() {
            paused_ms += now.saturating_sub(from);
        }
        let paused_now = paused_ms + pause_from.map_or(0, |from| now.saturating_sub(from));
        if now >= entered + step.timeout_ms + paused_now {
            let cause = if seen.link_up && seen.bits != 0 {
                Cause::EquipmentDelay
            } else {
                Cause::NoSignal
            };
            return self.fail(inputs, seen, index, cause, events);
        }

        // The equipment may answer a step's outputs before the robot looks again: its
        // bits then already match the next step, which counts as this one's answer.
        // Waiting for this step's own match would wait for a moment that has passed.
        // Where the shared steps end the next step is a branch's first, so the answer
        // is the one that picks a branch.
        let at_fork = index + 1 == self.plan.steps.len() && !self.plan.branches.is_empty();
        let mut fork = None;
        let answered = if at_fork {
            fork = self.plan.pick_branch(seen.bits, step.matches(seen.bits));
            fork.is_some()
        } else {
            step.matches(seen.bits)
                || self
                    .plan
                    .step(index + 1, self.branch)
                    .is_some_and(|next| next.matches(seen.bits))
        };
        let mut ready = seen.link_up && answered;
        if let Some(picked) = fork
            && seen.link_up
            && self.plan.branches[picked].opposite
        {
            self.branch = fork;
            return self.fail(inputs, seen, index, Cause::DirectionMismatch, events);
        }
        match step.action {
            Some(action @ (StepAction::Dock | StepAction::Undock)) => {
                if acted {
                    match self.drive_progress(inputs) {
                        Some(Progress::Done) => {
                            if action == StepAction::Undock {
                                self.away = false;
                            }
                        }
                        Some(Progress::Failed(ActionFailure::PoseTolerance)) => {
                            return self.fail(inputs, seen, index, Cause::PoseTolerance, events);
                        }
                        Some(Progress::Failed(ActionFailure::Blocked)) => {
                            return self.fail(inputs, seen, index, Cause::RobotAction, events);
                        }
                        Some(Progress::Running) | None => ready = false,
                    }
                } else {
                    if ready {
                        if action == StepAction::Dock {
                            self.away = true;
                            self.order_drive(DriveTo::Dock);
                        } else {
                            self.order_drive(DriveTo::ContactNode);
                        }
                        acted = true;
                    }
                    ready = false;
                }
            }
            Some(StepAction::Transfer) => {
                if ready && !acted {
                    self.order_transfer(TransferCommand::Run);
                    self.carry = Carry::Started;
                    acted = true;
                }
            }
            Some(StepAction::TransferDone) | None => {}
        }

        self.state = State::Run {
            index,
            entered,
            paused_ms,
            pause_from,
            acted,
        };
        if !ready {
            return;
        }

        let next = index + 1;
        if at_fork {
            self.branch = fork;
        }
        if next >= self.plan.len(self.branch) {
            return self.finish(Ok(()), events);
        }
        let gated = self
            .plan
            .step(next, self.branch)
            .is_some_and(|s| s.action == Some(StepAction::TransferDone));
        if gated {
            let goal = !self.plan.direction.loaded_before();
            let device_done = self.transfer_progress(inputs) == Some(Progress::Done);
            if device_done && inputs.own_load == Some(goal) {
                self.carry = Carry::Arrived;
            } else {
                return;
            }
        }
        self.enter(next, now, events);
    }

    fn failure(&self, inputs: &Inputs, seen: Seen, index: usize, cause: Cause) -> Failure {
        Failure {
            phase: self.phase(),
            step: number(index),
            branch: self.branch.map(number),
            cause,
            retries_used: self.retries_used,
            payload: self.payload(inputs, seen),
        }
    }

    /// Fails the step at `index`.
    fn fail(
        &mut self,
        inputs: &Inputs,
        seen: Seen,
        index: usize,
        cause: Cause,
        events: &mut Vec<Event>,
    ) {
        let failure = self.failure(inputs, seen, index, cause);
        if matches!(self.carry, Carry::Started | Carry::Moving) {
            self.order_transfer(TransferCommand::Stop);
        }
        match failure.phase {
            Phase::During => {
                events.push(Event::TransferFault(cause));
                self.state = State::Halted;
                events.push(Event::Finished(Err(failure)));
            }
            Phase::After if self.away => {
                self.state = State::Halted;
                events.push(Event::Finished(Err(failure)));
            }
            Phase::After => self.finish(Err(failure), events),
            Phase::Before => {
                let past_docking = self.plan.dock_index(self.branch).is_some_and(|d| index > d);
                let entry_related = match cause {
                    Cause::PoseTolerance => true,
                    Cause::NoSignal | Cause::EquipmentDelay => past_docking,
                    Cause::Interlock | Cause::RobotAction | Cause::DirectionMismatch => false,
                };
                let retry = entry_related
                    && self.at_start(inputs, seen)
                    && self.retries_used < self.plan.retries;
                if self.away {
                    self.order_drive(DriveTo::ContactNode);
                }
                self.state = State::Retreat {
                    failure,
                    retry,
                    since: inputs.now_ms,
                };
            }
        }
    }

    fn retreat(
        &mut self,
        inputs: &Inputs,
        failure: Failure,
        retry: bool,
        since: u64,
        events: &mut Vec<Event>,
    ) {
        if self.away {
            match self.drive_progress(inputs) {
                Some(Progress::Done) => self.away = false,
                Some(Progress::Failed(_)) => {
                    self.state = State::Halted;
                    events.push(Event::Finished(Err(failure)));
                    return;
                }
                Some(Progress::Running) | None => {
                    if inputs.now_ms
                        >= since.saturating_add(self.plan.retreat_timeout_ms(self.branch))
                    {
                        self.state = State::Halted;
                        events.push(Event::Finished(Err(failure)));
                    }
                    return;
                }
            }
        }
        self.bits = 0;
        self.state = State::AllOff {
            failure,
            retry,
            since: inputs.now_ms,
        };
    }

    fn all_off(
        &mut self,
        inputs: &Inputs,
        seen: Seen,
        failure: Failure,
        retry: bool,
        since: u64,
        events: &mut Vec<Event>,
    ) {
        let first = self.plan.steps[0];
        if seen.link_up && first.matches(seen.bits) {
            // The payload may have moved while the robot backed out.
            if retry && self.at_start(inputs, seen) {
                self.retries_used += 1;
                self.branch = None;
                self.carry = Carry::Idle;
                events.push(Event::Retrying {
                    attempt: self.retries_used,
                });
                let restart = 1.min(self.plan.steps.len() - 1);
                self.enter(restart, inputs.now_ms, events);
            } else {
                self.finish(Err(failure), events);
            }
        } else if inputs.now_ms >= since.saturating_add(first.timeout_ms) {
            self.finish(Err(failure), events);
        }
    }

    /// Ends the handshake with the lines down and the peer released.
    fn finish(&mut self, result: Result<(), Failure>, events: &mut Vec<Event>) {
        self.bits = 0;
        self.peer = None;
        self.state = State::Finished;
        events.push(Event::Finished(result));
    }

    fn outputs(&self, inputs: &Inputs) -> Outputs {
        let mut bits = self.bits;
        if inputs.emergency_stop && self.peer.is_some() {
            bits |= self.plan.roles.robot_error;
        }
        let (step, action) = match self.state {
            State::Run { index, .. } => (
                Some(number(index)),
                self.plan.step(index, self.branch).and_then(|s| s.action),
            ),
            _ => (None, None),
        };
        Outputs {
            peer: self.peer,
            lines: if self.peer.is_some() {
                self.plan.to_lines(bits)
            } else {
                0
            },
            drive: self.drive,
            transfer: self.transfer,
            transferring: self.carry == Carry::Moving && self.state != State::Finished,
            step,
            action,
        }
    }
}

/// A step index as reports carry it; a checked plan keeps it in range.
fn number(index: usize) -> u16 {
    u16::try_from(index).unwrap_or(u16::MAX)
}
