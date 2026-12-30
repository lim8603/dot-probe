//! Work taken away whose robot has yet to say what became of it: an order ends only once
//! no robot may still be doing it.
//!
//! That a cancel went out, or was taken, does not say the robot stopped. Until the robot
//! says how the task ended, or is heard to be without it, it may finish the task and have
//! the payload put on it, and an order ended before that would say the payload is where it
//! no longer is. See ADR-034 and ADR-035.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{
    AlarmCode, CancelKind, EndReason, Ending, FleetCore, HOLD_RESEND_EVERY_MS, HashSet,
    HeldOutcome, Hold, Interrupt, InterruptIntent, Located, Mission, MissionId, OrderId,
    PayloadJudgement, RobotInput, RobotTaskEvent, Task, TaskId, TaskState, capability, order_alarm,
    stands_still,
};
use crate::order_manager::OrderRecord;
use crate::place_check::PlaceMotion;
use crate::wire::CancelWaitsFor;

/// A mission the fleet took away while a robot may have had some of it. Its order stays
/// open and nothing more of it goes out.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Withdrawn {
    /// Why, which is what the order ends for.
    cause: EndReason,
    /// The mission ends by itself and its order by what its other missions come to; not
    /// the order with it.
    #[serde(default)]
    alone: bool,
    /// The upstream has withdrawn the order since: carried out with this, and not to be
    /// again.
    #[serde(default)]
    upstream_too: bool,
    /// The tasks a robot may still have.
    out: BTreeMap<Uuid, Out>,
    /// A robot that may have had a task left the roster and never said what became of it:
    /// where the payload is, is not known.
    #[serde(default)]
    unsaid: bool,
}

/// A task taken away that `robot` may still have.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Out {
    robot: Uuid,
    /// The robot said it started it.
    #[serde(default)]
    started: bool,
    /// When (sim ms) the robot was last told to stop it; `None` if not since it was last
    /// not heard.
    #[serde(skip)]
    told_ms: Option<u64>,
    /// Since when (sim ms) the robot is heard without it.
    #[serde(skip)]
    without_since_ms: Option<u64>,
}

/// A robot that drives, or did just now, with no word of any work the fleet has for it.
#[derive(Debug, Clone, Copy)]
pub(super) struct UnsaidDrive {
    /// Since when (sim ms).
    since: u64,
    /// When (sim ms) it was last heard to drive so.
    last: u64,
    /// Since when (sim ms) its speed alone says so, its place staying.
    by_speed: u64,
}

impl UnsaidDrive {
    /// Whether for `window` ms its speed alone has said that it drives.
    const fn by_speed_alone(&self, window: u64) -> bool {
        self.last.saturating_sub(self.by_speed) >= window
    }
}

/// What a robot is heard to say of a task taken away from it.
enum Heard {
    /// Nothing that settles it.
    Nothing,
    /// It is on it, or may be.
    OnIt,
    /// It does not have it.
    WithoutIt,
    /// It is off the roster and not heard: it never will say.
    NeverMore,
}

impl FleetCore {
    /// Takes `missions` away for `cause` if a robot may have any of them: a task is out
    /// with it, or was sent and is unanswered. Returns the cancels to deliver, or `None`
    /// where no robot has anything and the caller may end the work at once. One waited for
    /// already stays as it is.
    ///
    /// [`Self::settle_withdrawals`] ends them once every robot has said what became of its
    /// task, their order with them.
    pub(super) fn wait_for_robots(
        &mut self,
        missions: &[MissionId],
        cause: EndReason,
    ) -> Option<Vec<InterruptIntent>> {
        self.wait_for(missions, cause, false)
    }

    /// Takes `mission` away for `cause` and leaves its order to its other missions: it waits
    /// for its robot as in [`Self::wait_for_robots`], or ends at once where no robot may
    /// have any of it. Returns the cancels to deliver.
    pub(super) fn take_away_alone(
        &mut self,
        mission: MissionId,
        cause: EndReason,
    ) -> Vec<InterruptIntent> {
        if let Some(waits) = self.wait_for(&[mission], cause, true) {
            return waits;
        }
        self.end_at_once(mission, cause)
    }

