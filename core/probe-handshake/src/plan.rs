//! The plan a handshake runs: a resolved protocol turned into bit masks once, when
//! the task starts.
//!
//! Signal names, behaviour classes and per-port timeout overrides are gone by the
//! time a [`Plan`] exists. What is left is what the executor compares on every
//! cycle: which equipment bits must be on, which must be off, which bits the robot
//! raises, and how long each step may take. Bits here are **meanings** (bit set =
//! signal asserted); an active-low protocol is inverted at the line, by
//! [`Plan::to_lines`] and [`Plan::from_lines`]. See ADR-085.

use probe_device::PioPeer;

/// Which way the payload moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// The equipment hands the payload to the robot (a pick).
    Receive,
    /// The robot hands the payload to the equipment (a drop).
    Deliver,
}

impl Direction {
    /// Whether the robot's own load sensor reads loaded before the transfer.
    #[must_use]
    pub const fn loaded_before(self) -> bool {
        matches!(self, Self::Deliver)
    }

    /// Whether the equipment's material signal is on before the transfer.
    #[must_use]
    pub const fn material_before(self) -> bool {
        matches!(self, Self::Receive)
    }
}

/// What the robot does in a step besides raising its signals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepAction {
    /// Drive the entry link into the contact node; the step ends once the robot
    /// stands there within its tolerance. See ADR-094.
    Dock,
    /// Start the transfer device. The step does not wait for it: the device runs on
    /// and stops itself once the robot's own load sensor reads its goal.
    Transfer,
    /// Before this step raises its signals, the transfer device must have stopped
    /// with the robot's own load sensor at its goal.
    TransferDone,
    /// Before this step raises its signals, the equipment must show what the step
    /// waits for (the charger's contacts touch the robot) and the robot's charge
    /// contactor must then read closed: power is asked for only into a closed
    /// circuit.
    ChargeConnect,
    /// Before this step raises its signals, the charger's output must be off and the
    /// charge contactor must then read open, so it never breaks a live current.
    ChargeDisconnect,
    /// Drive the link back out of the contact node to the entry node.
    Undock,
    /// Drive through a door, from the node before it to the node past it; the
    /// step ends once the robot stands past it. The robot's lines stay up all the
    /// way through, whatever stops it.
    Pass,
}

/// One step of the handshake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    /// Equipment bits that must be on.
    pub must_on: u8,
    /// Equipment bits that must be off. Bits in neither mask are not looked at.
    pub must_off: u8,
    /// The robot's bits for this step.
    pub outputs: u8,
    /// How long the step may take, in ms, the port's override already applied.
    pub timeout_ms: u64,
    /// What the robot does in the step, if anything.
    pub action: Option<StepAction>,
}

impl Step {
    /// Whether the equipment's `inputs` are what this step waits for.
    #[must_use]
    pub const fn matches(&self, inputs: u8) -> bool {
        inputs & (self.must_on | self.must_off) == self.must_on
    }
}

/// A fork after the shared steps: the equipment's answer picks it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Branch {
    /// Equipment bits that, all on, pick this branch.
    pub when: u8,
    /// The branch's steps, numbered on from the shared ones.
    pub steps: Vec<Step>,
    /// The branch moves the payload the other way than this run. It still takes
    /// part in picking, so the equipment's answer is read the same way, but the
    /// equipment picking it fails the handshake at once: the order and the
    /// equipment disagree, and waiting would not change that.
    pub opposite: bool,
}

/// The equipment bits and the robot bit the executor needs to know by role, since
/// their names are the protocol author's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Roles {
    /// The equipment's material signal.
    pub material: u8,
    /// The equipment's pause signal: while on, the step's time stands still.
    pub pause: u8,
    /// The equipment's error signal: the handshake fails at once.
    pub error: u8,
    /// The robot's error signal, raised while the robot is stopped until a person
    /// clears it, and once people take it over with a payload changing hands.
    pub robot_error: u8,
    /// The charger's output signal: on while it delivers power.
    pub charging: u8,
    /// The robot's state-mirror signals. They tell the equipment the robot stands
    /// docked, so they stay off while it drives in or out.
    pub robot_mirror: u8,
    /// The door's signal that it stands open.
    pub door_open: u8,
    /// The door's signal that it stands closed.
    pub door_closed: u8,
}

