//! Two robots and one order, each robot doing what it is sent once the test lets it.

use std::collections::BTreeMap;

use super::super::super::refused_cancels::tests::{ORDER, core_of};
use super::super::super::tests::{loader, noted_of_order, through_the_ledger, with_serial};
use super::super::super::{
    FleetCore, HostOrderState, Interrupt, LadenCancel, RobotFaultState, RobotInput, RobotTaskEvent,
    TickDecision, Uuid, capability,
};
use crate::host_queue::QueuedHost;
use probe_host_interface::HostStepKind::{Drop, Pick};
use probe_host_interface::{
    HostOrder, HostOrderStep, HostStepKind, HostSystem, OrderIntent, OrderStatusReport,
};

/// Picked up at `P-SRC` (node M) and put down at `P-DST` (node B).
pub(super) const PICK_AND_DROP: &[(HostStepKind, &str)] = &[(Pick, "P-SRC"), (Drop, "P-DST")];

#[allow(
    clippy::struct_excessive_bools,
    reason = "each is a fact of its own about the robot"
)]
pub(super) struct Bot {
    pub(super) id: Uuid,
    serial: &'static str,
    /// Where it stands (m).
    pub(super) at: (f64, f64),
    /// Whether it takes work once it is on none.
    pub(super) free: bool,
    /// The task it is on, and its kind.
    pub(super) on: Option<(Uuid, String)>,
    /// The mission it says it is on.
    pub(super) mission: Option<Uuid>,
    says: Vec<RobotTaskEvent>,
    /// Whether it lets go of a drive it is told to stop.
    pub(super) obeys: bool,
    pub(super) silent: bool,
    /// Whether this run of the fleet has yet to hear from it.
    pub(super) unheard: bool,
    pub(super) tripped: bool,
    pub(super) full_fidelity: bool,
    pub(super) fault: RobotFaultState,
    pub(super) load: Option<bool>,
    /// Why it refuses what it is sent.
    pub(super) refuses: Option<&'static str>,
}

/// One task of the order as it went to a robot that took it.
#[derive(Debug)]
pub(super) struct Sent {
    pub(super) robot: Uuid,
    pub(super) task: Uuid,
    pub(super) kind: String,
    pub(super) target: String,
}

pub(super) struct Site {
    pub(super) core: FleetCore,
    pub(super) host: QueuedHost,
    /// `R-1` at A, free, and `R-2` at B, busy with something else.
    pub(super) bots: Vec<Bot>,
    pub(super) sent: Vec<Sent>,
}

impl Bot {
    fn new(serial: &'static str, x: f64, free: bool) -> Self {
        Self {
            id: Uuid::new_v4(),
            serial,
            at: (x, 0.0),
            free,
            on: None,
            mission: None,
            says: Vec::new(),
            obeys: true,
            silent: false,
            unheard: false,
            tripped: false,
            full_fidelity: false,
            fault: RobotFaultState::None,
            load: None,
            refuses: None,
        }
    }

    pub(super) fn input(&mut self) -> RobotInput {
        let mut robot = with_serial(loader(self.id, 0.0), self.serial);
        robot
            .capabilities
            .add(capability::WORK_INSTRUCTION_EXECUTION);
        if self.full_fidelity {
            robot.capabilities.add(capability::FULL_FIDELITY_STATE);
        }
        let on = self.on.as_ref().map(|(task, _)| *task);
        let on = on.filter(|_| !self.unheard);
        let fit = self.fault == RobotFaultState::None && !self.silent && !self.unheard;
        RobotInput {
            position: self.at,
            available: self.free && on.is_none() && fit,
            silent: self.silent || self.unheard,
            heard: !self.unheard,
            tripped: self.tripped,
            reported_task: on,
            reported_executing: on,
            reported_mission: self.mission.filter(|_| !self.unheard),
            reported_fault: self.fault,
            reported_load: self.load,
            task_events: if self.silent {
                Vec::new()
            } else {
                std::mem::take(&mut self.says)
            },
            ..robot
        }
    }