    fn end_at_once(&mut self, mission: MissionId, cause: EndReason) -> Vec<InterruptIntent> {
        self.note_ending(mission, cause);
        let pairs = self.withdraw_mission(mission).unwrap_or_default();
        pairs.into_iter().map(|(r, t)| cancel(r, t)).collect()
    }

    /// The upstream withdrew the order of `missions`: those that wait for their robots
    /// already carry that out as well.
    pub(super) fn note_withdrawn_upstream(&mut self, missions: &[MissionId]) {
        for mission in missions {
            if let Some(withdrawn) = self.withdrawn.get_mut(mission) {
                withdrawn.upstream_too = true;
            }
        }
    }

    /// Has the cancels of `mission`, taken away with nowhere to deliver them from, go out
    /// as the next tick settles it.
    pub(super) fn tell_as_it_settles(&mut self, mission: MissionId) {
        let out = self.withdrawn.get_mut(&mission);
        for out in out.into_iter().flat_map(|w| w.out.values_mut()) {
            out.told_ms = None;
        }
    }

    fn wait_for(
        &mut self,
        missions: &[MissionId],
        cause: EndReason,
        alone: bool,
    ) -> Option<Vec<InterruptIntent>> {
        let mut live = self.live_of(missions);
        live.retain(|m| !self.held.contains_key(m));
        if !live.iter().any(|m| self.may_be_had(*m)) {
            return None;
        }
        let now = self.clock.sim_time_ms();
        let mut interrupts = Vec::new();
        for mission in live {
            if self.withdrawn.contains_key(&mission) {
                continue;
            }
            let mut withdrawn = Withdrawn {
                cause,
                alone,
                upstream_too: false,
                out: BTreeMap::new(),
                unsaid: false,
            };
            let bound = self.mission_robot.get(&mission).copied();
            let mut routes = Vec::new();
            for (task, robot, started) in self.stop_tasks_out(mission) {
                // A robot that tells its own work is bound to no task after a restart
                // before it is heard; the mission names it.
                let Some(robot) = robot.or(bound) else {
                    withdrawn.unsaid = true;
                    continue;
                };
                routes.push((robot, task));
                if self.read_back.contains_key(&task) {
                    self.await_word_of(robot);
                }
                let out = Out {
                    robot,
                    started,
                    told_ms: Some(now),
                    without_since_ms: None,
                };
                withdrawn.out.insert(task, out);
                interrupts.push(cancel(robot, task));
            }
            if let Some(unclaimed) = &mut self.unclaimed {
                unclaimed.missions.remove(&mission);
            }
            tracing::info!(%mission, ?cause, out = withdrawn.out.len(), "work taken away: its order waits for the robot's word");
            self.withdrawn.insert(mission, withdrawn);
            // Only now: the way each may drive is kept by the work it may still have.
            for (robot, task) in routes {
                self.end_route(robot, task);
            }
        }
        Some(interrupts)
    }

    /// Whether `input`'s robot may be doing work it leaves out: it moves, and names none
    /// the fleet has for it. What it does not say is then no word that it is off the work;
    /// it is once the robot stands.
    ///
    /// Every judgement that takes work from a robot for its silence asks this first, so
    /// none hands the work on, ends its order or lets its way go while another waits.
    ///
    /// One whose place has stayed while its speed alone says it moves, for the window that
    /// takes lost work for lost, stands: its speed is wrong, and nothing else would ever
    /// say so. One whose place moves or does not tell is waited for as long as it does:
    /// the watch on a robot that moves on its own tells it to stand and calls a person
    /// ([`Self::drives_unsaid_for_long`]).
    pub(super) fn may_work_unsaid(&self, input: &RobotInput) -> bool {
        let stays = !place_moves(input)
            && self
                .unsaid_drives
                .get(&input.robot_id)
                .is_some_and(|drive| drive.by_speed_alone(self.lost_work_window_ms));
        !stays && self.moves_unsaid(input)
    }

    /// Whether `input`'s robot moves, by its place or its speed, and names no work the
    /// fleet has for it.
    fn moves_unsaid(&self, input: &RobotInput) -> bool {
        let of_the_fleets = |task| self.reported_task_variant(input.robot_id, task).is_none();
        (!stands_still(input) || place_moves(input)) && !input.said_on().is_some_and(of_the_fleets)
    }

