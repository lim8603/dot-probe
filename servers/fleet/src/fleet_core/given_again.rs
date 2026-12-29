//! Work that broke off before its payload was taken on: it goes out again, to another robot
//! while one can do it, and its order ends only once that is no use. See ADR-116.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::{
    BTreeMap, Capabilities, CapabilityId, EndReason, FleetCore, Mission, MissionId, MissionState,
    NAVIGATE, OrderId, OrderIntent, PayloadJudgement, PayloadPlace, ProbeEvent, RobotFaultState,
    RobotInput, RobotTaskEvent, StepKind, Task, TaskId, TaskState, Uuid, alarm_params,
};

/// Work of an order that broke off before its payload was taken on goes out again: `times`, how
/// often that was so by now, the `robot` that had it last and the `reason` it broke off for.
const GIVEN_AGAIN_CODE: &str = "order_given_again";

/// The reason noted for work given out again because its robot kept refusing the rest of it.
/// Any other is an [`EndReason`]'s code.
const REFUSED: &str = "dispatch_refused";

/// The robots that fail one work before that is laid to the place: no more are sent there.
const ROBOTS_AT_MOST: usize = 2;

/// The failures of one work before it is reported, where one robot alone can do it.
const FAILURES_AT_MOST: usize = 3;

/// How long a robot waits after its first failure of a work before it has that again (sim ms),
/// doubling with each.
const WAIT_FIRST_MS: u64 = 30_000;

/// What the fleet keeps of work that broke off: how often it was given out again, who failed
/// it and who is left out of it. The ledger keeps it with the order, so the next run of the
/// fleet goes on counting.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct GivenAgain {
    times: u32,
    /// The robot it broke off at last, and why.
    last: Option<(Uuid, String)>,
    /// The failures that count, the oldest first. Work a robot forgot, never came back with
    /// or was stopped at by the fleet failed nowhere.
    failures: Vec<Failure>,
    /// The robots that broke it off or keep refusing it. None of them has it while another
    /// can do it, nor binds it by naming its mission.
    left_out: BTreeSet<Uuid>,
    /// When the last of `failures` came (sim ms), or this run of the fleet read them back.
    #[serde(skip)]
    failed_ms: u64,
}

/// One failure of a work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Failure {
    robot: Uuid,
    task: Uuid,
}

impl GivenAgain {
    /// Whether it is given out no more with one more failure, `robot`'s.
    fn is_the_last_for(&self, robot: Uuid) -> bool {
        self.with_robots(Some(robot)) >= ROBOTS_AT_MOST
            || self.failures.len() + 1 >= FAILURES_AT_MOST
    }

    fn is_used_up(&self) -> bool {
        self.with_robots(None) >= ROBOTS_AT_MOST || self.failures.len() >= FAILURES_AT_MOST
    }

    /// How many robots failed it, `one_more` counted in.
    fn with_robots(&self, one_more: Option<Uuid>) -> usize {
        let robots = self.failures.iter().map(|f| f.robot).chain(one_more);
        robots.collect::<BTreeSet<_>>().len()
    }

    /// Whether the robot that failed it last is yet to wait before it has it again.
    fn rests(&self, now_ms: u64) -> bool {
        let doubled = self.failures.len().saturating_sub(1);
        !self.failures.is_empty()
            && now_ms.saturating_sub(self.failed_ms) < WAIT_FIRST_MS << doubled.min(8)
    }
}

impl FleetCore {
    /// Gives `mission`, which broke off for `cause`, out again where its payload is known to
    /// stand at its pickup, and says whether that was all there is to do. Where it says no the
    /// caller ends the mission as it would any other: the payload may have moved, or the work
    /// failed too often. A fleet that stops ends it here for that.
    ///
    /// Every way a mission breaks off by itself asks this, so all go by one judgement.
    pub(super) fn give_again(&mut self, mission: MissionId, cause: EndReason) -> bool {
        let said = matches!(cause, EndReason::EmergencyStop | EndReason::TaskFailed);
        let Some(robot) = self.robot_yet_to_pick(mission, said) else {
            return false;
        };
        if self.stopping {
            // Given out again it would neither be cancelled, which a stop does once as it
            // begins, nor go out.
            self.put_back(mission);
            self.take_away_alone(mission, EndReason::SolutionStop);
            return true;
        }
        let stopped_by_fleet = cause == EndReason::EmergencyStop && self.is_stopped(robot);
        let failed = said || cause == EndReason::CircuitBreaker;
        if failed && !stopped_by_fleet {
            let task = self.failed_task_of(mission);
            let now = self.clock.sim_time_ms();
            let given = self.given_again.entry(mission).or_default();
            given.failures.push(Failure { robot, task });
            given.failed_ms = now;
            if given.is_used_up() {
                let failures = given.failures.iter().map(|f| (f.robot, f.task));
                self.failures_forgiven.extend(failures);
                return false;
            }
        }
        self.go_out_again(mission, robot, &cause.code());
        true
    }