/// Why a plan was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum PlanError {
    /// The plan has no steps.
    #[error("a handshake needs at least one step")]
    NoSteps,
    /// A branch has no bit that picks it.
    #[error("branch {0} has no signal that picks it")]
    UnpickableBranch(usize),
    /// The step index used by failure reports does not fit.
    #[error("a handshake holds at most {} steps", u16::MAX)]
    TooManySteps,
    /// Every branch goes the other way than the run.
    #[error("no branch moves the payload the way this run does")]
    NoBranchForDirection,
    /// A shared step of a bidirectional plan acts at the equipment, before a branch
    /// has said which way the payload goes.
    #[error("shared step {0} acts at the equipment before a branch has said which way")]
    ActionBeforeFork(usize),
    /// A run starts the transfer and ends without waiting for it to finish.
    #[error("a run starts the transfer and ends without waiting for it")]
    UnawaitedTransfer,
    /// A run does two kinds of work, or work that does not fit it: a transfer
    /// without a payload, a charge or a door pass with one, a door pass with any
    /// other action or with branches, or more than one door pass.
    #[error(
        "a run either moves a payload, charges or passes a door, and this one's work does not fit"
    )]
    WorkMismatch,
    /// A run that moves no payload neither charges nor passes a door.
    #[error("a run that moves no payload must charge or pass a door")]
    NoCharge,
    /// A run closes the charge contactor and does not open it again before it ends.
    #[error("a run closes the charge contactor and ends without opening it")]
    ChargeLeftClosed,
    /// A run opens the charge contactor with no signal of the charger's output to
    /// wait for.
    #[error("a run opens the charge contactor with no charging signal to wait for")]
    NoChargingSignal,
}

/// A resolved protocol, ready to run against one equipment port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// The equipment the PIO module talks to; `None` for equipment that trades no
    /// signals, where the robot's own actions carry every step.
    pub peer: Option<PioPeer>,
    /// Whether signals are asserted by a low line.
    pub active_low: bool,
    /// Which way the payload moves; `None` when the run moves none, and charges or
    /// passes a door.
    pub direction: Option<Direction>,
    /// Bits known by role.
    pub roles: Roles,
    /// Steps every run passes through.
    pub steps: Vec<Step>,
    /// Forks after `steps`; empty for a one-way protocol.
    pub branches: Vec<Branch>,
    /// How many times a failure before the transfer is retried from the start.
    pub retries: u8,
    /// How long one pause of the equipment may hold a step up, in ms: the port's
    /// own limit, or [`PAUSE_LIMIT_MS`](crate::executor::PAUSE_LIMIT_MS) for a port
    /// that sets none. See ADR-085.
    pub pause_limit_ms: u64,
    /// A person who takes the robot over while the payload changes hands may move it the
    /// rest of the way, the run waiting; else that ends the run. Without signals it
    /// always does. See ADR-085.
    pub waits_for_people: bool,
}

