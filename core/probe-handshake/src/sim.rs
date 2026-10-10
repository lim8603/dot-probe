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

use crate::plan::{Plan, Step};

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
}

impl std::str::FromStr for Scenario {
    type Err = String;

    /// `normal`, `stall:N` (never gets to step N), `error:N` (raises its error at
    /// step N) or `silent` (out of reach).
    fn from_str(spec: &str) -> Result<Self, Self::Err> {
        let spec = spec.trim();
        let step = |n: &str| {
            n.parse::<u16>()
                .map_err(|e| format!("equipment scenario `{spec}`: {e}"))
        };
        match spec.split_once(':') {
            None if spec.is_empty() || spec == "normal" => Ok(Self::Normal),
            None if spec == "silent" => Ok(Self::Silent),
            Some(("stall", n)) => step(n).map(Self::StallAt),
            Some(("error", n)) => step(n).map(Self::ErrorAt),
            _ => Err(format!(
                "equipment scenario `{spec}`: expected normal, stall:N, error:N or silent"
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
