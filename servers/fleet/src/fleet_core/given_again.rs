//! Work that broke off before its payload was taken on: it goes out again, to another robot
//! while one can do it, and its order ends only once that is no use. See ADR-116.

use std::collections::{BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::views::KeptFromWork;
use super::{
    Alarm, AlarmGrade, AlarmRecovery, BTreeMap, Capabilities, CapabilityId, EndReason, FleetCore,
    Mission, MissionId, MissionState, NAVIGATE, OrderId, OrderIntent, PayloadJudgement,
    PayloadPlace, ProbeEvent, ReportedAlarm, RobotInput, RobotTaskEvent, StepKind, Task, TaskId,
    TaskState, Uuid, alarm_params,
};

/// Work of an order that broke off before its payload was taken on goes out again: `times`, how
/// often that was so by now, the `robot` that had it last and the `reason` it broke off for.
const GIVEN_AGAIN_CODE: &str = "order_given_again";

/// The reason noted for work given out again because its robot kept refusing the rest of it.
/// Any other is an [`EndReason`]'s code.
const REFUSED: &str = "dispatch_refused";

/// Why the work of a robot taken off the roster failed.
const GONE: &str = "its robot was taken off the roster and is not heard";

/// The robots that fail one work before that is laid to the place: no more are sent there.
const ROBOTS_AT_MOST: usize = 2;

/// The failures of one work before it is reported, where one robot alone can do it.
const FAILURES_AT_MOST: usize = 3;

/// How long a robot that breaks a work off waits before it has that again (sim ms), doubling
/// each time a robot of it is to wait, up to [`WAIT_MAX_MS`].
const WAIT_FIRST_MS: u64 = 30_000;
const WAIT_MAX_MS: u64 = 5 * 60 * 1000;

/// How often a work is given out again before a person is told of it.
const TIMES_TOLD_AFTER: u32 = 3;

/// Alarm code standing on an order whose work was given out again [`TIMES_TOLD_AFTER`] times,
/// for whatever reasons: `times`, the `robot` it broke off at last and the `reason` say where to
/// look. The order goes on, as robots that forget work or do not come back say nothing against
/// it, but without this it could do so for good with nobody told. Lets go once a drive of the
/// work is done, or its order ends.
const KEEPS_BREAKING_OFF_CODE: &str = "order_keeps_breaking_off";

/// Alarm code standing on an order that waits for the robot it names, which is not on the
/// roster and not heard: nothing else says so of a robot nobody expects.
const ROBOT_ABSENT_CODE: &str = "order_robot_absent";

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
    /// The robots that broke it off or keep refusing it: none of them has it while another can
    /// do it. Not one the fleet stopped, which did nothing against it.
    left_out: BTreeSet<Uuid>,
    /// The robots that had it and let it go. One of them names its mission on, and does not
    /// have it for that.
    let_go: BTreeSet<Uuid>,
    /// The robot that waits before it has the work again, and which such wait of the work it is, the first being 1.
    waits: Option<(Uuid, u32)>,
    /// When it began to wait (sim ms), or this run of the fleet read that back.
    #[serde(skip)]
    waits_since_ms: u64,
}

/// One failure of a work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Failure {
    robot: Uuid,
    task: Uuid,
}