impl Plan {
    /// Checks the plan's shape.
    ///
    /// # Errors
    /// [`PlanError`] for a plan without steps, a branch nothing picks, branches that
    /// all go the other way, a shared step that acts before a branch is picked, a
    /// run that ends with its transfer unawaited, work that does not fit the run (a
    /// transfer without a payload, a charge or a door pass with one, none of the
    /// three, a door pass beside other work), a charge left closed or opened with
    /// no charging signal, or more steps than a report can number.
    ///
    /// The executor checks every plan it runs, so these hold also for a protocol
    /// saved before the rules that now refuse it at saving.
    pub fn check(&self) -> Result<(), PlanError> {
        if self.steps.is_empty() {
            return Err(PlanError::NoSteps);
        }
        let is_pass = |s: &Step| s.action == Some(StepAction::Pass);
        let passes = self.steps.iter().filter(|s| is_pass(s)).count()
            + self
                .branches
                .iter()
                .flat_map(|b| &b.steps)
                .filter(|s| is_pass(s))
                .count();
        if passes > 0 {
            // A door run is one way through one door: nothing else to do, and no
            // answer of the door's to fork on.
            let alone = passes == 1
                && self.direction.is_none()
                && self.branches.is_empty()
                && self.steps.iter().all(|s| s.action.is_none() || is_pass(s));
            if !alone {
                return Err(PlanError::WorkMismatch);
            }
            if self.steps.len() > usize::from(u16::MAX) {
                return Err(PlanError::TooManySteps);
            }
            return Ok(());
        }
        if let Some(i) = self.branches.iter().position(|b| b.when == 0) {
            return Err(PlanError::UnpickableBranch(i));
        }
        if !self.branches.is_empty() {
            if self.branches.iter().all(|b| b.opposite) {
                return Err(PlanError::NoBranchForDirection);
            }
            if let Some(i) = self.steps.iter().position(|s| s.action.is_some()) {
                return Err(PlanError::ActionBeforeFork(i));
            }
        }
        // A finished run is reported as the payload arrived, which only the step
        // awaiting the transfer establishes.
        let runs: Vec<Option<usize>> = if self.branches.is_empty() {
            vec![None]
        } else {
            (0..self.branches.len()).map(Some).collect()
        };
        for branch in runs {
            let actions = || (0..self.len(branch)).filter_map(|i| self.step(i, branch)?.action);
            let unawaited = actions().fold(false, |started, action| match action {
                StepAction::Transfer => true,
                StepAction::TransferDone => false,
                _ => started,
            });
            if unawaited {
                return Err(PlanError::UnawaitedTransfer);
            }
            let transfers =
                actions().any(|a| matches!(a, StepAction::Transfer | StepAction::TransferDone));
            let charges = actions().any(|a| a == StepAction::ChargeConnect);
            if transfers && self.direction.is_none() || charges && self.direction.is_some() {
                return Err(PlanError::WorkMismatch);
            }
            if self.direction.is_none() && !charges {
                return Err(PlanError::NoCharge);
            }
            let closed = actions().fold(false, |closed, action| match action {
                StepAction::ChargeConnect => true,
                StepAction::ChargeDisconnect => false,
                _ => closed,
            });
            if closed {
                return Err(PlanError::ChargeLeftClosed);
            }
            if actions().any(|a| a == StepAction::ChargeDisconnect) && self.roles.charging == 0 {
                return Err(PlanError::NoChargingSignal);
            }
        }
        let longest = self
            .branches
            .iter()
            .map(|b| b.steps.len())
            .max()
            .unwrap_or(0);
        if self.steps.len() + longest > usize::from(u16::MAX) {
            return Err(PlanError::TooManySteps);
        }
        Ok(())
    }

    /// Whether the equipment trades signals with the robot.
    #[must_use]
    pub const fn signalled(&self) -> bool {
        self.peer.is_some()
    }

    /// Whether the run charges. A run that moves no payload either charges or
    /// passes a door.
    #[must_use]
    pub fn charges(&self) -> bool {
        self.action_index(StepAction::ChargeConnect, None).is_some()
    }

    /// The index of the step that drives through a door, when the run passes one.
    #[must_use]
    pub fn pass_index(&self) -> Option<usize> {
        self.action_index(StepAction::Pass, None)
    }