    /// Notes which robots of `inputs` drive with no word of any work of the fleet's (see
    /// [`Self::moves_unsaid`]). One that stops is noted until it has stood for the window
    /// that takes lost work for lost.
    pub(super) fn note_unsaid_drives(&mut self, inputs: &[RobotInput]) {
        let now = self.clock.sim_time_ms();
        for input in inputs {
            let robot = input.robot_id;
            let heard = input.heard && !input.silent;
            let moves = heard && self.moves_unsaid(input);
            if moves {
                let new = UnsaidDrive {
                    since: now,
                    last: now,
                    by_speed: now,
                };
                self.unsaid_drives.entry(robot).or_insert(new).last = now;
            } else if heard && input.said_on().is_some() {
                self.unsaid_drives.remove(&robot);
            }
            let by_speed = moves && !place_moves(input) && input.place_now().is_some();
            if let Some(drive) = self.unsaid_drives.get_mut(&robot).filter(|_| !by_speed) {
                drive.by_speed = now;
            }
        }
        let window = self.lost_work_window_ms;
        self.unsaid_drives
            .retain(|_, drive| now.saturating_sub(drive.last) < window);
    }

    /// Whether `robot` drives with no word of its work, or has not stood since for the
    /// window that takes lost work for lost. One whose speed alone has said so for as long
    /// stood (see [`Self::may_work_unsaid`]).
    pub(super) fn drove_unsaid(&self, robot: Uuid) -> bool {
        let window = self.lost_work_window_ms;
        let drive = self.unsaid_drives.get(&robot);
        drive.is_some_and(|drive| !drive.by_speed_alone(window))
    }

    /// Whether `robot` has driven with no word of its work for longer than any drive is
    /// left unsaid by a slip: for the watch on a robot that moves on its own, it has none.
    /// Else one that never stands would keep its work, and no person would hear of it.
    pub(super) fn drives_unsaid_for_long(&self, robot: Uuid) -> bool {
        let drive = self.unsaid_drives.get(&robot);
        drive.is_some_and(|d| d.last.saturating_sub(d.since) >= self.lost_work_window_ms)
    }

    /// Whether a robot heard may still drive the way it was let drive for `task`, though it
    /// does not name the task: an order waits for its word of it, or the robot `moves` with
    /// no word of its work and the task is out with it, was called off, or was replaced.
    pub(super) fn may_drive_unsaid(&self, task: Uuid, moves: bool) -> bool {
        let undone = |t: &Task| Self::is_out(t) || t.state() == TaskState::Cancelled;
        let may_have_it = || self.find_task(task).is_some_and(undone) || self.was_replaced(task);
        self.is_withdrawn_out(task) || moves && may_have_it()
    }

    /// Those of `missions` that have not ended.
    pub(super) fn live_of(&self, missions: &[MissionId]) -> Vec<MissionId> {
        let live = |m: &&MissionId| {
            let mission = self.missions.of_id(**m);
            mission.is_some_and(|m| !m.state().is_terminal())
        };
        missions.iter().filter(live).copied().collect()
    }

    /// Whether a robot may have any of `mission`.
    pub(super) fn may_be_had(&self, mission: MissionId) -> bool {
        if let Some(withdrawn) = self.withdrawn.get(&mission) {
            return !withdrawn.out.is_empty();
        }
        self.missions.of_id(mission).is_some_and(|mission| {
            mission.dag().tasks().iter().any(|t| {
                let task = t.id().as_uuid();
                Self::is_out(t) && !self.is_update_hold(task)
                    || self.sent_unanswered(task).is_some()
            })
        })
    }

