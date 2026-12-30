//! Where an order takes its payload, changed by the upstream while the order runs.
//!
//! The change is judged as the destination of a new order is, and carried out by the robot
//! that has the payload: one on its way there turns off where any course may be changed, and
//! one held with the payload for a word of the upstream's goes on. Held for anything else it
//! stands, and goes there once a person has it go on. The payload is put down by the new
//! place's own handshake, unlike one a person sends on ([`FleetCore::redirect_held`]). See
//! ADR-035.

use std::collections::BTreeSet;

use probe_host_interface::HostOrderStep;

use super::interrupts::LetsGo;
use super::priority::{OrderAbsent, OrderKey};
use super::{
    EndReason, Ending, FleetCore, HeldOutcome, Hold, HostOrder, Interrupt, InterruptIntent,
    Located, Mission, MissionId, NAVIGATE, OrderId, PayloadJudgement, Reach, RobotInput, StepKind,
    Task, TaskDag, TaskId, TaskState, Uuid, WorldContext, drives_by_release,
};
use crate::order_manager::{drive_to, mission_spec};

/// A change of an order's destination carried out, or found to be in effect already.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DestinationChange {
    /// The order.
    pub order: Uuid,
    /// Where it went.
    pub from: String,
    /// Where it goes now.
    pub to: String,
    /// Whether it goes elsewhere than before.
    pub changed: bool,
    /// The robot that was held with the payload and goes on by this. One whose circuit
    /// breaker is tripped is given no work until a person clears that.
    pub went_on: Option<Uuid>,
}

/// Why an order's destination was not changed. Nothing of the order is changed then.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum DestinationRefusal {
    /// No such order.
    #[error("no such order")]
    Unknown,
    /// Accepted, and still on its way in, or the fleet has yet to be told of its site or to
    /// hear the robot that has the payload after a restart: the same request does once it is.
    #[error("the order is not taken in yet: send the change again")]
    NotTakenIn,
    /// It has ended.
    #[error("the order has ended")]
    Ended,
    /// Its work is taken away, and it ends once its robot says what became of that.
    #[error("the order is ending")]
    Ending,
    /// The site has no such place, or the payload cannot be put down there.
    #[error("there is no such place to put the payload down at")]
    Unavailable,
    /// The robot has no way there.
    #[error("no way leads there")]
    NoRoute,
    /// The payload is being put down where it was to go, or was.
    #[error("the payload is being put down already")]
    HandoverStarted,
    /// The order is held, and nobody has confirmed that the payload is aboard the robot.
    #[error("the order is held, its payload not known to be aboard: a person confirms it first")]
    NotConfirmedAboard,
    /// What is left of the order is not one payload to put down at one place.
    #[error("the work left is not one payload to put down at one place")]
    NotOneDrop,
}

impl From<OrderAbsent> for DestinationRefusal {
    fn from(absent: OrderAbsent) -> Self {
        match absent {
            OrderAbsent::Unknown => Self::Unknown,
            OrderAbsent::NotTakenIn => Self::NotTakenIn,
            OrderAbsent::Ended => Self::Ended,
        }
    }
}

/// The tasks of a mission that take its payload where it goes. Neither is left of one that
/// ends with its payload aboard.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Delivery {
    /// The drive there. `None` where the robot works there already.
    pub(super) drive: Option<TaskId>,
    /// The drop there. `None` where people take the payload off.
    pub(super) drop: Option<TaskId>,
}

