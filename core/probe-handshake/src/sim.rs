//! Equipment that answers a plan, for simulated robots and tests.
//!
//! [`SimEquipment`] plays the equipment's side of the same plan the robot runs. It
//! follows the robot's lines through the steps and shows each step's expected bits,
//! the way equipment that keeps the protocol would. The material signal shows where
//! the payload physically is, shared with whatever moves it, so the equipment never
//! declares a transfer done before the payload has moved. A [`Scenario`] makes it
//! misbehave the ways a handshake must survive. A charger ([`SimCharger`]) and a
//! door ([`SimDoor`]) keep courses of their own instead. See ADR-085.
//!
//! All three answer late, as equipment on a control cycle of its own does: each
//! change of the equipment's lines shows [`RESPONSE_MS`] after it decided on it,
//! and a charger and a door act on a change of the robot's lines only once it has
//! stood that long. A robot that takes the lines it reads right after a request
//! for the answer to it then reads the equipment before the request, as it would
//! at a site. A response time of `0` answers on the very cycle the equipment sees
//! the robot's lines, for a test that needs the fastest equipment there is. See
//! ADR-108.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::plan::{Plan, Step, StepAction};

/// How long simulated equipment takes to answer a change of the robot's lines, in
/// ms, unless told otherwise: longer than one cycle of a PIO module at 50 Hz, so a
/// robot that takes the next sample for the answer reads the equipment before it,
/// and within the round trip a robot waits for an answer
/// ([`ANSWER_ROUND_TRIP_MS`](crate::executor::ANSWER_ROUND_TRIP_MS)), so one that
/// waits it out reads the answer.
pub const RESPONSE_MS: u64 = 30;

/// How long simulated equipment takes to move a payload that stands part way the rest of
/// the way, in ms ([`Scenario::Midway`]).
pub const FINISH_MS: u64 = 500;

/// Lines that show a change only once it has stood for a response time, and the
/// lines before until then. A change that changes again before showing starts its
/// wait over, so a change shorter than the response time never shows.
#[derive(Debug, Clone, Copy)]
struct Lag {
    response_ms: u64,
    shown: Option<u8>,
    pending: Option<(u8, u64)>,
}

impl Lag {
    /// Shows `shown` until a change has stood; with `None` the first lines show at
    /// once.
    fn new(shown: Option<u8>) -> Self {
        Self {
            response_ms: RESPONSE_MS,
            shown,
            pending: None,
        }
    }

    /// `lines`, as given at `now_ms` on a monotonic clock, as they show.
    fn show(&mut self, lines: u8, now_ms: u64) -> u8 {
        let shown = *self.shown.get_or_insert(lines);
        if lines == shown || self.response_ms == 0 {
            self.shown = Some(lines);
            self.pending = None;
            return lines;
        }
        match self.pending {
            Some((pending, since))
                if pending == lines && now_ms.saturating_sub(since) >= self.response_ms =>
            {
                self.shown = Some(lines);
                self.pending = None;
                lines
            }
            Some((pending, _)) if pending == lines => shown,
            _ => {
                self.pending = Some((lines, now_ms));
                shown
            }
        }
    }
}

/// How the simulated equipment behaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scenario {
    /// Keeps the protocol.
    #[default]
    Normal,
    /// Never gets to the given step: the robot's step before it times out.
    StallAt(u16),
    /// Raises its error signal once it reaches the given step.
    ErrorAt(u16),
    /// Out of reach: the robot's module never hears it.
    Silent,
    /// The payload is not where the task expects it: the port holds none for a pick,
    /// or one already for a drop. The equipment otherwise keeps its protocol, so its
    /// material signal, where it has one, tells the robot what the robot's own
    /// payload sensors tell at equipment that trades no signals.
    Misplaced,
    /// The payload stands part way as the handshake begins, gone as far as the robot's
    /// device takes it: the equipment moves it the rest of the way, [`FINISH_MS`] after it
    /// comes to the transfer.
    Midway,
}

impl std::str::FromStr for Scenario {
    type Err = String;