    /// Cancels the tasks of `mission` that are out, those whose answer is still to come
    /// among them. Returns each with the robot it is known to be out with and whether that
    /// robot started it.
    pub(super) fn stop_tasks_out(&mut self, mission: MissionId) -> Vec<(Uuid, Option<Uuid>, bool)> {
        self.count_unanswered_as_sent(mission);
        let Some(live) = self.missions.of_id_mut(mission) else {
            return Vec::new();
        };
        let tasks = live.dag().tasks().iter();
        let out: Vec<(TaskId, bool)> = tasks
            .filter(|t| Self::is_out(t))
            .map(|t| (t.id(), t.state() == TaskState::InProgress))
            .collect();
        for (task, _) in &out {
            if let Some(task) = live.dag_mut().task_mut(*task) {
                let _ = task.cancel();
            }
        }
        let mut stopped = Vec::new();
        for (task, started) in out {
            let task = task.as_uuid();
            self.forget_cancels(task);
            let taken = self.task_robot.remove(&task);
            stopped.push((task, taken.or_else(|| self.sent_unanswered(task)), started));
        }
        stopped
    }

    /// Whether every mission of `missions` that has not ended waits for its robot, and one
    /// at least does.
    pub(super) fn all_withdrawn(&self, missions: &[MissionId]) -> bool {
        let live = self.live_of(missions);
        !live.is_empty() && live.iter().all(|m| self.withdrawn.contains_key(m))
    }

    /// What `record`'s order waits for where it was cancelled and has not ended: the robots
    /// that may still have some of it. `None` for any other.
    #[must_use]
    pub fn cancel_waits_for(&self, record: &OrderRecord) -> Option<CancelWaitsFor> {
        if record.order().state().is_terminal() || !self.all_withdrawn(record.missions()) {
            return None;
        }
        let missions = record.missions().iter();
        let withdrawn: Vec<&Withdrawn> = missions.filter_map(|m| self.withdrawn.get(m)).collect();
        let cause = withdrawn.first()?.cause.code();
        let robots = withdrawn.iter().flat_map(|w| w.out.values());
        let robots: BTreeSet<Uuid> = robots.map(|out| out.robot).collect();
        Some(CancelWaitsFor {
            cause,
            robot_ids: robots.into_iter().collect(),
        })
    }

    /// Whether every task of `mission` is done, none of them cancelled.
    pub(super) fn is_done(mission: &Mission) -> bool {
        let mut tasks = mission.dag().tasks().iter();
        tasks.all(|t| t.state() == TaskState::Completed)
    }

    /// The robots that may still have work taken away, in no order.
    pub(super) fn robots_withdrawn_from(&self) -> impl Iterator<Item = Uuid> {
        let out = self.withdrawn.values().flat_map(|w| w.out.values());
        out.map(|out| out.robot)
    }

    /// The missions that wait for their robots for being overdue.
    pub(super) fn overdue_withdrawn(&self) -> impl Iterator<Item = MissionId> {
        let all = self.withdrawn.iter();
        all.filter(|(_, w)| w.cause == EndReason::DeadlineExceeded)
            .map(|(mission, _)| *mission)
    }

    /// Whether `task` was taken away and its robot may still have it.
    pub(super) fn is_withdrawn_out(&self, task: Uuid) -> bool {
        self.withdrawn.values().any(|w| w.out.contains_key(&task))
    }

    /// Takes `event` if it is `robot`'s word of a task taken away, and says whether it was:
    /// how the task ended is the answer its order waits for.
    pub(super) fn take_withdrawn_event(&mut self, robot: Uuid, event: &RobotTaskEvent) -> bool {
        let task = event.task_id();
        match event {
            RobotTaskEvent::TaskStarted { .. } => {
                let mut withdrawn = self.withdrawn.values_mut();
                let out = withdrawn.find_map(|w| w.out.get_mut(&task));
                let Some(out) = out.filter(|out| out.robot == robot && !out.started) else {
                    return false;
                };
                out.started = true;
                self.note_task_started(task, robot);
                true
            }
            RobotTaskEvent::TaskCompleted { .. } => self.withdrawn_task_done(robot, task),
            RobotTaskEvent::TaskFailed { .. } => {
                let had = self.let_go_withdrawn(robot, task);
                if had {
                    tracing::info!(%robot, %task, "the robot let work taken away go");
                    self.bind_by_its_word(task, robot);
                    self.end_route(robot, task);
                }
                had
            }
            _ => false,
        }
    }