impl FleetCore {
    /// Has the order of `key` take its payload to `to`, a place named as in an order.
    ///
    /// Before the payload is aboard the robot goes on with what it does, and takes it to `to`
    /// after. A robot on its way with it turns off as soon as its course may be changed
    /// ([`Self::turn_to_new_destinations`]). One held with it for a word of the upstream's
    /// ([`Hold::waits_for_the_upstream`]) goes on; an order that is not wanted any more then
    /// ends as it would have when it was held, its payload at `to`. Held for anything else,
    /// the order takes the change and stands until a person has it go on. Naming the
    /// destination the order has changes nothing, but that a robot which waits for a word of
    /// where the payload is to go has it by that and goes on.
    ///
    /// Once the payload is read to be another than the order's, the change says where that one
    /// goes, whether its robot stopped for it by then or not. While nobody could read it the
    /// robot goes there only when a person has said which it is.
    ///
    /// `request` names the request, if anything does. One carried out before is not carried
    /// out again: what changed since stands.
    ///
    /// # Errors
    /// See [`DestinationRefusal`]. Nothing is changed then.
    pub fn change_destination(
        &mut self,
        key: &OrderKey,
        to: &str,
        request: Option<&str>,
        inputs: &[RobotInput],
    ) -> Result<DestinationChange, DestinationRefusal> {
        let record = self.live_order(key)?;
        let order = record.order().id();
        if request.is_some_and(|request| record.carried_out(request)) {
            return Ok(self.goes_there_already(order));
        }
        if self.awaiting_handover || self.world.is_none() {
            return Err(DestinationRefusal::NotTakenIn);
        }
        let live = self.live_of(record.missions());
        if live.is_empty() || live.iter().any(|m| self.withdrawn.contains_key(m)) {
            return Err(DestinationRefusal::Ending);
        }
        let [mission] = live[..] else {
            return Err(DestinationRefusal::NotOneDrop);
        };
        // Work not begun starts on the reserved world, as an order that comes in now does.
        let begun = self.missions.of_id(mission).is_some_and(Self::under_way);
        let lent = !begun && self.swap_in_reserved_world();
        let changed = self.send_elsewhere(order, mission, to, inputs);
        if lent {
            self.swap_in_reserved_world();
        }
        let changed = changed?;
        if let Some(request) = request {
            self.orders.note_request(order, request);
        }
        Ok(changed)
    }

    /// The change to where `order` goes already.
    fn goes_there_already(&self, order: OrderId) -> DestinationChange {
        let mut records = self.orders.records().iter();
        let record = records.find(|r| r.order().id() == order);
        let goes = record.and_then(|r| r.order().spec().destination());
        let goes = goes.unwrap_or_default().to_owned();
        DestinationChange {
            order: order.as_uuid(),
            from: goes.clone(),
            to: goes,
            changed: false,
            went_on: None,
        }
    }

    fn send_elsewhere(
        &mut self,
        order: OrderId,
        mission: MissionId,
        to: &str,
        inputs: &[RobotInput],
    ) -> Result<DestinationChange, DestinationRefusal> {
        let world = self.world.as_ref().ok_or(DestinationRefusal::NotTakenIn)?;
        let to = world
            .canonical_place(to, self.site.order_targets)
            .to_owned();
        // Where a person has sent the payload since is where it goes.
        if self.redirects.contains_key(&mission) {
            return Err(DestinationRefusal::NotOneDrop);
        }
        let mut change = self.goes_there_already(order);
        change.changed = change.from != to;
        let hold = self.held.get(&mission);
        // To an order held for something else, the destination it has says nothing of that.
        let waits = hold.is_some_and(|hold| self.goes_by_the_upstream(hold));
        if !change.changed && !waits {
            let delivery = self.delivery_of(mission);
            if delivery.is_some_and(|d| !self.is_put_down(mission, d, inputs)) {
                self.take_as_answer(mission);
            }
            self.to_wait.remove(&mission);
            if let Some(hold) = self.held.get_mut(&mission) {
                let aboard = hold.judgement == PayloadJudgement::Present;
                hold.place_given |= hold.withdrawn || aboard && hold.of_identity();
            }
            return Ok(change);
        }
        if hold.is_some_and(|hold| hold.judgement != PayloadJudgement::Present) {
            return Err(DestinationRefusal::NotConfirmedAboard);
        }
        match self.delivery_of(mission) {
            Some(delivery) if self.is_put_down(mission, delivery, inputs) => {
                return Err(DestinationRefusal::HandoverStarted);
            }
            Some(delivery) => self.judge_destination(mission, delivery, &to, inputs)?,
            // Whatever is left of it, it goes on as it was to.
            None if !change.changed => {}
            None => return Err(DestinationRefusal::NotOneDrop),
        }

        if change.changed {
            tracing::info!(%order, from = change.from, to, "the upstream sends the payload of an order elsewhere");
            self.orders.set_destination(order, &to);
            let record = self.orders.record_of_mission(mission);
            if let Some(spec) = record.map(|r| mission_spec(r.order()))
                && let Some(mission) = self.missions.of_id_mut(mission)
            {
                mission.respecify(spec);
            }
        }
        change.to = to;
        self.to_wait.remove(&mission);
        self.take_as_answer(mission);
        self.end_overdue_if_it_is(order, mission, waits);
        change.went_on = self.goes_on_there(order, mission);
        if change.changed && !self.aim(mission) {
            self.to_turn.insert(mission);
        }
        Ok(change)
    }