    /// `normal`, `stall:N` (never gets to step N), `error:N` (raises its error at
    /// step N), `silent` (out of reach), `misplaced` (the payload is not where the
    /// task expects it) or `midway` (the payload stops part way).
    fn from_str(spec: &str) -> Result<Self, Self::Err> {
        let spec = spec.trim();
        let step = |n: &str| {
            n.parse::<u16>()
                .map_err(|e| format!("equipment scenario `{spec}`: {e}"))
        };
        match spec.split_once(':') {
            None if spec.is_empty() || spec == "normal" => Ok(Self::Normal),
            None if spec == "silent" => Ok(Self::Silent),
            None if spec == "misplaced" => Ok(Self::Misplaced),
            None if spec == "midway" => Ok(Self::Midway),
            Some(("stall", n)) => step(n).map(Self::StallAt),
            Some(("error", n)) => step(n).map(Self::ErrorAt),
            _ => Err(format!(
                "equipment scenario `{spec}`: expected normal, stall:N, error:N, silent, misplaced or midway"
            )),
        }
    }
}

/// The equipment's side of a plan. Answers without allocating.
#[derive(Debug, Clone)]
pub struct SimEquipment {
    plan: Plan,
    branch: Option<usize>,
    scenario: Scenario,
    /// The step whose expected bits the equipment shows.
    at: usize,
    /// The payload is on the equipment.
    material: Arc<AtomicBool>,
    /// Since when it stands at the transfer or past it, in ms.
    transfer_since: Option<u64>,
    /// The lines the robot is shown: those it decided on, once they have stood.
    shown: Lag,
}

impl SimEquipment {
    /// Equipment for `plan`; `material` says whether the payload is on it, and whatever
    /// moves the payload flips it.
    #[must_use]
    pub fn new(plan: &Plan, material: Arc<AtomicBool>) -> Self {
        Self {
            plan: plan.clone(),
            branch: None,
            scenario: Scenario::Normal,
            at: 0,
            material,
            transfer_since: None,
            shown: Lag::new(None),
        }
    }

    /// Shows each change of its lines `response_ms` after deciding on it, in place
    /// of [`RESPONSE_MS`], when answered through [`SimEquipment::respond_at`]; `0`
    /// answers at once.
    #[must_use]
    pub fn with_response_ms(mut self, response_ms: u64) -> Self {
        self.shown.response_ms = response_ms;
        self
    }

    /// Takes branch `branch` after the shared steps.
    #[must_use]
    pub fn with_branch(mut self, branch: usize) -> Self {
        self.branch = Some(branch);
        self
    }

    /// Behaves as `scenario` says.
    #[must_use]
    pub fn with_scenario(mut self, scenario: Scenario) -> Self {
        self.scenario = scenario;
        self
    }

    /// The equipment's lines for the robot's `robot_lines`, or `None` when it is out of
    /// reach.
    pub fn respond(&mut self, robot_lines: u8) -> Option<u8> {
        if self.scenario == Scenario::Silent {
            return None;
        }
        let robot = self.plan.from_lines(robot_lines);
        let on_equipment = self.material.load(Ordering::Acquire);
        // Lines down: the robot is starting over, or done.
        if robot == 0 {
            self.at = 0;
        }
        self.at = self.caught_up(robot, on_equipment);
        while let Some(next) = self.plan.step(self.at + 1, self.branch) {
            let stalled =
                matches!(self.scenario, Scenario::StallAt(n) if self.at + 1 >= usize::from(n));
            if next.outputs != robot || stalled || !self.can_show(next, on_equipment) {
                break;
            }
            self.at += 1;
        }
        let roles = self.plan.roles;
        let mut bits = self
            .plan
            .step(self.at, self.branch)
            .map_or(0, |step| step.must_on & !roles.material);
        if on_equipment {
            bits |= roles.material;
        }
        if matches!(self.scenario, Scenario::ErrorAt(n) if self.at >= usize::from(n)) {
            bits |= roles.error;
        }
        Some(self.plan.to_lines(bits))
    }

    /// [`SimEquipment::respond`] at `now_ms` on a monotonic clock, keeping the
    /// response time: lines it decides on show once they have stood for it, and
    /// until then the robot is shown the lines before. Its first answer shows at
    /// once, as the lines equipment stands with before any robot comes. Lines that
    /// change again before showing start their wait over.
    pub fn respond_at(&mut self, robot_lines: u8, now_ms: u64) -> Option<u8> {
        let decided = self.respond(robot_lines)?;
        self.finish_midway(now_ms);
        Some(self.shown.show(decided, now_ms))
    }

    /// Moves a payload that stands part way to where it was to go. See
    /// [`Scenario::Midway`].
    fn finish_midway(&mut self, now_ms: u64) {
        let transfer = self.plan.action_index(StepAction::Transfer, self.branch);
        if transfer.is_none_or(|transfer| self.at < transfer) {
            self.transfer_since = None;
            return;
        }
        let since = *self.transfer_since.get_or_insert(now_ms);
        if self.scenario == Scenario::Midway
            && now_ms.saturating_sub(since) >= FINISH_MS
            && let Some(direction) = self.plan.direction
        {
            self.material
                .store(!direction.material_before(), Ordering::Release);
        }
    }