    /// Fails what it is on where it stands, and still names its mission.
    pub(super) fn fails(&mut self, error: &str) {
        let (task_id, _) = self.on.take().expect("it is on something");
        self.ends_with(task_id, error);
    }

    fn ends_with(&mut self, task_id: Uuid, error: &str) {
        self.says.push(RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: self.id,
            task_id,
            error: error.to_owned(),
            handshake: None,
            attempt: 0,
        });
    }
}

impl Site {
    pub(super) fn new(steps: &[(HostStepKind, &str)]) -> Self {
        Self::with(HostOrder::new(ORDER, "P-SRC", "P-DST", "pallet"), steps)
    }

    /// With an order that moves a robot, any one, to `P-DST` by `steps`.
    pub(super) fn moving(steps: &[(HostStepKind, &str)]) -> Self {
        let intent = OrderIntent::Move {
            destination: "P-DST".to_owned(),
            robot: None,
        };
        Self::with(HostOrder::from_intent(ORDER, intent), steps)
    }

    /// With an order that names `R-1`.
    pub(super) fn naming_the_first(steps: &[(HostStepKind, &str)]) -> Self {
        let intent = OrderIntent::Move {
            destination: "P-DST".to_owned(),
            robot: Some("R-1".to_owned()),
        };
        Self::with(HostOrder::from_intent(ORDER, intent), steps)
    }

    fn with(order: HostOrder, steps: &[(HostStepKind, &str)]) -> Self {
        let mut core = core_of(LadenCancel::AcceptHold, false);
        let host = QueuedHost::new("mes", HostSystem::Mes);
        core.set_host(Box::new(host.clone()));
        let steps = steps
            .iter()
            .map(|(kind, at)| HostOrderStep::new(*kind, *at));
        host.submit(order.with_steps(steps.collect()));
        Self {
            core,
            host,
            bots: vec![Bot::new("R-1", 0.0, true), Bot::new("R-2", 20.0, false)],
            sent: Vec::new(),
        }
    }

    pub(super) fn tick(&mut self) -> TickDecision {
        let inputs: Vec<RobotInput> = self.bots.iter_mut().map(Bot::input).collect();
        let decision = self.core.begin_tick(&inputs);
        for stop in &decision.interrupts {
            let Interrupt::CancelTask { task_id } = stop.interrupt else {
                continue;
            };
            let bot = self.bots.iter_mut().find(|b| b.id == stop.robot_id);
            let bot = bot.filter(|b| b.obeys && !b.silent && !b.unheard);
            if let Some(bot) = bot
                && bot
                    .on
                    .take_if(|(on, kind)| *on == task_id && kind == "navigate")
                    .is_some()
            {
                bot.ends_with(task_id, probe_fleet_interface::CANCELLED);
            }
        }
        for sent in &decision.dispatches {
            let bot = self.bots.iter_mut().find(|b| b.id == sent.robot_id);
            let bot = bot.expect("a robot of the site");
            if let Some(why) = bot.refuses {
                self.core.refuse_dispatch(sent.task_uuid, bot.id, why);
                continue;
            }
            self.core.confirm_dispatch(sent.task_uuid, bot.id);
            let kind = sent.spec.task_type.clone();
            bot.on = Some((sent.task_uuid, kind.clone()));
            bot.mission = sent.spec.mission_id;
            bot.says.push(RobotTaskEvent::TaskStarted {
                robot_id: bot.id,
                task_id: sent.task_uuid,
            });
            if let Some(task) = self.core.find_task(sent.task_uuid) {
                self.sent.push(Sent {
                    robot: bot.id,
                    task: sent.task_uuid,
                    kind,
                    target: task.target().unwrap_or_default().to_owned(),
                });
            }
        }
        self.core.finish_tick();
        decision
    }

    pub(super) fn ticks(&mut self, n: usize) {
        for _ in 0..n {
            self.tick();
        }
    }

    /// Lets `ms` pass, with the ticks around it.
    pub(super) fn wait(&mut self, ms: u64) {
        self.tick();
        self.core.clock.advance(ms).expect("the clock runs");
        self.ticks(3);
    }