    /// Has the order of `mission`, held before its payload outstayed its limit, end as one
    /// that did: the word to go on came after, and the limit is not to hold the work once
    /// more. `goes_on` = it does so now, with no hold left for the deadline alarm to stand by.
    pub(super) fn end_overdue_if_it_is(
        &mut self,
        order: OrderId,
        mission: MissionId,
        goes_on: bool,
    ) {
        let overdue = self.orders.overdue(self.clock.sim_time_ms());
        let Some((_, external_id, _)) = overdue.into_iter().find(|(id, ..)| *id == order) else {
            return;
        };
        let Some(hold) = self.held.get_mut(&mission) else {
            return;
        };
        if hold.outcome != HeldOutcome::MissionFailed {
            return;
        }
        hold.outcome = HeldOutcome::DeadlineExceeded;
        if hold.waits_for_the_upstream() {
            hold.cause = EndReason::DeadlineExceeded;
        } else if hold.cause == EndReason::UpstreamCancel {
            // Where it goes is said by now: which payload it is, is what is left to wait for.
            hold.cause = EndReason::PayloadUnread;
        }
        if goes_on {
            self.note_overdue(order, &external_id);
        }
    }

    /// Whether a word of the upstream's has the work of `hold` go on. Not while the solution
    /// stops, unless the stop waits for what is held: its robots are to stand.
    fn goes_by_the_upstream(&self, hold: &Hold) -> bool {
        hold.waits_for_the_upstream() && (!self.stopping || self.stop_waits_on_held)
    }

    /// Has `mission` of `order` go on if it is held for the upstream, and returns its robot.
    /// Held for anything else, a person may have it go on there.
    fn goes_on_there(&mut self, order: OrderId, mission: MissionId) -> Option<Uuid> {
        let goes = self.goes_by_the_upstream(self.held.get(&mission)?);
        let hold = self.held.get_mut(&mission)?;
        let robot = hold.robot;
        if !goes {
            hold.place_given = true;
            tracing::info!(%mission, %robot, cause = ?hold.cause, "a held mission has a new destination, and stands until a person has it go on");
            return None;
        }
        self.go_on_to_the_place_given(&[mission]);
        self.report_running_again(order);
        tracing::info!(%mission, %robot, "a held mission goes on by the upstream's word of where its payload goes");
        Some(robot)
    }

    /// The tasks that take the payload of `mission` where it goes. `None` where what is left
    /// of the mission is not one payload to put down in the end: several drops, other work,
    /// steps after the drop, no payload, or where a person has said since where it goes.
    pub(super) fn delivery_of(&self, mission: MissionId) -> Option<Delivery> {
        if self.redirects.contains_key(&mission) {
            return None;
        }
        let spec = self.orders.record_of_mission(mission)?.order().spec();
        spec.destination()?;
        let dag = self.missions.of_id(mission)?.dag();
        let steps = in_order(dag);
        if spec.steps.is_empty() {
            // People take it off where the last drive ends.
            let last = steps.last().filter(|t| t.task_type() == NAVIGATE)?;
            return Some(Delivery {
                drive: Some(last.id()),
                drop: None,
            });
        }
        let drop = *steps.iter().rev().find(|t| t.task_type() == "drop")?;
        let only_it_is_left = steps.iter().filter(|t| is_open(t)).all(|t| {
            t.id() == drop.id()
                || matches!(t.task_type(), NAVIGATE | "pick") && leads_to(dag, t, drop)
        });
        if !only_it_is_left {
            return None;
        }
        let mut before = drop.dependencies().iter().filter_map(|id| dag.task(*id));
        Some(Delivery {
            drive: before.find(|t| t.task_type() == NAVIGATE).map(Task::id),
            drop: Some(drop.id()),
        })
    }