    /// The first step ahead whose lines the robot shows, or where the equipment
    /// stands when none does. A robot that finds a step already answered can leave
    /// it before the equipment looks again; equipment keeping the protocol reads
    /// where the robot is rather than waiting to see every step it passed. It does
    /// not pass a step the payload is not ready for, nor one its scenario stalls at.
    fn caught_up(&self, robot: u8, on_equipment: bool) -> usize {
        let mut k = self.at + 1;
        while let Some(step) = self.plan.step(k, self.branch) {
            let stalled = matches!(self.scenario, Scenario::StallAt(n) if k >= usize::from(n));
            if stalled || !self.can_show(step, on_equipment) {
                break;
            }
            if step.outputs == robot {
                return k;
            }
            k += 1;
        }
        self.at
    }

    /// Whether the payload is where `step` expects the material signal to say.
    fn can_show(&self, step: &Step, on_equipment: bool) -> bool {
        let material = self.plan.roles.material;
        let wants_on = step.must_on & material != 0;
        let wants_off = step.must_off & material != 0;
        !(wants_on && !on_equipment || wants_off && on_equipment)
    }
}

/// The charger's side of a charge plan, for simulated robots and tests.
///
/// A robot asks for power with the same lines through several steps, so a charger
/// cannot follow it step by step as [`SimEquipment`] does. It keeps a charger's own
/// course instead, read from the plan: its contacts come out once the robot shows
/// itself docked (the outputs of the step before the one closing the contactor),
/// its output comes on at the request for power, and goes off once the charge is
/// done ([`SimCharger::done`]) or the request drops, showing then what the
/// disconnecting step waits for if the charge was done; it lets the robot go when
/// the robot asks to be released (the outputs of the step after the disconnecting
/// one), also with its contacts out and no power asked for yet, and draws its
/// contacts back once the robot lowers them, or every line once the charge has
/// ended. A [`Scenario`]
/// stalls it before a step or silences it; it raises no error. See ADR-085.
#[derive(Debug, Clone)]
pub struct SimCharger {
    plan: Plan,
    scenario: Scenario,
    course: Course,
    connect: usize,
    disconnect: usize,
    done: Arc<AtomicBool>,
    output: Arc<AtomicBool>,
    /// The robot's lines as the charger has taken them in.
    seen: Lag,
}

/// Where a charger stands in its course.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Course {
    Idle,
    /// Its contacts touch the robot.
    Touching,
    /// Its output is on.
    Charging,
    /// Its output is off: the charge was done, or the request dropped first.
    Ended {
        done: bool,
    },
    /// Its contacts are back: the robot may go.
    Releasing,
}

impl SimCharger {
    /// The charger for `plan`, or `None` when the plan does not charge.
    #[must_use]
    pub fn new(plan: &Plan) -> Option<Self> {
        let connect = plan.action_index(StepAction::ChargeConnect, None)?;
        let disconnect = plan.action_index(StepAction::ChargeDisconnect, None)?;
        (connect > 0).then(|| Self {
            plan: plan.clone(),
            scenario: Scenario::Normal,
            course: Course::Idle,
            connect,
            disconnect,
            done: Arc::new(AtomicBool::new(false)),
            output: Arc::new(AtomicBool::new(false)),
            seen: Lag::new(Some(0)),
        })
    }

    /// Acts on each change of the robot's lines `response_ms` after it, in place of
    /// [`RESPONSE_MS`], when answered through [`SimCharger::respond_at`]; `0` acts
    /// at once.
    #[must_use]
    pub fn with_response_ms(mut self, response_ms: u64) -> Self {
        self.seen.response_ms = response_ms;
        self
    }

    /// Behaves as `scenario` says.
    #[must_use]
    pub fn with_scenario(mut self, scenario: Scenario) -> Self {
        self.scenario = scenario;
        self
    }