/// What a break-off means for the robot it came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Then {
    /// It did nothing against the work: the fleet stopped it.
    NothingToIt,
    /// It is left out of the work while another can do it.
    LeftOut,
    /// So it is, and waits before it has the work again.
    Waits,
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

    /// The robot that is yet to wait before it has it again.
    fn waiting(&self, now_ms: u64) -> Option<Uuid> {
        let (robot, nth) = self.waits?;
        let wait_ms = WAIT_FIRST_MS << nth.saturating_sub(1).min(8);
        let waited_ms = now_ms.saturating_sub(self.waits_since_ms);
        (waited_ms < wait_ms.min(WAIT_MAX_MS)).then_some(robot)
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
        if cause == EndReason::EmergencyStop && self.is_stopped(robot) {
            self.go_out_again(mission, robot, &cause.code(), Then::NothingToIt);
            return true;
        }
        if said || cause == EndReason::CircuitBreaker {
            let task = self.failed_task_of(mission);
            let given = self.given_again.entry(mission).or_default();
            given.failures.push(Failure { robot, task });
            if given.is_used_up() {
                let failures = given.failures.iter().map(|f| (f.robot, f.task));
                self.failures_forgiven.extend(failures);
                return false;
            }
        }
        self.go_out_again(mission, robot, &cause.code(), Then::Waits);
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

    /// Lets `mission`, whose payload stands at its pickup, go out from its start: to any robot,
    /// or to the one its order names. It broke off at `robot` for `reason`, which has `then` for
    /// that robot.
    fn go_out_again(&mut self, mission: MissionId, robot: Uuid, reason: &str, then: Then) {
        self.put_back(mission);
        let named = self.named_missions.contains(&mission);
        if !named {
            self.mission_robot.remove(&mission);
            self.kept_for_robot.remove(&mission);
        }
        let now = self.clock.sim_time_ms();
        let given = self.given_again.entry(mission).or_default();
        given.times += 1;
        given.last = Some((robot, reason.to_owned()));
        if !named {
            given.let_go.insert(robot);
            if then != Then::NothingToIt {
                given.left_out.insert(robot);
            }
        }
        if then == Then::Waits {
            let before = given.waits.map_or(0, |(_, nth)| nth);
            given.waits = Some((robot, before + 1));
            given.waits_since_ms = now;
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

    /// Ends the wait of `mission` for a robot that was taken off the roster and is not heard any
    /// more, where its payload is not known to be aboard: given out again, or reported where the
    /// work may not be done anew. Not begun, or its first drive let go to go out again, it is
    /// any robot's as it is. Work an order names a robot for waits for that one, on the roster
    /// or not.
    pub(super) fn end_wait_for_a_robot_gone(&mut self, mission: MissionId, inputs: &[RobotInput]) {
        let robot = self.mission_robot.get(&mission).copied();
        let waits = self.missions.of_id(mission).is_some_and(|m| {
            let mut tasks = m.dag().tasks().iter();
            !Self::updates_software(m)
                && !tasks.any(|t| self.sent_unanswered(t.id().as_uuid()).is_some())
        });
        if !waits
            || self.named_missions.contains(&mission)
            || self.orders.record_of_mission(mission).is_none()
        {
            return;
        }
        if self.missions.of_id(mission).is_some_and(Self::under_way) {
            self.end_unclaimed_mission(mission, robot, inputs, GONE);
        } else {
            tracing::warn!(%mission, ?robot, "a robot taken off the roster is not heard any more: work it had not begun is offered again");
            self.mission_robot.remove(&mission);
            self.kept_for_robot.remove(&mission);
        }
    }

    /// The robot of `mission`, taken off the roster and not heard on its way to where people load
    /// it: they may have by now, and only it could say.
    pub(super) fn may_be_loaded_unheard(&self, mission: MissionId) -> Option<Uuid> {
        let robot = *self.mission_robot.get(&mission)?;
        let intent = &self
            .orders
            .record_of_mission(mission)?
            .order()
            .spec()
            .intent;
        let live = self.missions.of_id(mission)?;
        let gone = self.taken_off.contains_key(&robot);
        let people_load_it = !matches!(intent, OrderIntent::Move { .. })
            && !Self::updates_software(live)
            && !crate::payload_hold::hands_over(live);
        (gone && people_load_it && Self::under_way(live)).then_some(robot)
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
            self.go_out_again(id, robot, REFUSED, Then::LeftOut);
        }
    }

    /// Judges anew which robots are kept off which work ([`Self::kept_off`]): those left out of
    /// it while another can do it, and one that broke it off until it has waited.
    pub(super) fn judge_left_out(&mut self, inputs: &[RobotInput]) {
        self.kept_off.clear();
        self.all_but.clear();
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
            let still = given.waiting(now);
            let mut off = given.left_out.clone();
            off.retain(|robot| another || still == Some(*robot));
            if !off.is_empty() {
                kept_off.insert(*id, off);
            }
        }
        let robots = kept_off.values().flatten().copied();
        self.all_but = robots.map(|robot| (robot, all_but(robot))).collect();
        self.kept_off = kept_off;
    }

    /// The robots that take work now, or once what they do is done, with what each can do: as
    /// work is given ([`Self::kept_from_work`]), but for what passes by itself.
    fn fit_for_work(&self, inputs: &[RobotInput]) -> Vec<(Uuid, Capabilities)> {
        let (docks, payloads) = (self.wanted_docks(), self.wanted_payloads());
        let (carrying, begun) = (self.carrying_robots(), self.robots_begun());
        let puts_down = self.robots_left_empty();
        let fit = inputs.iter().filter(|i| {
            let robot = i.robot_id;
            let on_something = match self.kept_from_work(i, false, &carrying, &begun) {
                None => i.reported_executing.is_some(),
                Some(KeptFromWork::UntilDone) => true,
                Some(KeptFromWork::Carrying) if puts_down.contains(&robot) => true,
                Some(KeptFromWork::Carrying | KeptFromWork::Standing) => return false,
            };
            // What it says of itself holds beside its work, which is all else that has it not
            // available. An alarm that refuses work stands on past that.
            !i.silent
                && i.heard
                && i.localized
                && i.automatic
                && i.reported_fault.is_clear()
                && !i.reported_alarms.iter().any(ReportedAlarm::refuses_work)
                && !self.kept_stopped.keeps(robot)
                && (i.available || on_something)
        });
        fit.map(|i| (i.robot_id, self.work_capabilities(i, &docks, &payloads)))
            .collect()
    }

    /// The robots whose work, as it stands, ends with nothing aboard them.
    fn robots_left_empty(&self) -> HashSet<Uuid> {
        let mut empty = HashMap::new();
        for mission in &self.missions {
            let id = mission.id();
            let waits = self.held.contains_key(&id) || self.withdrawn.contains_key(&id);
            let robot = self.mission_robot.get(&id);
            let Some(robot) = robot.filter(|_| !waits && !mission.state().is_terminal()) else {
                continue;
            };
            if crate::payload_hold::hands_over(mission) {
                empty.insert(*robot, !crate::payload_hold::ends_laden(mission));
            } else if Self::under_way(mission) && !self.known_or_read_laden(*robot) {
                empty.entry(*robot).or_insert(true);
            }
        }
        empty.retain(|_, empty| *empty);
        empty.into_keys().collect()
    }

    /// Whether a robot of `fit` that is none of `left_out` can do `mission`. Not while no way
    /// leads to its place from those asked, nor while one of `left_out` stands in that way with
    /// nowhere to go: none of them may ever come there.
    fn another_can(
        &self,
        mission: MissionId,
        left_out: &BTreeSet<Uuid>,
        fit: &[(Uuid, Capabilities)],
    ) -> bool {
        let Some(mission) = self.missions.of_id(mission) else {
            return false;
        };
        let mut tasks = mission.dag().tasks().iter().map(|t| t.id().as_uuid());
        let in_the_way = |task: &Uuid| {
            let behind = self.behind_idle.get(task);
            behind.is_some_and(|behind| behind.robots.iter().any(|r| left_out.contains(r)))
        };
        if tasks.any(|task| self.unroutable.contains(&task) || in_the_way(&task)) {
            return false;
        }
        let needs = self.needs_of(mission);
        fit.iter().any(|(robot, can)| {
            !left_out.contains(robot) && needs.iter().all(|need| can.has(need.as_str()))
        })
    }

    /// What only the robots not kept off `mission` can do, as capabilities it asks for: one for
    /// each that is kept off, which all but that one have. Asked for so, every part of the fleet
    /// that gives work goes by it.
    pub(super) fn not_kept_off(
        &self,
        mission: MissionId,
    ) -> impl Iterator<Item = CapabilityId> + '_ {
        let off = self.kept_off.get(&mission).into_iter().flatten();
        off.filter_map(|robot| self.all_but.get(robot).cloned())
    }

    /// Adds to `can`, what `robot` can do, what it has as none of those kept off some work
    /// ([`Self::not_kept_off`]).
    pub(super) fn add_work_not_kept_off(&self, can: &mut Capabilities, robot: Uuid) {
        let others = self.all_but.iter().filter(|(off, _)| **off != robot);
        can.entries.extend(others.map(|(_, name)| name.clone()));
    }

    /// Whether `task`, of a mission that names its robot, waits out that robot's break-off.
    pub(super) fn waits_out_break_off(&self, task: Uuid) -> bool {
        if self.given_again.is_empty() {
            return false;
        }
        let mission = self.mission_of_task(task);
        let mission = mission.filter(|m| self.named_missions.contains(m));
        let given = mission.and_then(|m| self.given_again.get(&m).map(|given| (m, given)));
        given.is_some_and(|(mission, given)| {
            given.waiting(self.clock.sim_time_ms()).is_some()
                && !self.missions.of_id(mission).is_some_and(Self::under_way)
        })
    }

    /// Whether `robot` let `mission` go, or keeps refusing it, and has not taken it since.
    pub(super) fn has_let_go(&self, mission: MissionId, robot: Uuid) -> bool {
        let given = self.given_again.get(&mission);
        given.is_some_and(|g| g.let_go.contains(&robot) || g.left_out.contains(&robot))
    }

    /// Whether `robot` broke the mission of `task` off and is yet to wait before it may have it
    /// again: taken back for it, the work would wait for it still.
    pub(super) fn waits_for_work_again(&self, task: Uuid, robot: Uuid) -> bool {
        let mission = self.mission_of_task(task);
        let given = mission.and_then(|m| self.given_again.get(&m));
        given.is_some_and(|given| given.waiting(self.clock.sim_time_ms()) == Some(robot))
    }

    /// Notes that `robot` took `mission`: it is that robot's as any work is.
    pub(super) fn note_taken_again(&mut self, mission: MissionId, robot: Uuid) {
        if let Some(given) = self.given_again.get_mut(&mission) {
            given.left_out.remove(&robot);
            given.let_go.remove(&robot);
        }
    }

    /// Stands [`KEEPS_BREAKING_OFF_CODE`] and [`ROBOT_ABSENT_CODE`] on the orders they are true
    /// of, and lets them down on the others.
    pub(super) fn signal_work_not_done(&mut self, inputs: &[RobotInput]) {
        let now = self.clock.sim_time_ms();
        let mut standing: BTreeMap<(&'static str, String), Alarm> = BTreeMap::new();
        for (mission, given) in &self.given_again {
            let gets_on = |m: &Mission| {
                let mut tasks = m.dag().tasks().iter();
                tasks.any(|t| t.state() == TaskState::Completed)
            };
            let Some((robot, reason)) = given.last.as_ref().filter(|_| {
                given.times >= TIMES_TOLD_AFTER && self.is_open(*mission, |m| !gets_on(m))
            }) else {
                continue;
            };
            let Some(record) = self.orders.record_of_mission(*mission) else {
                continue;
            };
            let (order, times) = (record.external_id(), given.times);
            let alarm = Alarm::new(
                KEEPS_BREAKING_OFF_CODE,
                AlarmGrade::Warning,
                format!(
                    "The work of order {order} broke off {times} times before its payload was taken on, and is given out again — check the robot it broke off at last"
                ),
                record.order().id().to_string(),
                now,
            );
            let params = alarm_params([
                ("order", order.to_owned()),
                ("times", times.to_string()),
                ("robot", robot.to_string()),
                ("reason", reason.clone()),
            ]);
            standing.insert(
                (KEEPS_BREAKING_OFF_CODE, alarm.source.clone()),
                alarm.with_params(params),
            );
        }
        for (mission, robot) in self.waits_for_robots_absent(inputs) {
            let Some(record) = self.orders.record_of_mission(mission) else {
                continue;
            };
            let order = record.external_id();
            let alarm = Alarm::new(
                ROBOT_ABSENT_CODE,
                AlarmGrade::Warning,
                format!(
                    "Order {order} waits for the robot it names, which is not on the roster and not heard — put the robot back on the roster, or withdraw the order"
                ),
                record.order().id().to_string(),
                now,
            );
            let params = alarm_params([("order", order.to_owned()), ("robot", robot.to_string())]);
            standing.insert(
                (ROBOT_ABSENT_CODE, alarm.source.clone()),
                alarm.with_params(params),
            );
        }
        let stale: Vec<(&'static str, String)> = self
            .alarms
            .active_alarms()
            .filter_map(|a| {
                let codes = [KEEPS_BREAKING_OFF_CODE, ROBOT_ABSENT_CODE];
                let code = codes.into_iter().find(|code| a.code.as_str() == *code)?;
                Some((code, a.source.clone()))
            })
            .filter(|of| !standing.contains_key(of))
            .collect();
        for (code, source) in stale {
            self.stand_alarm(code, &source, None);
        }
        for ((code, source), alarm) in standing {
            let alarm = alarm.with_recovery(AlarmRecovery::Auto);
            self.stand_alarm(code, &source, Some(alarm));
        }
    }

    /// Whether `mission` goes on, held for nobody and taken away by nobody, and is as `so` says.
    fn is_open(&self, mission: MissionId, so: impl Fn(&Mission) -> bool) -> bool {
        let live = self.missions.of_id(mission);
        live.is_some_and(|m| !m.state().is_terminal() && so(m))
            && !self.held.contains_key(&mission)
            && !self.withdrawn.contains_key(&mission)
    }

    /// The missions whose order names a robot that has been neither on the roster nor heard for
    /// the claim window, each with that robot. Before the hand-over there is no roster to go by.
    fn waits_for_robots_absent(&mut self, inputs: &[RobotInput]) -> Vec<(MissionId, Uuid)> {
        let input_of = |robot: Uuid| inputs.iter().find(|i| i.robot_id == robot);
        let absent = |mission: &MissionId| {
            let robot = *self.mission_robot.get(mission)?;
            let input = input_of(robot);
            let gone = input.is_none() || self.is_gone(robot, input);
            let waits = !self.awaiting_handover
                && gone
                && self.is_open(*mission, |m| !Self::updates_software(m));
            waits.then_some((*mission, robot))
        };
        let waiting: Vec<_> = self.named_missions.iter().filter_map(absent).collect();
        let now = self.clock.sim_time_ms();
        self.robot_absent_since
            .retain(|mission, _| waiting.iter().any(|(m, _)| m == mission));
        let mut long: Vec<(MissionId, Uuid)> = waiting
            .into_iter()
            .filter(|(mission, _)| {
                let since = *self.robot_absent_since.entry(*mission).or_insert(now);
                now.saturating_sub(since) >= self.claim_window_ms
            })
            .collect();
        long.sort_unstable_by_key(|(mission, _)| mission.as_uuid());
        long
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

    /// Has `robot` have broken the only mission off at `since` (sim ms).
    #[cfg(test)]
    pub(super) fn broke_off_at(&mut self, robot: Uuid, since: u64) {
        let mission = self.missions[0].id();
        let given = self.given_again.entry(mission).or_default();
        given.times += 1;
        given.left_out.insert(robot);
        given.waits = Some((robot, 1));
        given.waits_since_ms = since;
    }

    /// Takes back what a restart read of work given out again. A robot that is to wait before
    /// it has the work again waits that out anew.
    pub(super) fn restore_given_again(&mut self, rows: Vec<(MissionId, serde_json::Value)>) {
        for (mission, row) in rows {
            match serde_json::from_value::<GivenAgain>(row) {
                Ok(mut given) => {
                    given.waits_since_ms = self.clock.sim_time_ms();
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

/// The capability every robot but `robot` has ([`FleetCore::not_kept_off`]).
fn all_but(robot: Uuid) -> CapabilityId {
    CapabilityId::new(format!("all_but:{robot}"))
}

#[cfg(test)]
mod tests;