    /// Whether the payload of `mission` is put down where it was to go, or may be soon: the
    /// drop is done or went out to the robot, were it only sent and not answered. So may one
    /// that went out before and is to again, unless its robot let it go with none of it done.
    pub(super) fn is_put_down(
        &self,
        mission: MissionId,
        delivery: Delivery,
        inputs: &[RobotInput],
    ) -> bool {
        let task = |id: TaskId| self.missions.of_id(mission)?.dag().task(id);
        let drive = delivery.drive.and_then(task);
        let arrived = drive.is_none_or(|t| !is_open(t));
        let Some(drop) = delivery.drop.and_then(task) else {
            return arrived;
        };
        let robot = self.mission_robot.get(&mission);
        let mut heard = inputs.iter().filter(|i| Some(&i.robot_id) == robot);
        let untouched = drop.attempt() == 1 || self.kept_for_robot.contains(&mission);
        Self::is_out(drop)
            || !is_open(drop)
            || self.is_unanswered(drop)
            || heard.any(|i| i.said_on() == Some(drop.id().as_uuid()))
            || drop.state() == TaskState::Pending && arrived && !untouched
    }

    /// Judges `to` as the place `mission`'s payload is put down at, by what judges the
    /// destination of a new order ([`Self::admit`]). The robot that has the work is the one
    /// that must be able to work there, and to get there.
    pub(super) fn judge_destination(
        &self,
        mission: MissionId,
        delivery: Delivery,
        to: &str,
        inputs: &[RobotInput],
    ) -> Result<(), DestinationRefusal> {
        let world = self.world.as_ref().ok_or(DestinationRefusal::NotTakenIn)?;
        let node = world
            .place_node(to)
            .ok_or(DestinationRefusal::Unavailable)?;
        let mut order = self
            .order_to(mission, delivery, to)
            .ok_or(DestinationRefusal::NotOneDrop)?;
        if let Some(drop) = order.steps.last() {
            Self::judge_direction(world, drop).map_err(|_| DestinationRefusal::Unavailable)?;
        }
        let robot = self.mission_robot.get(&mission);
        let input = robot.and_then(|robot| inputs.iter().find(|i| i.robot_id == *robot));
        let can = if robot.is_some() {
            // Not heard since a restart, nothing tells what it can do and where it is.
            let input = input.filter(|input| input.heard);
            let input = input.ok_or(DestinationRefusal::NotTakenIn)?;
            // It was judged for the rest as it took the work.
            order.steps.drain(..order.steps.len().saturating_sub(1));
            let asks = Self::asks_of(world, &order);
            let slot = self.slot_of_mission(mission.as_uuid());
            self.meets_through(&asks, input, slot.as_deref())
        } else {
            let asks = Self::asks_of(world, &order);
            inputs.is_empty() || inputs.iter().any(|i| self.meets(&asks, i))
        };
        if !can {
            return Err(DestinationRefusal::Unavailable);
        }
        if !self.leads_there(world, mission, delivery, input, node) {
            return Err(DestinationRefusal::NoRoute);
        }
        Ok(())
    }

    /// The order of `mission`, its payload to be put down at `to`, as the upstream would
    /// submit it: with a drop there, where its own steps end with the payload aboard and
    /// `delivery` has none.
    fn order_to(&self, mission: MissionId, delivery: Delivery, to: &str) -> Option<HostOrder> {
        let record = self.orders.record_of_mission(mission)?;
        let mut order = record.order().clone();
        order.set_destination(to);
        let spec = order.spec();
        let steps = spec.steps.iter();
        let steps = steps.map(|s| HostOrderStep::new(host_kind(s.kind), s.target.as_str()));
        let mut steps: Vec<HostOrderStep> = steps.collect();
        if !steps.is_empty() && delivery.drop.is_none() {
            steps.push(HostOrderStep::new(host_kind(StepKind::Drop), to));
        }
        let mut named = HostOrder::from_intent(record.external_id(), spec.intent.clone());
        named
            .template_payload_type
            .clone_from(&spec.template_payload_type);
        Some(named.with_steps(steps))
    }