    /// Takes `robot`'s word that it finished `task`, and says whether it was one taken
    /// away: done is done, and what is left of its order is judged with it.
    pub(super) fn withdrawn_task_done(&mut self, robot: Uuid, task: Uuid) -> bool {
        if self
            .find_task(task)
            .is_none_or(|t| t.state() != TaskState::Cancelled)
        {
            return false;
        }
        let mission = self.mission_of_task(task);
        let Some(withdrawn) = mission.and_then(|m| self.withdrawn.get(&m)) else {
            return false;
        };
        let started = match withdrawn.out.get(&task) {
            Some(out) if out.robot != robot => return false,
            Some(out) => out.started,
            // Judged to be without it earlier in the tick, on the report that lists it done.
            None => false,
        };
        self.let_go_withdrawn(robot, task);
        if let Some(task) = self.find_task_mut(task) {
            task.reconcile_state(TaskState::Completed);
        }
        if !started {
            self.note_task_started(task, robot);
        }
        self.note_task_completed(task, robot);
        tracing::info!(%robot, %task, "the robot finished work taken away before it could stop it");
        self.bind_by_its_word(task, robot);
        self.end_route(robot, task);
        true
    }

    /// Notes that `robot` is gone and never said what became of `task`: an order that waits for
    /// its word ends with where its payload is not known.
    pub(super) fn never_hear_of_withdrawn(&mut self, robot: Uuid, task: Uuid) {
        for withdrawn in self.withdrawn.values_mut() {
            if withdrawn.out.get(&task).is_some_and(|o| o.robot == robot) {
                withdrawn.out.remove(&task);
                withdrawn.unsaid = true;
            }
        }
    }

    /// Notes that `robot` does not have `task` any more, or never had it. Returns whether
    /// an order waited for that.
    pub(super) fn let_go_withdrawn(&mut self, robot: Uuid, task: Uuid) -> bool {
        self.withdrawn.values_mut().any(|withdrawn| {
            let had = withdrawn.out.get(&task).is_some_and(|o| o.robot == robot);
            had && withdrawn.out.remove(&task).is_some()
        })
    }

    /// Tells each robot heard that may still have work taken away to stop it, again and
    /// again until it has, and ends the work no robot has any more by what the robots'
    /// words leave of it: held if the payload may be aboard by now, ended for its cause
    /// otherwise. Work whose last task turned out done is left to complete.
    pub(super) fn settle_withdrawals(&mut self, inputs: &[RobotInput]) -> Vec<InterruptIntent> {
        if self.withdrawn.is_empty() {
            return Vec::new();
        }
        let now = self.clock.sim_time_ms();
        let mut withdrawn = std::mem::take(&mut self.withdrawn);
        withdrawn.retain(|m, _| !self.live_of(&[*m]).is_empty());
        let mut interrupts = Vec::new();
        for work in withdrawn.values_mut() {
            let Withdrawn { out, unsaid, .. } = work;
            out.retain(|task, out| match self.hear_of(*task, out, inputs) {
                Heard::Nothing => true,
                Heard::OnIt => {
                    let due = |at: u64| now.saturating_sub(at) >= HOLD_RESEND_EVERY_MS;
                    if out.told_ms.is_none_or(due) {
                        out.told_ms = Some(now);
                        interrupts.push(cancel(out.robot, *task));
                    }
                    true
                }
                Heard::WithoutIt => {
                    tracing::info!(robot = %out.robot, %task, "the robot is heard without work taken away");
                    false
                }
                Heard::NeverMore => {
                    tracing::warn!(robot = %out.robot, %task, "a robot left the roster without saying what became of work taken away");
                    *unsaid = true;
                    false
                }
            });
        }
        self.withdrawn = withdrawn;
        // The last received first: what a drop puts down is told by what came before it,
        // which must not be gone yet.
        let settled: Vec<MissionId> = self
            .missions
            .iter()
            .rev()
            .filter(|m| {
                self.withdrawn
                    .get(&m.id())
                    .is_some_and(|w| w.out.is_empty())
            })
            .filter(|m| !Self::is_done(m))
            .map(Mission::id)
            .collect();
        for mission in settled {
            interrupts.extend(self.end_withdrawn(mission));
        }
        interrupts
    }