    /// The robot of `mission`, where it is certain that the payload still stands at its
    /// pickup, or that there is none: no pick was sent, nothing but drives was, and neither
    /// the fleet nor the robot's sensor knows of a payload aboard. That a mission was not
    /// held says less: it is not either where its payload is at its destination.
    ///
    /// A transport with no pick has people load the robot where its first drive ends. That it
    /// did not come there only the robot can tell: one its work is taken from for its silence,
    /// or as it drives on, may be loaded by now. Such work is given again only where the robot
    /// `said` that its drive failed.
    fn robot_yet_to_pick(&self, id: MissionId, said: bool) -> Option<Uuid> {
        let mission = self.missions.of_id(id)?;
        let robot = *self.mission_robot.get(&id)?;
        let spec = self.orders.record_of_mission(id)?.order().spec();
        let otherwise_taken = self.held.contains_key(&id)
            || self.withdrawn.contains_key(&id)
            || self.redirects.contains_key(&id)
            || self.winding_up.contains_key(&id)
            || self.to_wait.contains(&id)
            || self.to_turn.contains(&id);
        if mission.state() != MissionState::Running
            || otherwise_taken
            || Self::updates_software(mission)
            || crate::payload_hold::starts_laden(mission)
            || self.known_or_read_laden(robot)
            || self.loads_read.get(&robot) == Some(&true)
        {
            return None;
        }
        let only_drove = mission.dag().tasks().iter().all(|t| {
            let task = t.id().as_uuid();
            self.sent_unanswered(task).is_none()
                && !self.handshake_failures.contains_key(&task)
                && (!t.went_out() || t.task_type() == NAVIGATE)
        });
        let picks = |step: &super::OrderStep| matches!(step.kind, StepKind::Pick | StepKind::Drop);
        let carries_nothing =
            matches!(spec.intent, OrderIntent::Move { .. }) && !spec.steps.iter().any(picks);
        let people_load_it = !crate::payload_hold::hands_over(mission);
        let untouched = || {
            let judged = crate::payload_hold::judge(mission, robot, &self.failed_unstarted);
            judged.judgement == PayloadJudgement::Absent
                && matches!(judged.at.place, PayloadPlace::Origin { .. })
        };
        let waits_there = || (said || !people_load_it) && untouched();
        (only_drove && (carries_nothing || waits_there())).then_some(robot)
    }

    /// Lets `mission`, whose payload stands at its pickup, go out from its start: to any robot
    /// but `robot`, which broke it off for `reason`, while another can do it, or to the one its
    /// order names.
    fn go_out_again(&mut self, mission: MissionId, robot: Uuid, reason: &str) {
        self.put_back(mission);
        let named = self.named_missions.contains(&mission);
        if !named {
            self.mission_robot.remove(&mission);
            self.kept_for_robot.remove(&mission);
        }
        let given = self.given_again.entry(mission).or_default();
        given.times += 1;
        given.last = Some((robot, reason.to_owned()));
        if !named {
            given.left_out.insert(robot);
        }
        let times = given.times;
        let Some(record) = self.orders.record_of_mission(mission) else {
            return;
        };
        let (order, external_id) = (record.order().id(), record.external_id().to_owned());
        tracing::warn!(%mission, %robot, reason, times, "work broke off before its payload was taken on: it is given out again");
        self.note_order_event(
            order,
            GIVEN_AGAIN_CODE,
            "Caution",
            format!(
                "The work of order {external_id} broke off before its payload was taken on and is given out again"
            ),
            alarm_params([
                ("order", external_id),
                ("times", times.to_string()),
                ("robot", robot.to_string()),
                ("reason", reason.to_owned()),
            ]),
        );
    }