    /// Whether a way leads to `node` for the robot of `input` with `mission`'s payload: from
    /// the node its course may be changed at while it drives, from where it stands once the
    /// payload is aboard, and before that from where it works last.
    pub(super) fn leads_there(
        &self,
        world: &WorldContext,
        mission: MissionId,
        delivery: Delivery,
        input: Option<&RobotInput>,
        node: &str,
    ) -> bool {
        let Some(dag) = self.missions.of_id(mission).map(Mission::dag) else {
            return false;
        };
        let task = |id: TaskId| dag.task(id);
        let Some(first) = delivery.drive.or(delivery.drop).and_then(task) else {
            // Nothing of the work is left: from where the robot stands.
            let stands = input.filter(|input| input.place_now().is_some());
            return stands.is_some_and(|input| world.start_toward(input, node).is_some());
        };
        let reach = input.map_or_else(Reach::any, Reach::of);
        let leads = |from: &str| from == node || world.route_for(from, node, &reach).is_ok();
        if let Some(input) = input {
            let release = self.releases.get(&input.robot_id);
            let release = release.filter(|r| r.task == first.id().as_uuid());
            let release = release.filter(|_| Self::is_out(first) && drives_by_release(input));
            if let (Some(release), Some(route)) = (release, self.routes.get(&input.robot_id))
                && let Some(turns_at) = route.get(release.until).or(route.last())
            {
                return leads(turns_at);
            }
            let done = |id: &TaskId| task(*id).is_some_and(|t| !is_open(t));
            if first.dependencies().iter().all(done) && input.place_now().is_some() {
                return world.start_toward(input, node).is_some();
            }
        }
        stand_before(dag, first).is_none_or(leads)
    }

    /// Has what is left of `mission` go to its order's destination. Returns whether it does:
    /// not while the drive that takes the payload there is out to another place, whose robot
    /// is to let go of it first. Until then the way there, and all that hangs on it, is that
    /// robot's still.
    ///
    /// A drive that went out is replaced (see [`TaskDag::replace`]), and to one that is done
    /// another is added.
    pub(super) fn aim(&mut self, mission: MissionId) -> bool {
        let Some(delivery) = self.delivery_of(mission) else {
            return true;
        };
        let (Some(world), Some(record), Some(dag)) = (
            self.world.as_ref(),
            self.orders.record_of_mission(mission),
            self.missions.of_id(mission).map(Mission::dag),
        ) else {
            return false;
        };
        let spec = record.order().spec();
        let Some(to) = spec.destination().map(str::to_owned) else {
            return true;
        };
        let node = world.node_of(&to).to_owned();
        let task = |id: TaskId| dag.task(id);
        let (drive, drop) = (delivery.drive.and_then(task), delivery.drop.and_then(task));
        // One said to be done is not out, though its answer be still to come.
        let out = |t: &Task| is_open(t) && (Self::is_out(t) || self.is_unanswered(t));
        if drive.is_some_and(out) {
            return drive.is_none_or(|t| t.target() == Some(&node))
                && drop.is_none_or(|t| t.target() == Some(&to));
        }
        let new = drive_to(&node, spec.extra_json.as_ref());
        let stands_there = match (drive, drop) {
            (Some(drive), _) => !is_open(drive) && drive.target() == Some(&node),
            (None, Some(drop)) => stand_before(dag, drop) == Some(&node),
            (None, None) => true,
        };
        let went_out = drive.is_some_and(|t| t.state() != TaskState::Pending || t.attempt() > 1);
        let drive = drive.map(|t| (t.id(), is_open(t)));
        if let Some((drive, true)) = drive.filter(|_| went_out && !stands_there) {
            self.replace_task(mission, drive, new.clone());
        }
        self.missions.change_tasks(mission, |dag| {
            match (drive, delivery.drop) {
                _ if stands_there => {}
                (Some((_, true)), _) if went_out => {}
                (Some((drive, true)), _) => {
                    if let Some(drive) = dag.task_mut(drive) {
                        drive.retarget(node);
                    }
                }
                (_, Some(drop)) => {
                    dag.insert_before(drop, new);
                }
                (Some((drive, false)), None) => dag.append_after(drive, new),
                (None, None) => {}
            }
            if let Some(drop) = delivery.drop.and_then(|id| dag.task_mut(id)) {
                drop.retarget(to);
            }
        });
        for task in [delivery.drive, delivery.drop].into_iter().flatten() {
            // Sent round robots on the old way, or refused for the old place.
            self.reroutes.remove(&task.as_uuid());
            self.refusals.remove(&task.as_uuid());
        }
        true
    }