    /// What `inputs` say of `task`, taken away from the robot of `out`.
    ///
    /// A robot heard without it and with no word of how it ended is taken not to have it
    /// after the window that takes lost work for lost ([`Self::watch_lost_work`]), or at
    /// once where it says it runs in another boot than it took the task in. Not while it
    /// may be doing the work and not say so ([`Self::may_work_unsaid`]). The window counts
    /// from where it stands, a robot told to stand for that
    /// ([`Self::watch_uncommanded`]) too.
    fn hear_of(&self, task: Uuid, out: &mut Out, inputs: &[RobotInput]) -> Heard {
        let now = self.clock.sim_time_ms();
        let for_ms = |since: u64| now.saturating_sub(since);
        let input = inputs.iter().find(|i| i.robot_id == out.robot);
        if self.is_gone(out.robot, input) {
            return Heard::NeverMore;
        }
        let Some(input) = input.filter(|i| i.heard && !i.silent) else {
            (out.told_ms, out.without_since_ms) = (None, None);
            return Heard::Nothing;
        };
        if input.said_on() == Some(task) || self.sent_unanswered(task).is_some() {
            out.without_since_ms = None;
            return Heard::OnIt;
        }
        if input.settling || self.may_work_unsaid(input) {
            out.without_since_ms = None;
            return Heard::Nothing;
        }
        let since = *out.without_since_ms.get_or_insert(now);
        let boot = input.handover.report.boot_id.as_ref();
        let booted_since = input.capabilities.has(capability::FULL_FIDELITY_STATE)
            && boot
                .zip(self.task_boot.get(&task))
                .is_some_and(|(boot, sent)| boot != sent);
        if booted_since || for_ms(since) >= self.lost_work_window_ms {
            Heard::WithoutIt
        } else {
            Heard::Nothing
        }
    }

    /// The upstream withdraws, for `cause`, an order of which some of `missions` are held
    /// already: what is held stays so, not to be resumed, until its robot is off the work with
    /// nothing aboard ([`Self::end_withdrawn_holds`]) or a person settles it, and the rest of
    /// the order is taken away. Returns the cancels to deliver.
    pub(super) fn withdraw_held(
        &mut self,
        missions: &[MissionId],
        cause: EndReason,
    ) -> Vec<InterruptIntent> {
        let stage = self.stage_of(missions);
        let outcome = HeldOutcome::Cancelled { stage };
        let mut interrupts = Vec::new();
        for mission in self.live_of(missions) {
            if !self.held.contains_key(&mission) {
                match self.try_hold(mission, cause, outcome) {
                    Some(pairs) => interrupts.extend(pairs.into_iter().map(|(r, t)| cancel(r, t))),
                    None => interrupts.extend(self.take_away_alone(mission, cause)),
                }
            }
            if let Some(hold) = self.held.get_mut(&mission) {
                hold.withdrawn = true;
                hold.place_given = false;
                if !matches!(hold.outcome, HeldOutcome::Cancelled { .. }) {
                    hold.outcome = outcome;
                }
            }
        }
        interrupts
    }

    /// Whether the payload `hold` of `mission` is for is, or may be, aboard its robot. Where the
    /// fleet does not know, a load sensor over it that reads empty says that it is not.
    fn may_be_aboard(&self, mission: MissionId, hold: &Hold) -> bool {
        !hold.robot.is_nil()
            && match hold.judgement {
                PayloadJudgement::Present => true,
                PayloadJudgement::Unknown => self.reads_in_hand(hold.robot, mission) != Some(false),
                PayloadJudgement::Absent => false,
            }
    }