    /// Puts every drive of `mission` that went out back to go out anew, those done as well: the
    /// next robot starts elsewhere, and after a restart nothing of the mission is under way.
    /// Each has a new name, so a robot that still names an old one is told to stop, and what it
    /// says of that ends nothing of the new.
    fn put_back(&mut self, mission: MissionId) {
        let bound = self.mission_robot.get(&mission).copied();
        let tasks = self
            .missions
            .of_id(mission)
            .map_or(&[][..], |m| m.dag().tasks());
        let out: Vec<(TaskId, Task)> = tasks
            .iter()
            .filter(|t| t.went_out())
            .map(|t| (t.id(), t.anew()))
            .collect();
        for (old, new) in out {
            let task = old.as_uuid();
            let robot = self.task_robot.remove(&task).or(bound);
            if let Some(robot) = robot {
                self.end_route(robot, task);
            }
            self.refusals.remove(&task);
            // First, or the new one is kept off what stood in the way of the old one's robot.
            self.forget_task_notes(task);
            self.replace_task(mission, old, new);
        }
        if let Some(unclaimed) = &mut self.unclaimed {
            unclaimed.missions.remove(&mission);
        }
    }

    /// The task `mission` broke off at.
    fn failed_task_of(&self, mission: MissionId) -> Uuid {
        let tasks = self.missions.of_id(mission).map(|m| m.dag().tasks().iter());
        let mut tasks = tasks.into_iter().flatten();
        tasks
            .find(|t| t.state() == TaskState::Failed)
            .map_or_else(Uuid::nil, |t| t.id().as_uuid())
    }

    /// Gives the work of `mission`, whose robot was taken off the roster and is not heard any
    /// more, out again where its payload stands at its pickup. Work an order names a robot for
    /// waits for that one, on the roster or not.
    pub(super) fn give_work_of_a_robot_gone(&mut self, mission: MissionId) {
        let under_way = self.missions.of_id(mission).is_some_and(Self::under_way);
        if !under_way
            || self.named_missions.contains(&mission)
            || self.robot_yet_to_pick(mission, false).is_none()
        {
            return;
        }
        self.fail_tasks_out(mission, "its robot was taken off the roster");
        self.give_again(mission, EndReason::RestoredUnclaimed);
    }

    /// Fails the tasks of `mission` that are out with a robot nothing more is awaited of, `why`
    /// being the text of it.
    pub(super) fn fail_tasks_out(&mut self, mission: MissionId, why: &str) {
        let tasks = self.missions.of_id(mission).map(|m| m.dag().tasks().iter());
        let out = tasks.into_iter().flatten().filter(|t| Self::is_out(t));
        let mut out: Vec<Uuid> = out.map(|t| t.id().as_uuid()).collect();
        out.sort_unstable();
        for task_uuid in out {
            if let Some(task) = self.find_task_mut(task_uuid) {
                task.reconcile_state(TaskState::Failed);
            }
            let Some(holder) = self.task_robot.remove(&task_uuid) else {
                continue;
            };
            let envelope = self.envelope();
            self.append(ProbeEvent::TaskFailed {
                envelope,
                task_id: task_uuid.to_string(),
                robot_id: holder.to_string(),
                error: why.into(),
            });
        }
    }

    /// Leaves `robot`, which has refused `task` for as long as its alarm takes, out of that work.
    /// What was begun goes out again from its start, but only where another robot can do it: the
    /// refusals of the only one add up to its alarm.
    pub(super) fn leave_out_refuser(&mut self, task: Uuid, robot: Uuid, inputs: &[RobotInput]) {
        let Some(mission) = self.mission_of(task) else {
            return;
        };
        let id = mission.id();
        if self.stopping
            || self.named_missions.contains(&id)
            || self.orders.record_of_mission(id).is_none()
            || Self::updates_software(mission)
            || crate::payload_hold::starts_laden(mission)
        {
            return;
        }
        if !self.mission_robot.contains_key(&id) {
            self.given_again
                .entry(id)
                .or_default()
                .left_out
                .insert(robot);
            return;
        }
        let mut left_out = self
            .given_again
            .get(&id)
            .map_or_else(BTreeSet::new, |given| given.left_out.clone());
        left_out.insert(robot);
        if self.robot_yet_to_pick(id, false) == Some(robot)
            && self.another_can(id, &left_out, &self.fit_for_work(inputs))
        {
            self.go_out_again(id, robot, REFUSED);
        }
    }