    /// The first robot that is on something does it to its end.
    pub(super) fn does(&mut self) {
        let at = self.bots.iter().position(|b| b.on.is_some() && b.obeys);
        let bot = &mut self.bots[at.expect("one is on something")];
        let (task_id, kind) = bot.on.take().expect("it is on something");
        if kind == "navigate"
            && let Some(to) = self.core.drive_target(bot.id, task_id)
        {
            let world = self.core.world.as_ref().expect("a world");
            let to = &world.graph.get_node(&to).expect("a node").position;
            bot.at = (to.x, to.y);
        }
        bot.says.push(RobotTaskEvent::TaskCompleted {
            robot_id: bot.id,
            task_id,
        });
    }

    /// Goes on until the first robot is on its `nth` step of `kind`, and that is known.
    pub(super) fn until_nth(&mut self, kind: &str, nth: usize) {
        let mut met = 0;
        for _ in 0..40 {
            self.tick();
            let Some((_, on)) = &self.bots[0].on else {
                continue;
            };
            met += usize::from(on == kind);
            let there = on == kind && met == nth;
            self.tick();
            if there {
                return;
            }
            self.does();
        }
        panic!("it never came to its {nth}. {kind}");
    }

    pub(super) fn until_on(&mut self, kind: &str) {
        self.until_nth(kind, 1);
    }

    /// Goes on until `R-1` drives to the pickup, and returns that task.
    pub(super) fn first_on_its_way(&mut self) -> Uuid {
        self.until_on("navigate");
        self.bots[0].on.as_ref().expect("on its way").0
    }

    pub(super) fn runs_to_its_end(&mut self) -> OrderStatusReport {
        for _ in 0..60 {
            self.tick();
            if self.bots.iter().any(|b| b.on.is_some() && b.obeys) {
                self.tick();
            }
            if self.bots.iter().any(|b| b.on.is_some() && b.obeys) {
                self.does();
            }
            if let Some(told) = self.host.status_of(ORDER).filter(|r| r.state.is_final()) {
                return told;
            }
        }
        panic!(
            "the order does not end: {:?}, sent {:?}",
            self.core.missions(),
            self.sent
        );
    }

    pub(super) fn told(&self) -> OrderStatusReport {
        self.host.status_of(ORDER).expect("told")
    }

    pub(super) fn last_told(&self) -> Option<HostOrderState> {
        self.host.status_of(ORDER).map(|r| r.state)
    }

    pub(super) fn mission(&self) -> Uuid {
        self.core.missions()[0].id().as_uuid()
    }

    /// The robot the mission is bound to.
    pub(super) fn bound(&self) -> Option<Uuid> {
        let mission = crate::ids::MissionId::from_uuid(self.mission());
        self.core.mission_robot.get(&mission).copied()
    }

    /// The places `robot` was sent to drive to, in order.
    pub(super) fn drives_of(&self, robot: Uuid) -> Vec<&str> {
        let its = self
            .sent
            .iter()
            .filter(|s| s.robot == robot && s.kind == "navigate");
        its.map(|s| s.target.as_str()).collect()
    }

    /// The robots that picked up, in order.
    pub(super) fn picked_by(&self) -> Vec<Uuid> {
        let picks = self.sent.iter().filter(|s| s.kind == "pick");
        picks.map(|s| s.robot).collect()
    }

    /// The notes on the timeline that the order's work was given out again, by their params.
    pub(super) fn notes(&self) -> Vec<BTreeMap<String, String>> {
        noted_of_order(&self.core, "order_given_again")
    }

    /// The fleet started anew on what the ledger holds, the robots as they are.
    pub(super) fn restarts(&mut self) {
        let inputs: Vec<RobotInput> = self.bots.iter_mut().map(Bot::input).collect();
        let kept = through_the_ledger(&self.core, &inputs);
        let mut core = core_of(LadenCancel::AcceptHold, false);
        core.set_host(Box::new(self.host.clone()));
        core.restore(kept);
        self.core = core;
    }
}
