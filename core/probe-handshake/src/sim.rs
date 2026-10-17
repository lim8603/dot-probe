//! Equipment that answers a plan, for simulated robots and tests.
//!
//! [`SimEquipment`] plays the equipment's side of the same plan the robot runs. It
//! follows the robot's lines through the steps and shows each step's expected bits,
//! the way equipment that keeps the protocol would. The material signal shows where
//! the payload physically is, shared with whatever moves it, so the equipment never
//! declares a transfer done before the payload has moved. A [`Scenario`] makes it
//! misbehave the ways a handshake must survive. It answers on the very cycle it
//! sees the robot's lines, the fastest equipment there is. See ADR-085.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::plan::{Plan, Step, StepAction};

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
}

impl std::str::FromStr for Scenario {
    type Err = String;

    /// `normal`, `stall:N` (never gets to step N), `error:N` (raises its error at
    /// step N), `silent` (out of reach) or `misplaced` (the payload is not where the
    /// task expects it).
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
            Some(("stall", n)) => step(n).map(Self::StallAt),
            Some(("error", n)) => step(n).map(Self::ErrorAt),
            _ => Err(format!(
                "equipment scenario `{spec}`: expected normal, stall:N, error:N, silent or misplaced"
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
        }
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
        })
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

    /// The charger's lines for the robot's `robot_lines`, or `None` when it is out of
    /// reach.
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