    /// Puts `new` in the place of the drive `old` of `mission`, which went out (see
    /// [`TaskDag::replace`]): a robot still on it is told to stop, and what the fleet had
    /// noted for the work goes on for `new`.
    pub(super) fn replace_task(&mut self, mission: MissionId, old: TaskId, new: Task) {
        let (gone, again) = (old.as_uuid(), new.id().as_uuid());
        self.missions
            .change_tasks(mission, |dag| dag.replace(old, new));
        if let Some(doors) = self.door_detours.remove(&gone) {
            self.door_detours.insert(again, doors);
        }
        for held in self.giving_way.values_mut().filter(|held| **held == gone) {
            *held = again;
        }
        self.read_back.remove(&gone);
        self.forget_task_notes(gone);
        self.note_ended_tasks([gone]);
    }

    /// Whether `task`, as it is called, went out for a mission before another took its place:
    /// a robot may still be on it.
    pub(super) fn was_replaced(&self, task: Uuid) -> bool {
        let task = TaskId::from_uuid(task);
        let mut missions = self.missions.iter();
        missions.any(|m| has_replaced(m, task))
    }

    /// Whether `task` is, or was, one of `mission`.
    pub(super) fn is_or_was_of(&self, mission: MissionId, task: Uuid) -> bool {
        self.mission_of_task(task) == Some(mission)
            || self
                .missions
                .of_id(mission)
                .is_some_and(|m| has_replaced(m, TaskId::from_uuid(task)))
    }

    /// Puts a drive to where `mission`'s robot works next before that work, its robot being
    /// sent elsewhere meanwhile. Nothing where a drive is next anyway.
    pub(super) fn drive_there_again(&mut self, mission: MissionId) {
        let Some(dag) = self.missions.of_id(mission).map(Mission::dag) else {
            return;
        };
        let next = in_order(dag).into_iter().find(|t| is_open(t));
        let Some(next) = next.filter(|t| t.task_type() != NAVIGATE) else {
            return;
        };
        let Some(stand) = stand_before(dag, next) else {
            return;
        };
        let record = self.orders.record_of_mission(mission);
        let extra = record.and_then(|r| r.order().spec().extra_json.as_ref());
        let (next, drive) = (next.id(), drive_to(stand, extra));
        self.missions
            .change_tasks(mission, |dag| dag.insert_before(next, drive));
    }

    fn is_unanswered(&self, task: &Task) -> bool {
        self.sent_unanswered(task.id().as_uuid()).is_some()
    }

    /// Has the robots with `order`'s payload drive on until the ledger holds where that goes
    /// now ([`Self::note_turns_written`]). Turned off before, a fleet that ends then leaves
    /// one that no record sends there, and an upstream with no answer.
    pub fn turn_once_written(&mut self, order: Uuid) {
        let missions = self.orders.missions_of(OrderId::from_uuid(order)).iter();
        let turning = missions.filter(|m| self.to_turn.contains(m));
        self.turns_unwritten.extend(turning.map(|m| (*m, false)));
    }

    /// Notes that the orders as they are now are handed to the ledger.
    pub fn note_turns_handed_over(&mut self) {
        for handed_over in self.turns_unwritten.values_mut() {
            *handed_over = true;
        }
    }

    /// Notes which orders the ledger holds as they were last handed over.
    pub fn note_turns_written(&mut self, holds: impl Fn(Uuid) -> bool) {
        let mut turns = std::mem::take(&mut self.turns_unwritten);
        turns.retain(|mission, handed_over| {
            let order = self.order_of_mission(mission.as_uuid());
            self.to_turn.contains(mission) && !(*handed_over && order.is_none_or(&holds))
        });
        self.turns_unwritten = turns;
    }