    /// Ends the held orders the upstream has withdrawn since ([`Self::withdraw_held`]) that
    /// no robot is at any more and none has the payload of ([`Self::may_be_aboard`]). One whose
    /// robot may carry it stays held, its alarm with it: that the work is not wanted says
    /// nothing of where the payload is to go, which is for a person to settle. Returns the
    /// interrupts to deliver.
    ///
    /// Every hold is asked after, withdrawn or not: the upstream may withdraw one in the very
    /// tick its robot is first heard off the step, with how that ended still to come.
    pub(super) fn end_withdrawn_holds(&mut self, inputs: &[RobotInput]) -> Vec<InterruptIntent> {
        let off: HashSet<MissionId> = (self.held.iter())
            .filter(|(mission, hold)| hold.withdrawn && !self.may_be_aboard(**mission, hold))
            .map(|(mission, _)| *mission)
            .collect();
        let mut held = std::mem::take(&mut self.held);
        let mut over: HashSet<MissionId> = HashSet::new();
        for (mission, hold) in &mut held {
            let heard = self.hear_of_held(*mission, hold.robot, inputs);
            let still = matches!(heard, Heard::Nothing | Heard::OnIt);
            let word_to_come = std::mem::replace(&mut hold.word_to_come, still);
            let settled = matches!(heard, Heard::NeverMore) || !word_to_come;
            if !still && settled && off.contains(mission) {
                over.insert(*mission);
            }
        }
        self.held = held;
        if over.is_empty() {
            return Vec::new();
        }
        // The last received first, as `settle_withdrawals` ends them.
        let orders: Vec<(OrderId, String, Vec<MissionId>)> = self
            .orders
            .records()
            .iter()
            .rev()
            .map(|r| (r.order().id(), r.external_id(), r.missions()))
            .filter(|(_, _, missions)| {
                let live = self.live_of(missions);
                !live.is_empty() && live.iter().all(|m| over.contains(m))
            })
            .map(|(order, external_id, missions)| {
                (order, external_id.to_owned(), missions.to_vec())
            })
            .collect();
        let mut interrupts = Vec::new();
        for (order, external_id, missions) in orders {
            let holds: Vec<Hold> = missions
                .iter()
                .filter_map(|m| self.take_out_of_hold(*m))
                .collect();
            let place = holds.first().map(Hold::located);
            let cause = EndReason::UpstreamCancel;
            interrupts.extend(self.end_cancelled(order, &external_id, missions, cause, place));
        }
        interrupts
    }

    /// What `inputs` say of `robot`, which `mission` is held for: whether it may still be at
    /// a step it was told to stop, or have one whose dispatch it has yet to answer.
    fn hear_of_held(&self, mission: MissionId, robot: Uuid, inputs: &[RobotInput]) -> Heard {
        if self.may_be_had(mission) {
            return Heard::OnIt;
        }
        let of_it = |task| self.is_or_was_of(mission, task);
        // Held for no robot, as an order put aside before any was known to take it: one may
        // have, its answer lost.
        if robot.is_nil() {
            let has_it = |i: &RobotInput| {
                i.said_on().is_some_and(of_it) && !self.is_gone(i.robot_id, Some(i))
            };
            return if inputs.iter().any(has_it) {
                Heard::OnIt
            } else {
                Heard::WithoutIt
            };
        }
        let input = inputs.iter().find(|i| i.robot_id == robot);
        if self.is_gone(robot, input) {
            return Heard::NeverMore;
        }
        let Some(input) = input.filter(|i| i.heard && !i.silent && !i.settling) else {
            return Heard::Nothing;
        };
        if input.said_on().is_some_and(of_it) {
            Heard::OnIt
        } else if self.may_work_unsaid(input) {
            Heard::Nothing
        } else {
            Heard::WithoutIt
        }
    }