    /// Judges anew which robots are kept off which work ([`Self::kept_off`]): those left out of
    /// it while another can do it, and one that failed it until it has waited.
    pub(super) fn judge_left_out(&mut self, inputs: &[RobotInput]) {
        self.kept_off.clear();
        let waits = |id: &MissionId| {
            let mission = self.missions.of_id(*id);
            mission.is_some_and(|m| m.state() == MissionState::Running)
                && !self.mission_robot.contains_key(id)
                && !self.held.contains_key(id)
                && !self.withdrawn.contains_key(id)
        };
        let given = self.given_again.iter();
        let waiting: Vec<_> = given
            .filter(|(id, given)| !given.left_out.is_empty() && waits(id))
            .collect();
        if waiting.is_empty() {
            return;
        }
        let now = self.clock.sim_time_ms();
        let fit = self.fit_for_work(inputs);
        let mut kept_off = BTreeMap::new();
        for (id, given) in waiting {
            let another = self.another_can(*id, &given.left_out, &fit);
            let last = given.failures.last().filter(|_| given.rests(now));
            let mut off = given.left_out.clone();
            off.retain(|robot| another || last.is_some_and(|f| f.robot == *robot));
            if !off.is_empty() {
                kept_off.insert(*id, off);
            }
        }
        self.kept_off = kept_off;
    }

    /// The robots that take work now or once they are done with what they do, with what each can
    /// do. One that waits for a person takes none.
    fn fit_for_work(&self, inputs: &[RobotInput]) -> Vec<(Uuid, Capabilities)> {
        let (docks, payloads) = (self.wanted_docks(), self.wanted_payloads());
        let held = self.held_robots();
        let fit = inputs.iter().filter(|i| {
            !i.silent
                && i.heard
                && i.localized
                && i.automatic
                && !i.tripped
                && i.reported_fault == RobotFaultState::None
                && !held.contains(&i.robot_id)
                && self.robot_in_service(i)
                && self.takes_work(i.robot_id)
        });
        fit.map(|i| (i.robot_id, self.work_capabilities(i, &docks, &payloads)))
            .collect()
    }

    /// Whether a robot of `fit` that is none of `left_out` can do `mission`. While no way leads
    /// to its place from those asked, they do not count: none of them may ever come there.
    fn another_can(
        &self,
        mission: MissionId,
        left_out: &BTreeSet<Uuid>,
        fit: &[(Uuid, Capabilities)],
    ) -> bool {
        let Some(mission) = self.missions.of_id(mission) else {
            return false;
        };
        let mut tasks = mission.dag().tasks().iter();
        if tasks.any(|t| self.unroutable.contains(&t.id().as_uuid())) {
            return false;
        }
        let needs = self.needs_of(mission);
        fit.iter().any(|(robot, can)| {
            !left_out.contains(robot) && needs.iter().all(|need| can.has(need.as_str()))
        })
    }

    /// What only the robots not kept off `mission` can do, as a capability it asks for; `None`
    /// where none is kept off. Asked for so, every part of the fleet that gives work goes by it.
    pub(super) fn not_kept_off(&self, mission: MissionId) -> Option<CapabilityId> {
        let kept_off = self.kept_off.contains_key(&mission);
        kept_off.then(|| CapabilityId::new(taking(mission)))
    }

    /// Adds to `can`, what `robot` can do, the work it is not kept off
    /// ([`Self::not_kept_off`]).
    pub(super) fn add_work_not_kept_off(&self, can: &mut Capabilities, robot: Uuid) {
        for (mission, off) in &self.kept_off {
            if !off.contains(&robot) {
                can.add(taking(*mission));
            }
        }
    }

    /// Whether `task`, of a mission that names its robot, waits out that robot's failure.
    pub(super) fn waits_out_failure(&self, task: Uuid) -> bool {
        if self.given_again.is_empty() {
            return false;
        }
        let named = |m: &&Mission| self.named_missions.contains(&m.id()) && !Self::under_way(m);
        let mission = self.mission_of(task).filter(named);
        let given = mission.and_then(|m| self.given_again.get(&m.id()));
        given.is_some_and(|given| given.rests(self.clock.sim_time_ms()))
    }

    /// Whether `robot` broke `mission` off or refused it, and has not taken it since.
    pub(super) fn is_left_out(&self, mission: MissionId, robot: Uuid) -> bool {
        let given = self.given_again.get(&mission);
        given.is_some_and(|given| given.left_out.contains(&robot))
    }

    /// Notes that `robot` took `mission`: it is that robot's as any work is.
    pub(super) fn note_taken_again(&mut self, mission: MissionId, robot: Uuid) {
        if let Some(given) = self.given_again.get_mut(&mission) {
            given.left_out.remove(&robot);
        }
    }