    /// Set when the charge is done, as a full battery says; the charger then ends
    /// the charge it is giving.
    #[must_use]
    pub fn done(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.done)
    }

    /// On while the charger delivers power.
    #[must_use]
    pub fn output(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.output)
    }

    /// [`SimCharger::respond`] at `now_ms` on a monotonic clock, keeping the
    /// response time: the charger acts on a change of the robot's lines once it has
    /// stood for it, and on the lines before until then.
    pub fn respond_at(&mut self, robot_lines: u8, now_ms: u64) -> Option<u8> {
        let seen = self.seen.show(robot_lines, now_ms);
        self.respond(seen)
    }

    /// The charger's lines for the robot's `robot_lines`, or `None` when it is out of
    /// reach. Acts on them at once.
    pub fn respond(&mut self, robot_lines: u8) -> Option<u8> {
        if self.scenario == Scenario::Silent {
            return None;
        }
        let robot = self.plan.from_lines(robot_lines);
        let outputs = |i: usize| self.plan.steps.get(i).map(|s| s.outputs);
        let docked = outputs(self.connect - 1);
        let release = outputs(self.disconnect + 1);
        let request = self.plan.power_request();
        let stalled =
            |step: usize| matches!(self.scenario, Scenario::StallAt(n) if step >= usize::from(n));
        let done = self.done.load(Ordering::Acquire);
        self.course = match self.course {
            Course::Idle if Some(robot) == docked && !stalled(self.connect) => Course::Touching,
            Course::Touching if robot & request != 0 && !stalled(self.connect + 1) => {
                Course::Charging
            }
            Course::Touching if robot == 0 => Course::Idle,
            Course::Charging if robot & request == 0 => Course::Ended { done: false },
            Course::Charging if done && !stalled(self.disconnect) => Course::Ended { done: true },
            Course::Touching | Course::Ended { .. }
                if Some(robot) == release && !stalled(self.disconnect + 1) =>
            {
                Course::Releasing
            }
            Course::Releasing if Some(robot) != release => Course::Idle,
            Course::Ended { .. } if robot == 0 => Course::Idle,
            course => course,
        };
        self.output
            .store(self.course == Course::Charging, Ordering::Release);
        let shows = |i: usize| self.plan.steps.get(i).map_or(0, |s| s.must_on);
        let bits = match self.course {
            Course::Idle | Course::Ended { done: false } => 0,
            Course::Touching => shows(self.connect),
            Course::Charging => self.plan.roles.charging,
            Course::Ended { done: true } => shows(self.disconnect),
            Course::Releasing => shows(self.disconnect + 1),
        };
        Some(self.plan.to_lines(bits))
    }
}

/// How long a simulated door takes to open, in ms, unless told otherwise.
pub const DOOR_OPEN_MS: u64 = 1_500;
/// How long a simulated door takes to close, in ms, unless told otherwise.
pub const DOOR_CLOSE_MS: u64 = 1_500;
/// How long a door that closes on the robot holds open before it starts to
/// close, in ms: long enough for the robot to have set off through it.
pub const DOOR_GIVES_WAY_MS: u64 = 1_000;

/// What a simulated door does wrong. A door that is slow is told its timing
/// instead ([`SimDoor::set_timing`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoorCause {
    /// It never opens.
    StuckClosed,
    /// Once open, it never closes.
    StuckOpen,
    /// It closes [`DOOR_GIVES_WAY_MS`] after the robot starts to hold it, as the
    /// robot sets off through, and stays closed while the robot holds it.
    ClosesOnPass,
    /// It raises its error signal.
    Error,
    /// It is out of reach: the robot's module never hears it.
    Silent,
}

/// Where a door's leaf is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Leaf {
    Closed,
    Opening { since: u64 },
    Open,
    Closing { since: u64 },
}

/// A door's side of a door plan, for simulated robots and tests.
///
/// A door has a course of its own besides the handshake: its leaf takes time to
/// open and to close, and shows where it is through the signals of the open and
/// closed roles, whatever step the robot is in. So it does not follow the robot
/// step by step as [`SimEquipment`] does; it reads three requests from the plan
/// instead. The outputs of the first step waiting for the door open ask it open,
/// the outputs of the pass hold it open, and the outputs of the step before the
/// first one after the pass waiting for it closed ask it closed. Any other lines
/// leave the leaf as it goes, except that a door left with every line down closes
/// by itself. While the robot's lines are up the door also shows every other bit
/// a step waits for: it is taking part. See ADR-085.
#[derive(Debug, Clone)]
pub struct SimDoor {
    plan: Plan,
    leaf: Leaf,
    open_request: u8,
    hold: u8,
    close_request: u8,
    /// The bits a step waits for besides the open and closed ones.
    taking_part: u8,
    open_ms: u64,
    close_ms: u64,
    cause: Option<DoorCause>,
    /// Since when the robot holds the door, in ms.
    held_since: Option<u64>,
    /// The robot's lines as the door has taken them in.
    seen: Lag,
}