    /// Ends `mission`, taken away and with no robot any more, for the cause it was taken
    /// away for. One taken away with its order ends the order, once no robot may have any
    /// of it. Held instead, it ends as withdrawn where the upstream asked for that
    /// meanwhile, so nothing asks it again to end the hold.
    fn end_withdrawn(&mut self, mission: MissionId) -> Vec<InterruptIntent> {
        let Some(&Withdrawn { cause, alone, .. }) = self.withdrawn.get(&mission) else {
            return Vec::new();
        };
        if alone {
            let withdrawn = self.withdrawn.remove(&mission);
            return withdrawn.map_or_else(Vec::new, |w| self.end_alone(mission, &w));
        }
        let Some(record) = self.orders.record_of_mission(mission) else {
            return Vec::new();
        };
        let (order, external_id) = (record.order().id(), record.external_id().to_owned());
        let missions = record.missions().to_vec();
        if missions.iter().any(|m| self.may_be_had(*m)) {
            return Vec::new();
        }
        let (mut unsaid, mut upstream_too) = (false, false);
        for mission in &missions {
            if let Some(withdrawn) = self.withdrawn.remove(mission) {
                unsaid |= withdrawn.unsaid;
                upstream_too |= withdrawn.upstream_too;
            }
        }
        let place = unsaid.then(Located::unknown);
        let overdue = cause == EndReason::DeadlineExceeded;
        let outcome = if overdue && !upstream_too {
            HeldOutcome::DeadlineExceeded
        } else {
            let stage = self.stage_of(&missions);
            HeldOutcome::Cancelled { stage }
        };
        if let Some(held) = self.hold_order(&missions, cause, outcome) {
            held
        } else if overdue {
            // One that ends in the very tick it is taken away in had no alarm stand for it.
            let standing = AlarmCode::new(order_alarm::DEADLINE_CODE);
            if self.alarms.get(&standing, &order.to_string()).is_none() {
                self.note_overdue(order, &external_id);
            }
            self.end_overdue(order, &external_id, missions, place)
        } else {
            self.end_cancelled(order, &external_id, missions, cause, place)
        }
    }

    /// Ends `mission`, which was `withdrawn` without its order and which no robot has any
    /// more: held if its robot may carry the payload by now, cancelled otherwise.
    fn end_alone(&mut self, mission: MissionId, withdrawn: &Withdrawn) -> Vec<InterruptIntent> {
        let cause = withdrawn.cause;
        let stage = self.stage_of(&[mission]);
        if let Some(pairs) = self.try_hold(mission, cause, HeldOutcome::Cancelled { stage }) {
            return pairs.into_iter().map(|(r, t)| cancel(r, t)).collect();
        }
        if withdrawn.unsaid
            && let Some(record) = self.orders.record_of_mission(mission)
        {
            let ending = Ending {
                reason: Some(cause),
                at: Located::unknown(),
                equipment: None,
            };
            self.endings.entry(record.order().id()).or_insert(ending);
        }
        self.end_at_once(mission, cause)
    }

    /// How far the work of `missions` got: in flight once anything of it went to a robot
    /// ([`Self::nothing_sent`]). Being bound to a robot says nothing of that, as an order may
    /// name its robot. Asked before the tasks are cancelled.
    pub(super) fn stage_of(&self, missions: &[MissionId]) -> CancelKind {
        let mut missions = missions.iter().filter_map(|m| self.missions.of_id(*m));
        if missions.any(|m| !self.nothing_sent(m)) {
            CancelKind::InFlight
        } else {
            CancelKind::BeforeStart
        }
    }

    /// Takes back the work taken away that a restart read back, as [`Withdrawn`] was
    /// written: each robot that may still have some of it is waited for until it is heard.
    pub(super) fn restore_withdrawn(&mut self, rows: Vec<(MissionId, serde_json::Value)>) {
        for (mission, row) in rows {
            match serde_json::from_value::<Withdrawn>(row) {
                Ok(withdrawn) => {
                    for out in withdrawn.out.values() {
                        self.await_word_of(out.robot);
                    }
                    self.withdrawn.entry(mission).or_insert(withdrawn);
                }
                Err(e) => tracing::warn!(
                    %mission,
                    "order ledger: which robots work taken away waits for is unreadable: {e}"
                ),
            }
        }
    }
}

/// The `(robot, task)` pairs of the cancels among `interrupts`.
pub(super) fn cancels_of(interrupts: Vec<InterruptIntent>) -> Vec<(Uuid, Uuid)> {
    let pair = |i: InterruptIntent| match i.interrupt {
        Interrupt::CancelTask { task_id } => Some((i.robot_id, task_id)),
        _ => None,
    };
    interrupts.into_iter().filter_map(pair).collect()
}

fn cancel(robot_id: Uuid, task_id: Uuid) -> InterruptIntent {
    InterruptIntent {
        robot_id,
        interrupt: Interrupt::CancelTask { task_id },
    }
}

/// Whether the place `input`'s robot gives says that it moves.
fn place_moves(input: &RobotInput) -> bool {
    input.placing.motion != PlaceMotion::Stands
}

#[cfg(test)]
mod tests;