    /// Keeps a door's close request up through the step that waits for the door
    /// closed, where the protocol drops it there. A door acts on a request only
    /// once it has read it, which may be cycles after the robot raised it, and the
    /// step raising it is answered at once by a door that shows itself open: a
    /// request dropped with that step is a pulse a door may never see. Held, it
    /// reaches a door that acts on the request's rising edge and one that needs it
    /// held, and comes round again after a lost radio frame. The close request is
    /// the lines of the step before the first one past the pass waiting for the
    /// door closed, when that is a step of its own. See ADR-108.
    pub(crate) fn hold_close_request(&mut self) {
        let closed = self.roles.door_closed;
        let Some(pass) = self.pass_index() else {
            return;
        };
        let Some(after) = self.steps[pass + 1..]
            .iter()
            .position(|s| s.must_on & closed != 0)
        else {
            return;
        };
        if after == 0 {
            return;
        }
        let closing = pass + 1 + after;
        self.steps[closing].outputs |= self.steps[closing - 1].outputs;
    }

    /// The equipment's lines as meanings.
    #[must_use]
    pub const fn from_lines(&self, lines: u8) -> u8 {
        if self.active_low { !lines } else { lines }
    }

    /// The robot's meanings as lines.
    #[must_use]
    pub const fn to_lines(&self, bits: u8) -> u8 {
        if self.active_low { !bits } else { bits }
    }

    /// The step at `index`, counting a chosen branch's steps on from the shared ones.
    #[must_use]
    pub fn step(&self, index: usize, branch: Option<usize>) -> Option<&Step> {
        self.steps.get(index).or_else(|| {
            let branch = &self.branches[branch?];
            branch.steps.get(index - self.steps.len())
        })
    }

    /// Steps a run has, with `branch` chosen.
    #[must_use]
    pub fn len(&self, branch: Option<usize>) -> usize {
        self.steps.len() + branch.map_or(0, |b| self.branches[b].steps.len())
    }

    /// Whether the plan has no steps.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// The branch the equipment's `inputs` pick where the shared steps end, if
    /// exactly one does.
    ///
    /// A branch is a candidate when all its `when` signals are on. When the last
    /// shared step has not matched by itself (`shared_answered` false), the inputs
    /// must also match the branch's first step: the equipment has answered past the
    /// shared steps, and that answer counts for the last of them. Two candidates are
    /// ambiguous and pick none, so the step waits for its clock. See ADR-085.
    #[must_use]
    pub fn pick_branch(&self, inputs: u8, shared_answered: bool) -> Option<usize> {
        let mut picked = self
            .branches
            .iter()
            .enumerate()
            .filter(|(_, b)| {
                inputs & b.when == b.when
                    && (shared_answered || b.steps.first().is_some_and(|s| s.matches(inputs)))
            })
            .map(|(i, _)| i);
        match (picked.next(), picked.next()) {
            (Some(only), None) => Some(only),
            _ => None,
        }
    }

    /// The index of the first docking step of a run with `branch` chosen, if it docks.
    #[must_use]
    pub fn dock_index(&self, branch: Option<usize>) -> Option<usize> {
        self.action_index(StepAction::Dock, branch)
    }

    /// The index of the first step of a run with `branch` chosen that does `action`.
    #[must_use]
    pub fn action_index(&self, action: StepAction, branch: Option<usize>) -> Option<usize> {
        (0..self.len(branch)).find(|&i| {
            self.step(i, branch)
                .is_some_and(|s| s.action == Some(action))
        })
    }

    /// The robot's bits that ask the charger for power: those the step closing the
    /// charge contactor raises and the step before it does not. A charge stopped
    /// early drops them.
    #[must_use]
    pub fn power_request(&self) -> u8 {
        self.action_index(StepAction::ChargeConnect, None)
            .filter(|&i| i > 0)
            .map_or(0, |i| self.steps[i].outputs & !self.steps[i - 1].outputs)
    }

    /// How long a drive back to the entry node may take in a run with `branch`
    /// chosen: the docking step's time, since the way back is the way in.
    #[must_use]
    pub fn retreat_timeout_ms(&self, branch: Option<usize>) -> u64 {
        self.dock_index(branch)
            .and_then(|i| self.step(i, branch))
            .map_or(self.steps[0].timeout_ms, |s| s.timeout_ms)
    }
}