impl SimDoor {
    /// A closed door for `plan`, or `None` when the plan passes no door, has no
    /// signal for the door open or closed, or does not wait for the door open
    /// before its pass and closed after it.
    #[must_use]
    pub fn new(plan: &Plan) -> Option<Self> {
        let pass = plan.pass_index()?;
        let roles = plan.roles;
        if roles.door_open == 0 || roles.door_closed == 0 {
            return None;
        }
        let opening = plan.steps[..pass]
            .iter()
            .position(|s| s.must_on & roles.door_open != 0)?;
        let closing = pass
            + 1
            + plan.steps[pass + 1..]
                .iter()
                .position(|s| s.must_on & roles.door_closed != 0)?;
        // The close request comes from a step of its own past the pass.
        if closing <= pass + 1 {
            return None;
        }
        let taking_part = plan.steps.iter().fold(0, |bits, s| bits | s.must_on)
            & !(roles.door_open | roles.door_closed);
        Some(Self {
            plan: plan.clone(),
            leaf: Leaf::Closed,
            open_request: plan.steps[opening].outputs,
            hold: plan.steps[pass].outputs,
            close_request: plan.steps[closing - 1].outputs,
            taking_part,
            open_ms: DOOR_OPEN_MS,
            close_ms: DOOR_CLOSE_MS,
            cause: None,
            held_since: None,
            seen: Lag::new(Some(0)),
        })
    }

    /// Acts on each change of the robot's lines `response_ms` after it, in place of
    /// [`RESPONSE_MS`]; `0` acts at once.
    #[must_use]
    pub fn with_response_ms(mut self, response_ms: u64) -> Self {
        self.set_response_ms(response_ms);
        self
    }

    /// Acts on each change of the robot's lines `response_ms` after it from now on.
    pub fn set_response_ms(&mut self, response_ms: u64) {
        self.seen.response_ms = response_ms;
    }

    /// Opens in `open_ms` and closes in `close_ms` from the next move of its leaf.
    pub fn set_timing(&mut self, open_ms: u64, close_ms: u64) {
        self.open_ms = open_ms;
        self.close_ms = close_ms;
    }

    /// Misbehaves as `cause` says from now on, or keeps to the protocol on `None`.
    pub fn set_cause(&mut self, cause: Option<DoorCause>) {
        self.cause = cause;
    }

    /// Whether the leaf stands open.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.leaf == Leaf::Open
    }

    /// The door's lines for the robot's `robot_lines` at `now_ms`, or `None` when it
    /// is out of reach. The door acts on a change of the robot's lines once it has
    /// stood for the response time, so a request shorter than that never reaches it.
    pub fn respond(&mut self, robot_lines: u8, now_ms: u64) -> Option<u8> {
        if self.cause == Some(DoorCause::Silent) {
            return None;
        }
        let robot_lines = self.seen.show(robot_lines, now_ms);
        self.leaf = match self.leaf {
            Leaf::Opening { since } if now_ms.saturating_sub(since) >= self.open_ms => Leaf::Open,
            Leaf::Closing { since } if now_ms.saturating_sub(since) >= self.close_ms => {
                Leaf::Closed
            }
            leaf => leaf,
        };
        let robot = self.plan.from_lines(robot_lines);
        let held_since = if robot == self.hold {
            *self.held_since.get_or_insert(now_ms)
        } else {
            self.held_since = None;
            now_ms
        };
        let gives_way = robot == self.hold
            && self.cause == Some(DoorCause::ClosesOnPass)
            && now_ms.saturating_sub(held_since) >= DOOR_GIVES_WAY_MS;
        let wants_open = !gives_way && (robot == self.open_request || robot == self.hold);
        let wants_closed = gives_way || robot == self.close_request || robot == 0;
        self.leaf = match self.leaf {
            Leaf::Closed | Leaf::Closing { .. }
                if wants_open && self.cause != Some(DoorCause::StuckClosed) =>
            {
                Leaf::Opening { since: now_ms }
            }
            Leaf::Open | Leaf::Opening { .. }
                if wants_closed && self.cause != Some(DoorCause::StuckOpen) =>
            {
                Leaf::Closing { since: now_ms }
            }
            leaf => leaf,
        };
        let roles = self.plan.roles;
        let mut bits = match self.leaf {
            Leaf::Open => roles.door_open,
            Leaf::Closed => roles.door_closed,
            Leaf::Opening { .. } | Leaf::Closing { .. } => 0,
        };
        if robot != 0 {
            bits |= self.taking_part;
        }
        if self.cause == Some(DoorCause::Error) {
            bits |= roles.error;
        }
        Some(self.plan.to_lines(bits))
    }
}