    /// Turns each robot whose payload is to go elsewhere than it drives ([`Self::to_turn`])
    /// off that drive, which then goes out again to where the payload goes now. Returns the
    /// cancels to deliver.
    ///
    /// It lets go of the drive where the course of any robot may be changed (see
    /// [`Self::where_course_changes`]) and is stopped nowhere else: one let drive to the end
    /// of its route goes there first, and on from there. Nothing after that drive goes out
    /// meanwhile, nor is its mission done with it. See ADR-106.
    pub(super) fn turn_to_new_destinations(
        &mut self,
        inputs: &[RobotInput],
    ) -> Vec<InterruptIntent> {
        let mut winding_up = std::mem::take(&mut self.winding_up);
        winding_up.retain(|m, _| !self.live_of(&[*m]).is_empty());
        self.winding_up = winding_up;
        let mut interrupts = Vec::new();
        for mission in self.to_turn.clone() {
            let over = self.live_of(&[mission]).is_empty() || self.withdrawn.contains_key(&mission);
            if over || self.aim(mission) {
                self.to_turn.remove(&mission);
                continue;
            }
            if self.turns_unwritten.contains_key(&mission) {
                continue;
            }
            let drive = self.delivery_of(mission).and_then(|d| d.drive);
            let robot = self.mission_robot.get(&mission).copied();
            let (Some(drive), Some(robot)) = (drive.map(|d| d.as_uuid()), robot) else {
                continue;
            };
            let Some(input) = inputs.iter().find(|i| i.robot_id == robot) else {
                continue;
            };
            match self.lets_go(input, drive) {
                Some(LetsGo::Now) => {
                    tracing::info!(%mission, %robot, task = %drive, "a robot turns off to where its payload goes now");
                    self.note_course_change(input, Some(drive));
                    self.reroute_cancels.insert(drive, BTreeSet::new());
                    interrupts.push(InterruptIntent {
                        robot_id: robot,
                        interrupt: Interrupt::CancelTask { task_id: drive },
                    });
                }
                Some(LetsGo::AtReleaseEnd) => {
                    self.calling_back.insert(robot, drive);
                }
                Some(LetsGo::AtRouteEnd) | None => {}
            }
        }
        interrupts
    }

    /// Ends the order of `mission`, which ran to its end after `hold`: the order is not wanted
    /// any more, and ends for what held it. `done` says that the mission did what it was to,
    /// its payload where it went.
    pub(super) fn end_wound_up(&mut self, mission: MissionId, hold: &Hold, done: bool) {
        let record = self.orders.record_of_mission(mission);
        let Some(order) = record.map(|r| r.order().id()) else {
            return;
        };
        let noted = self.endings.remove(&order);
        let at = if done {
            self.left_at(mission, Some(hold.robot))
        } else {
            let at = noted.as_ref().map(|e| e.at.clone());
            at.unwrap_or_else(Located::unknown)
        };
        let ending = Ending {
            reason: Some(hold.end_reason()),
            at,
            equipment: noted.and_then(|e| e.equipment),
        };
        // The order fails as its last mission is released.
        if matches!(
            hold.outcome,
            HeldOutcome::PayloadMismatch | HeldOutcome::MissionFailed
        ) {
            self.endings.insert(order, ending);
            return;
        }
        self.close_withdrawn_or_overdue(order, hold.outcome, Some(hold.robot), &ending);
    }
}

fn has_replaced(mission: &Mission, task: TaskId) -> bool {
    let mut tasks = mission.dag().tasks().iter();
    tasks.any(|t| t.instead_of().contains(&task))
}

fn in_order(dag: &TaskDag) -> Vec<&Task> {
    let ids = dag.topological_order().unwrap_or_default();
    ids.into_iter().filter_map(|id| dag.task(id)).collect()
}

fn is_open(task: &Task) -> bool {
    task.state() != TaskState::Completed
}

/// Whether `end` waits for `task`, at once or by others.
fn leads_to(dag: &TaskDag, task: &Task, end: &Task) -> bool {
    let mut waits = end.dependencies().iter().filter_map(|id| dag.task(*id));
    waits.any(|before| before.id() == task.id() || leads_to(dag, task, before))
}

/// The node of the drive before `task`: where its robot stands as it begins, if nothing sent
/// it elsewhere.
fn stand_before<'a>(dag: &'a TaskDag, task: &'a Task) -> Option<&'a str> {
    let mut at = task;
    loop {
        let mut before = at.dependencies().iter();
        at = before.find_map(|id| dag.task(*id))?;
        if at.task_type() == NAVIGATE {
            return at.target();
        }
    }
}

const fn host_kind(kind: StepKind) -> probe_host_interface::HostStepKind {
    use probe_host_interface::HostStepKind;
    match kind {
        StepKind::Move => HostStepKind::Move,
        StepKind::Pick => HostStepKind::Pick,
        StepKind::Drop => HostStepKind::Drop,
        StepKind::WorkInstruction => HostStepKind::WorkInstruction,
    }
}

#[cfg(test)]
pub(super) mod tests;