    /// Whether the failure `input`'s robot reports now is the last of work that is then
    /// reported: a breaker it trips lets go again as that ends
    /// ([`Self::take_failures_forgiven`]).
    pub(super) fn fails_work_for_the_last_time(&self, input: &RobotInput) -> bool {
        input.task_events.iter().any(|event| {
            matches!(event, RobotTaskEvent::TaskFailed { .. })
                && self
                    .mission_of_task(event.task_id())
                    .and_then(|mission| self.given_again.get(&mission))
                    .is_some_and(|given| given.is_the_last_for(input.robot_id))
        })
    }

    /// The failures, each as its robot and task, of work that was reported since the last call
    /// because it failed too often. They are laid to the place, not to the robots: counted
    /// toward their circuit breakers, one bad place would take the robots out one by one.
    pub fn take_failures_forgiven(&mut self) -> Vec<(Uuid, Uuid)> {
        std::mem::take(&mut self.failures_forgiven)
    }

    /// What the alarm of `order`, which failed, says beside its name where its work was given
    /// out too often: how many `times` it was given out again, the `robots` that failed it, each
    /// once, and the `reason` of the last failure.
    pub(super) fn failed_too_often(
        &self,
        order: OrderId,
        reason: Option<EndReason>,
    ) -> BTreeMap<String, String> {
        let missions = self.orders.missions_of(order).iter();
        let mut given = missions.filter_map(|m| self.given_again.get(m));
        let Some(given) = given.rfind(|given| given.is_used_up()) else {
            return BTreeMap::new();
        };
        let mut robots: Vec<String> = Vec::new();
        for failure in &given.failures {
            let robot = failure.robot.to_string();
            if !robots.contains(&robot) {
                robots.push(robot);
            }
        }
        alarm_params([
            ("times", given.times.to_string()),
            ("robots", robots.join(", ")),
            ("reason", reason.map(EndReason::code).unwrap_or_default()),
        ])
    }

    /// How often the work of the order of `missions` was given out again, and where and why it
    /// broke off last; `None` for one that never was. Of several missions, the one it was so
    /// most often for.
    #[must_use]
    pub fn given_again(&self, missions: &[MissionId]) -> Option<crate::wire::GivenAgain> {
        let given = missions.iter().filter_map(|m| self.given_again.get(m));
        let given = given.max_by_key(|given| given.times)?;
        let (robot_id, reason) = given.last.clone()?;
        Some(crate::wire::GivenAgain {
            times: given.times,
            reason,
            robot_id,
        })
    }

    /// Has the next failure of the only mission be the last before its order is reported.
    #[cfg(test)]
    pub(super) fn on_its_last_try(&mut self) {
        let mission = self.missions[0].id();
        let (robot, task) = (Uuid::nil(), Uuid::nil());
        let given = self.given_again.entry(mission).or_default();
        given.failures = vec![Failure { robot, task }];
    }

    /// Takes back what a restart read of work given out again. A robot that is to wait before
    /// it has the work again waits that out anew.
    pub(super) fn restore_given_again(&mut self, rows: Vec<(MissionId, serde_json::Value)>) {
        for (mission, row) in rows {
            match serde_json::from_value::<GivenAgain>(row) {
                Ok(mut given) => {
                    given.failed_ms = self.clock.sim_time_ms();
                    self.given_again.entry(mission).or_insert(given);
                }
                Err(e) => tracing::warn!(
                    %mission,
                    "order ledger: how often the work was given out again is unreadable, it is counted anew: {e}"
                ),
            }
        }
    }

    /// What a robot must be able to do for the whole of `mission`, whichever of it is done.
    pub(super) fn needs_of(&self, mission: &Mission) -> Vec<CapabilityId> {
        let asked = mission.dag().tasks().iter();
        let asked = asked.flat_map(|t| t.required_capabilities().iter().cloned());
        let of_places = self.mission_pio(mission).into_iter().map(CapabilityId::new);
        let docks = self.mission_docks(mission).into_iter();
        asked
            .chain(of_places)
            .chain(docks.map(CapabilityId::new))
            .chain(self.mission_payload(mission).map(CapabilityId::new))
            .collect()
    }
}

/// The capability that stands for taking `mission` ([`FleetCore::not_kept_off`]).
fn taking(mission: MissionId) -> String {
    format!("take_mission:{mission}")
}

#[cfg(test)]
mod tests;
