//! Held missions: holding a mission that cannot go on, and resuming, redirecting
//! and settling it.

use super::{
    BTreeMap, BTreeSet, ENDED_TASK_GRACE_MS, EndReason, Ending, EvidenceGrade, ExceptionReport,
    FleetCore, Grounds, HANDSHAKE_STOP_FALLBACK_MS, HANDSHAKE_STOP_MARGIN_MS,
    HOLD_OFFERED_AFTER_MS, HandshakeFailure, HashSet, HeldOutcome, Hold, HoldError, HostEndReason,
    HostOrderState, Interrupt, InterruptIntent, Judged, Located, Mission, MissionId, NAVIGATE,
    OrderId, OrderIntent, OrderStatusReport, ParkMove, PayloadEvidence, PayloadJudgement,
    PayloadPlace, ProbeEvent, REFUSAL_ALARM_AFTER_MS, REFUSAL_HOLD_AFTER_MS, Redirect, Refusal,
    ReportedAlarm, RobotFaultState, RobotInput, RobotTaskEvent, SentToPutAway, Settlement,
    StepKind, Task, TaskId, TaskState, TransferDirection, Uuid,
};

use super::DestinationRefusal;
use super::destination::Delivery;
use crate::order_manager::{action_at, drive_to};
use crate::payload_hold::{HoldRefusal, NotPutAway, PayloadFound, PutAway, RefusedWork};
use probe_fleet_interface::equipment::dock_refusal::{
    ALREADY_CARRYING, LIFT_BETWEEN, NOTHING_TO_HAND_OVER, PAYLOAD_BETWEEN,
};

impl FleetCore {
    /// Has held `mission` be held for `cause` instead.
    #[cfg(test)]
    pub(crate) fn hold_for(&mut self, mission: Uuid, cause: EndReason) {
        let hold = self.held.get_mut(&MissionId::from_uuid(mission));
        hold.expect("it is held").cause = cause;
    }

    /// The missions held because their robot may carry the payload.
    #[must_use]
    pub fn held(&self) -> &BTreeMap<MissionId, Hold> {
        &self.held
    }

    /// The robots a held mission locks: they take no other work.
    pub(super) fn held_robots(&self) -> HashSet<Uuid> {
        self.held.values().map(|h| h.robot).collect()
    }

    /// Hold `mission` instead of ending it when its robot may carry the payload
    ///: a mission of an order, bound to a robot, past its first leg.
    /// Its in-flight tasks are cancelled so the robot stops, and so is one whose answer
    /// is still to come: the robot may have it. The returned
    /// `(robot, task)` pairs are the interrupts to deliver. `None` = not held;
    /// the caller ends the mission as before.
    pub(super) fn try_hold(
        &mut self,
        mission_id: MissionId,
        cause: EndReason,
        outcome: HeldOutcome,
    ) -> Option<Vec<(Uuid, Uuid)>> {
        self.try_hold_refused(mission_id, cause, outcome, None)
    }

    /// [`Self::try_hold`], where `refused` is what the robot kept refusing and is held for.
    fn try_hold_refused(
        &mut self,
        mission_id: MissionId,
        cause: EndReason,
        outcome: HeldOutcome,
        refused: Option<RefusedWork>,
    ) -> Option<Vec<(Uuid, Uuid)>> {
        if self.held.contains_key(&mission_id) {
            return Some(Vec::new());
        }
        // Sent on by a person and stopped again: it still ends the way it was
        // held for, unless this stop is a new withdrawal or deadline.
        let redirect = self.redirects.remove(&mission_id);
        if let Some(redirect) = &redirect {
            self.turn_back(mission_id, redirect);
        }
        let on_the_way = redirect.as_ref().filter(|redirect| redirect.put_away);
        let put_away = on_the_way.map(|redirect| PutAway::Not {
            why: NotPutAway::StoppedOnTheWay,
            port: Some(redirect.place.clone()),
        });
        let carried = self
            .may_carry(mission_id)
            .or_else(|| self.may_carry_after_all(mission_id, cause, refused.as_ref()))
            .or_else(|| {
                let robot = self.may_be_loaded_unheard(mission_id);
                let lost = cause == EndReason::RestoredUnclaimed;
                Some((robot.filter(|_| lost)?, Judged::unknown()))
            });
        let Some((robot, Judged { judgement, at })) = carried else {
            // The payload put down where a person sent it, the order still ends the way the
            // work was held for: the caller ends the mission, and that says how.
            if let Some(Redirect { hold, .. }) = redirect {
                let outcome = hold.ends_as();
                self.winding_up.insert(mission_id, Hold { outcome, ..hold });
            }
            return None;
        };
        let sent_on = redirect.is_some();
        // Its order not wanted any more, one whose payload the upstream gave another
        // destination ends the way it was held for as well.
        let wound_up = self.winding_up.get(&mission_id).cloned();
        // A place given for a wrong payload read before the last one is none for that.
        let given = wound_up
            .as_ref()
            .is_some_and(|hold| hold.place_given || !hold.is_wrong());
        // Another wrong one was picked since the upstream said where that before goes.
        let picked_since = wound_up.is_some() && !given;
        let before = redirect.map(|r| r.hold).or(wound_up);
        // Nor is it wanted any more for having been sent on, by the upstream or a person. One
        // whose withdrawal was refused is wanted still, whatever stops it.
        let withdrawn = before.as_ref().is_some_and(|hold| {
            hold.withdrawn || hold.cause == EndReason::UpstreamCancel && !hold.waits_for_place()
        });
        let unread = before.as_ref().is_some_and(|hold| hold.unread);
        let mismatched = before.as_ref().is_some_and(Hold::is_wrong);
        // Where its payload goes is said for as long as nothing new takes the work away.
        let place_given = outcome == HeldOutcome::MissionFailed
            && (given || before.as_ref().is_some_and(|hold| hold.place_given));
        let (cause, outcome) = match before {
            Some(hold) if outcome == HeldOutcome::MissionFailed => {
                // One that waited for where its payload is to go waits for that again.
                let waits = hold.waits_for_place();
                (if waits { hold.cause } else { cause }, hold.outcome)
            }
            _ => (cause, outcome),
        };
        self.winding_up.remove(&mission_id);
        let record = self.orders.record_of_mission(mission_id)?;
        let order = (record.order().id(), record.external_id().to_owned());

        let interrupts: Vec<(Uuid, Uuid)> = self
            .stop_tasks_out(mission_id)
            .into_iter()
            .filter_map(|(task, robot, _)| Some((robot?, task)))
            .collect();
        self.end_route_of(robot, mission_id);

        let hangs =
            judgement == PayloadJudgement::Unknown && self.may_hang(mission_id, robot, cause);
        let mut hold = Hold {
            robot,
            cause,
            judgement,
            place: at.place.clone(),
            grounds: at.grounds,
            outcome,
            since_ms: self.clock.sim_time_ms(),
            resumable: false,
            withdrawn,
            place_given,
            unread,
            mismatched,
            put_away,
            refused,
            blocked_by: None,
            hangs,
            held_with: None,
            kept_by: None,
            word_to_come: false,
        };
        // What was read since the hold before, if there was one, is taken up now.
        if let Some(stop) = self.identity_stop(mission_id) {
            let put_away = self.is_to_be_put_away(mission_id);
            stop.stamp(&mut hold, put_away);
            if put_away && picked_since {
                hold.put_away = Some(PutAway::Due);
            }
        }
        self.held.insert(mission_id, hold);
        if sent_on && judgement == PayloadJudgement::Present {
            self.turn_home(mission_id);
        }
        if self.to_turn.contains(&mission_id) && self.aim(mission_id) {
            // Nothing of it is out any more: it goes on to its new destination.
            self.to_turn.remove(&mission_id);
        }
        let (order_id, external_id) = order;
        self.report_held(&external_id, order_id, cause, at);
        tracing::warn!(%mission_id, %robot, ?cause, ?judgement, "mission held: its robot may carry the payload");
        Some(interrupts)
    }

    /// Holds each mission whose robot has its payload aboard, or may, and people took off the
    /// roster and is not heard any more ([`Self::is_gone`]). It would wait for that robot for
    /// good, and keep the others off its way; held, a person settles where the payload is, or
    /// has the work go on once the robot is back. Held as work a robot came back without is.
    /// Any other ends its wait too ([`Self::end_wait_for_a_robot_gone`]).
    /// Returns the cancels to deliver.
    pub(super) fn hold_work_of_robots_gone(
        &mut self,
        inputs: &[RobotInput],
    ) -> Vec<InterruptIntent> {
        if self.taken_off.is_empty() {
            return Vec::new();
        }
        let input_of = |robot: Uuid| inputs.iter().find(|i| i.robot_id == robot);
        let work = self.missions.iter().filter(|m| !m.state().is_terminal());
        let work = work.map(Mission::id).filter(|m| {
            !self.held.contains_key(m)
                && !self.withdrawn.contains_key(m)
                && self
                    .mission_robot
                    .get(m)
                    .is_some_and(|robot| self.is_gone(*robot, input_of(*robot)))
        });
        let work: Vec<MissionId> = work.collect();
        let mut interrupts = Vec::new();
        for mission in work {
            let (cause, outcome) = (EndReason::RestoredUnclaimed, HeldOutcome::MissionFailed);
            let Some(pairs) = self.try_hold(mission, cause, outcome) else {
                self.end_wait_for_a_robot_gone(mission, inputs);
                continue;
            };
            tracing::warn!(%mission, "a robot taken off the roster is not heard any more: the payload it may carry is for a person to see to");
            interrupts.extend(
                pairs
                    .into_iter()
                    .map(|(robot_id, task_id)| InterruptIntent {
                        robot_id,
                        interrupt: Interrupt::CancelTask { task_id },
                    }),
            );
        }
        interrupts
    }

    /// Holds each mission whose robot has its payload aboard, or may, and that has lacked what
    /// does not come by itself for [`REFUSAL_HOLD_AFTER_MS`] ([`BlockedWork`]). Waiting does
    /// not help it, and the upstream may not withdraw its order.
    ///
    /// Work that waits for anything else is not held by the clock, as it may go on at any
    /// moment and would then wait for a person: they have it held ([`Self::hold_by_person`]).
    ///
    /// [`BlockedWork`]: super::BlockedWork
    pub(super) fn hold_blocked_work(&mut self) {
        let long = self.blocked_work.iter();
        let long = long.filter(|(_, w)| {
            let lasted_ms = w.seen_ms.saturating_sub(w.since_ms);
            lasted_ms >= REFUSAL_HOLD_AFTER_MS
        });
        let work = long.filter_map(|(task, w)| Some((self.mission_of_task(*task)?, w.code)));
        let work = work.filter(|(mission, _)| {
            !self.held.contains_key(mission)
                && !self.withdrawn.contains_key(mission)
                && !self.may_be_had(*mission)
                && self.may_carry(*mission).is_some()
        });
        for (mission, code) in work.collect::<Vec<_>>() {
            tracing::warn!(%mission, code, "work whose robot may carry the payload lacks what does not come by itself");
            let (cause, outcome) = (EndReason::TaskFailed, HeldOutcome::MissionFailed);
            // Nothing of it is out: it could not be sent.
            self.try_hold(mission, cause, outcome);
            if let Some(hold) = self.held.get_mut(&mission) {
                hold.blocked_by = Some(code.to_owned());
            }
        }
    }

    /// Holds `mission` for a person who asks for it: they resume it, send it elsewhere or
    /// settle it, and until then it does not go on, whatever becomes of its robot. Returns the
    /// robot, and the `(robot, task)` pairs to be stopped.
    ///
    /// The upstream may not withdraw an order whose payload is, or may be, aboard, so where
    /// such work waits for its robot, for as long as that takes, this is how a person ends
    /// it. It goes by the same judgement ([`Self::may_carry`]), so that no work is left that
    /// neither may end. It stops no robot at its work, which an emergency stop is for: held is
    /// only what no robot has, or one nobody hears, which stops once it is heard.
    ///
    /// # Errors
    /// [`HoldRefusal`]. Nothing is changed then.
    pub fn hold_by_person(
        &mut self,
        mission: Uuid,
        inputs: &[RobotInput],
    ) -> Result<(Uuid, Vec<(Uuid, Uuid)>), HoldRefusal> {
        let id = MissionId::from_uuid(mission);
        let robot = self.may_be_held(id, inputs)?;
        let blocked_by = self.what_blocks(id);
        let (cause, outcome) = (EndReason::HeldByPerson, HeldOutcome::MissionFailed);
        let stops = self.try_hold(id, cause, outcome);
        let stops = stops.ok_or(HoldRefusal::NothingAboard)?;
        if let Some(hold) = self.held.get_mut(&id) {
            hold.blocked_by = blocked_by.map(str::to_owned);
        }
        self.signal_order_holds();
        tracing::info!(%mission, %robot, "a person has the mission held");
        Ok((robot, stops))
    }

    /// The robot of `mission`, where a person may have it held ([`Self::hold_by_person`]).
    fn may_be_held(&self, mission: MissionId, inputs: &[RobotInput]) -> Result<Uuid, HoldRefusal> {
        if self.held.contains_key(&mission) {
            return Err(HoldRefusal::AlreadyHeld);
        }
        if self.live_of(&[mission]).is_empty() || self.orders.record_of_mission(mission).is_none() {
            return Err(HoldRefusal::Unknown);
        }
        if self.withdrawn.contains_key(&mission) {
            return Err(HoldRefusal::BeingCancelled);
        }
        let (robot, _) = self.may_carry(mission).ok_or(HoldRefusal::NothingAboard)?;
        // One not heard since a restart is no robot gone quiet: it may say in a moment that it
        // is at the work, and the work of one that never does is held by itself.
        let input = inputs.iter().find(|i| i.robot_id == robot && !i.silent);
        let says = |i: &RobotInput| i.said_on().is_some_and(|t| self.is_or_was_of(mission, t));
        if input.is_some_and(|i| self.may_be_had(mission) || says(i)) {
            return Err(HoldRefusal::AtWork);
        }
        Ok(robot)
    }

    /// Notes which work a person may have held as this tick leaves it, and since when.
    ///
    /// Every mission is gone through on every tick, so the judgement is asked only of those
    /// that may pass it: with nothing out at a robot, or a robot nobody hears, and not of work
    /// yet to begin but where it begins by putting down what is aboard.
    pub(super) fn note_what_may_be_held(&mut self, inputs: &[RobotInput]) {
        let now = self.clock.sim_time_ms();
        let heard = inputs.iter().filter(|i| !i.silent).map(|i| i.robot_id);
        let heard: HashSet<Uuid> = heard.collect();
        let waits = |mission: &&Mission| {
            let robot = self.mission_robot.get(&mission.id());
            robot.is_some_and(|robot| {
                if Self::under_way(mission) {
                    !heard.contains(robot) || Self::between_tries(mission)
                } else {
                    !mission.state().is_terminal() && crate::payload_hold::starts_laden(mission)
                }
            })
        };
        let may = self.missions.iter().filter(waits).map(Mission::id);
        let may = may.filter(|m| self.may_be_held(*m, inputs).is_ok());
        let since = may.map(|m| (m, *self.may_be_held_since.get(&m).unwrap_or(&now)));
        self.may_be_held_since = since.collect();
    }

    /// Whether to offer a person to have `mission` held ([`Self::hold_by_person`]): it would be
    /// taken, and would have been for [`HOLD_OFFERED_AFTER_MS`].
    #[must_use]
    pub fn can_hold(&self, mission: MissionId) -> bool {
        let since = self.may_be_held_since.get(&mission);
        let lasted = since.map(|since| self.clock.sim_time_ms().saturating_sub(*since));
        lasted.is_some_and(|lasted_ms| lasted_ms >= HOLD_OFFERED_AFTER_MS)
    }

    /// Fails where the upstream may not withdraw an order and a person has no way to end it
    /// either: its work is not held, and may not be. Every tick of every test of this crate
    /// goes through it. A robot heard at its work comes to an end of that.
    #[cfg(test)]
    pub(super) fn witness_ways_to_end(&self, inputs: &[RobotInput]) {
        for mission in self.missions.iter().filter(|m| !m.state().is_terminal()) {
            let id = mission.id();
            if self.orders.record_of_mission(id).is_none()
                || self.held.contains_key(&id)
                || self.payload_of(id).is_none()
            {
                continue;
            }
            let way = self.may_be_held(id, inputs);
            assert!(
                matches!(way, Ok(_) | Err(HoldRefusal::AtWork)),
                "mission {id} may be neither withdrawn nor held: {way:?}"
            );
        }
    }

    /// The robot that carries, or may carry, the payload of `mission`, with whether it is
    /// aboard, where it is and how that is known. `None` for a mission of no order, bound to
    /// no robot, ended, or with nothing aboard.
    pub(super) fn may_carry(&self, mission: MissionId) -> Option<(Uuid, Judged)> {
        let robot = *self.mission_robot.get(&mission)?;
        let spec = self.orders.record_of_mission(mission)?.order().spec();
        // A software update carries no payload, nor does a move without a pick
        // or drop: nothing to hold. A move pinned to a robot can carry steps
        // that take a payload off it.
        let handles_payload = spec
            .steps
            .iter()
            .any(|step| matches!(step.kind, StepKind::Pick | StepKind::Drop));
        match spec.intent {
            OrderIntent::SoftwareUpdate { .. } => return None,
            OrderIntent::Move { .. } if !handles_payload => return None,
            _ => {}
        }
        let mission = self.missions.of_id(mission)?;
        if mission.state().is_terminal() || self.drop_not_aboard(mission) {
            return None;
        }
        let mut judged = crate::payload_hold::judge_reported(
            mission,
            robot,
            &self.failed_unstarted,
            &self.handshake_failures,
            self.reads_at_failed_handshake(robot, mission),
        );
        judged.at = judged.at.since(self.wall_ms());
        (judged.judgement != PayloadJudgement::Absent).then_some((robot, judged))
    }

    /// The robot of `mission`, stopped for `cause`, where the payload it was said to have put
    /// down may be with it still, as for [`Self::step_in_doubt`]: it was to drive on and does
    /// not come out of the dock, which it `refused` where that is what holds the work. Work
    /// stopped for anything else has nothing against that word.
    fn may_carry_after_all(
        &self,
        mission: MissionId,
        cause: EndReason,
        refused: Option<&RefusedWork>,
    ) -> Option<(Uuid, Judged)> {
        let stays = matches!(
            cause,
            EndReason::TaskFailed | EndReason::EmergencyStop | EndReason::CircuitBreaker
        );
        let robot = *self.mission_robot.get(&mission)?;
        let in_dock = refused.is_some_and(|refused| refused.in_dock);
        let step = self.step_left_in_dock(mission, robot)?;
        let in_doubt = stays && (in_dock || step.is_done_unreported());
        (in_doubt && step.task_type() == "drop").then(|| (robot, Judged::unknown()))
    }

    /// The pick or drop of `mission` that is done and may not be after all, while `robot` still
    /// stands where it worked at it ([`Self::step_left_in_dock`]): a robot whose payload hangs
    /// in the dock, or is not where the fleet says, does not come out.
    ///
    /// One done with no word of the robot's is in doubt for that alone: a person may be wrong,
    /// and so may what the fleet went by. The robot's own word that it finished is in doubt
    /// only while the work is held because the robot said since that its payload or its fork
    /// may be between it and the port: whatever else keeps it there passes by itself.
    pub(super) fn step_in_doubt(&self, mission: MissionId, robot: Uuid) -> Option<&Task> {
        let hold = self.held.get(&mission);
        let refused = hold.and_then(|hold| hold.refused.as_ref());
        let in_dock = refused.is_some_and(|refused| refused.in_dock);
        self.step_left_in_dock(mission, robot)
            .filter(|step| in_dock || step.is_done_unreported())
    }

    /// The pick or drop done last, while `robot` still stands where it worked at it and the
    /// drive right after it is still to be done.
    ///
    /// Where the robot stands is what tells that it has not left. How far the drive got does
    /// not: a robot refuses it, fails it before it says it started, or says so as it takes it
    /// and fails it where it stands, and the fleet does not keep which over a restart. It
    /// also tells of a robot people have driven out by hand. One not heard, not localized or
    /// off the node counts as out of the dock, and so does one that took the fleet's own move
    /// out, or may have.
    pub(super) fn step_left_in_dock(&self, mission: MissionId, robot: Uuid) -> Option<&Task> {
        let took = |m: &ParkMove| m.accepted || self.sent_unanswered(m.task).is_some();
        if self.wait_moves.get(&robot).is_some_and(took) {
            return None;
        }
        let step = self.missions.of_id(mission);
        let step = step.and_then(crate::payload_hold::done_before_a_drive)?;
        let (world, place) = self.world.as_ref().zip(step.target())?;
        let &(x, y) = self.places_now.get(&robot)?;
        (world.stood_at(x, y) == Some(world.node_of(place))).then_some(step)
    }

    /// The pick or drop held `mission` stopped in: the one it would do next, where that went
    /// out already or is what the robot refused or could not be sent, or a pick that did not go
    /// out whatever held the work, or the one done last where that is in doubt
    /// ([`Self::step_in_doubt`], [`Self::drop_in_doubt`]).
    ///
    /// Before its pick the robot stands at the port with nothing to tell on which side the
    /// payload is, so a person is asked, and one who put it on the robot has the pick be done.
    fn stopped_step(&self, mission: MissionId, robot: Uuid) -> Option<&Task> {
        let hold = self.held.get(&mission);
        let of_it = hold.is_some_and(Hold::is_of_next_step);
        let next = self.missions.of_id(mission);
        let of_it = of_it || next.is_some_and(crate::payload_hold::has_yet_to_pick);
        next.and_then(|next| crate::payload_hold::stopped_handover(next, of_it))
            .or_else(|| self.step_in_doubt(mission, robot))
            .or_else(|| self.drop_in_doubt(mission))
    }

    /// The drop held `mission` did last, where its payload is, or may be, aboard all the same.
    ///
    /// It stays in doubt wherever the robot stands, unlike a pick ([`Self::step_in_doubt`]): a
    /// robot that has left the dock has taken with it what was picked, and what was to be put
    /// down as well. With the drop kept for done, the work would go on to its end, and the
    /// order be completed, with the payload on the robot.
    fn drop_in_doubt(&self, mission: MissionId) -> Option<&Task> {
        let hold = self.held.get(&mission)?;
        let live = self.missions.of_id(mission)?;
        crate::payload_hold::put_down_last(live)
            .filter(|_| hold.judgement != PayloadJudgement::Absent)
    }

    /// Whether the payload can be put down once more by `drop`, a drop of `mission` done
    /// before whose `robot` is not at it any more: the robot is heard, and from where `inputs`
    /// have it a way leads to a place the world still has. Returns the node to drive to.
    fn way_back_to(
        &self,
        mission: MissionId,
        robot: Uuid,
        drop: TaskId,
        inputs: &[RobotInput],
    ) -> Option<String> {
        let world = self.world.as_ref()?;
        let place = self.find_task(drop.as_uuid())?.target()?;
        let node = world.place_node(place)?;
        world
            .equipment_step(place, TransferDirection::Deliver)
            .ok()?;
        let mut heard = inputs.iter().filter(|i| i.heard && !i.silent);
        let input = heard.find(|i| i.robot_id == robot)?;
        let delivery = Delivery {
            drive: None,
            drop: Some(drop),
        };
        self.leads_there(world, mission, delivery, Some(input), node)
            .then(|| node.to_owned())
    }

    /// Holds each mission whose robot has its payload aboard, or may, and keeps refusing the
    /// work. The upstream may not withdraw such an order and the work goes to no other robot,
    /// so without a hold nobody could end it: held, a person settles where the payload is, or
    /// has the work go on. Work with nothing aboard waits: the upstream may withdraw it.
    ///
    /// How long a refusal is let pass, as a robot may refuse for a moment and then take the
    /// work, hangs on what it says ([`Self::is_for_a_person`]). None is held while an answer
    /// is awaited: the robot may have taken it this time.
    pub(super) fn hold_refused_work(&mut self, inputs: &[RobotInput]) {
        let mut refused: Vec<(MissionId, RefusedWork)> = Vec::new();
        for (task, refusal) in &self.refusals {
            let input = inputs.iter().find(|i| i.robot_id == refusal.robot);
            let work = self.mission_of_task(*task).filter(|m| {
                !self.held.contains_key(m)
                    && !self.withdrawn.contains_key(m)
                    && self.sent_unanswered(*task).is_none()
            });
            let Some((input, mission)) = input.zip(work) else {
                continue;
            };
            if let Some(in_dock) = self.is_for_a_person(mission, *task, refusal, input) {
                let reason = refusal.reason.clone();
                refused.push((mission, RefusedWork { reason, in_dock }));
            }
        }
        refused.sort_unstable_by_key(|(mission, _)| *mission);
        for (mission, refused) in refused {
            tracing::warn!(%mission, reason = %refused.reason, "the robot keeps refusing work whose payload it may carry");
            let (cause, outcome) = (EndReason::TaskFailed, HeldOutcome::MissionFailed);
            // Nothing of it is out: the robot refused all it was sent.
            self.try_hold_refused(mission, cause, outcome, Some(refused));
        }
    }

    /// Whether `refusal`, of `task` of `mission`, is a person's matter by now, and with that
    /// whether it is that the robot does not come out of the dock
    /// ([`RefusedWork::in_dock`]). `None` while the robot may take the work by itself yet, or
    /// has no payload of it:
    ///
    /// - The step before is in doubt ([`Self::step_in_doubt`]): once the robot stands under a
    ///   fault or an alarm that keeps work from it, or has refused for
    ///   [`REFUSAL_ALARM_AFTER_MS`], for what puts that step in doubt.
    /// - Its load sensor, that of the slot it was told, is against the work, with none there to
    ///   put down or one there as it is to pick: once it has said so for as long, and does not read otherwise now. A
    ///   sensor may read wrong for a moment.
    /// - Anything else: once it has refused for [`REFUSAL_HOLD_AFTER_MS`].
    ///
    /// Each limit is reached by a refusal and not by the clock ([`Refusal::lasted_ms`]): a
    /// robot not asked since may take the work by now, and is asked as the limit is reached
    /// ([`Refusal::is_due`]).
    ///
    /// The last two go by the judgement a withdrawal is refused by ([`Self::may_carry`]), so
    /// that no work is left that the upstream may not end and a person cannot. Whether its
    /// pick is done does not say it: one that goes out again may have left the payload aboard.
    fn is_for_a_person(
        &self,
        mission: MissionId,
        task: Uuid,
        refusal: &Refusal,
        input: &RobotInput,
    ) -> Option<bool> {
        let reason = refusal.reason.as_str();
        let hangs = [PAYLOAD_BETWEEN, LIFT_BETWEEN].contains(&reason);
        let step = self.step_left_in_dock(mission, refusal.robot);
        let unreported = step.is_some_and(Task::is_done_unreported);
        if step.is_some() && (hangs || unreported) {
            let lasted_ms = if unreported {
                refusal.lasted_ms()
            } else {
                refusal.reason_lasted_ms()
            };
            let mut alarms = input.reported_alarms.iter();
            let stopped = input.reported_fault != RobotFaultState::None
                || alarms.any(ReportedAlarm::refuses_work);
            let long = lasted_ms >= REFUSAL_ALARM_AFTER_MS;
            return (stopped || long).then_some(true);
        }
        let load = match self.find_task(task) {
            Some(task) if self.slots_of(refusal.robot).is_some() => {
                self.reads_at(refusal.robot, task)
            }
            _ => input.reported_load,
        };
        let reads_against = match reason {
            NOTHING_TO_HAND_OVER => load != Some(true),
            ALREADY_CARRYING => load != Some(false),
            _ => false,
        };
        let by_sensor = reads_against && refusal.reason_lasted_ms() >= REFUSAL_ALARM_AFTER_MS;
        let long = refusal.lasted_ms() >= REFUSAL_HOLD_AFTER_MS;
        ((by_sensor || long) && self.may_carry(mission).is_some()).then_some(false)
    }

    /// Moves on the tasks of `mission` whose answers are still to come as if their robot had
    /// taken them.
    pub(super) fn count_unanswered_as_sent(&mut self, mission: MissionId) {
        let tasks = self.missions.of_id(mission).map(|m| m.dag().tasks());
        let unanswered: Vec<Uuid> = tasks
            .into_iter()
            .flatten()
            .filter(|t| t.state() == TaskState::Pending)
            .map(|t| t.id().as_uuid())
            .filter(|t| self.sent_unanswered(*t).is_some())
            .collect();
        for task in unanswered {
            if let Some(task) = self.find_task_mut(task)
                && task.assign().is_ok()
            {
                let _ = task.dispatch();
            }
        }
    }

    /// Tell the upstream an order is held, where the site asks for it.
    pub(super) fn report_held(
        &mut self,
        external_id: &str,
        order_id: OrderId,
        cause: EndReason,
        at: Located,
    ) {
        if self.site.exception_report == ExceptionReport::Notify {
            self.report_ended(
                external_id,
                order_id,
                HostOrderState::Exception,
                None,
                Some(Ending {
                    reason: Some(cause),
                    at,
                    equipment: None,
                }),
            );
        }
    }

    /// Tell the upstream a held order's work runs again, where it was told of
    /// the hold.
    pub(super) fn report_running_again(&mut self, order_id: OrderId) {
        if self.site.exception_report != ExceptionReport::Notify {
            return;
        }
        let Some(external_id) = self
            .orders
            .records()
            .iter()
            .find(|r| r.order().id() == order_id && !r.order().state().is_terminal())
            .map(|r| r.external_id().to_owned())
        else {
            return;
        };
        self.report_upstream(&external_id, order_id, HostOrderState::Processing, None);
    }

    /// Hold every live mission of `order` apart for a person, whatever its
    /// payload: the fleet runs before this boot kept dying while it was under
    /// way, and running it again may take this run down too. What of it a robot has,
    /// or may have with its answer still to come, is taken back, and nothing more is
    /// assigned until a person resumes or settles it; a mission bound to no robot
    /// holds the nil robot. An update with only its hold left stands as it is:
    /// nothing of it runs on a robot, and cancelled it would free one that may be
    /// being installed. Returns how many missions it held, and the `(robot, task)`
    /// pairs of the work to be stopped.
    pub fn quarantine_order(&mut self, order: Uuid) -> (usize, Vec<(Uuid, Uuid)>) {
        let order_id = OrderId::from_uuid(order);
        let missions = self.orders.missions_of(order_id).to_vec();
        let since_ms = self.clock.sim_time_ms();
        let mut held = 0;
        let mut stops = Vec::new();
        for mission_id in missions {
            if self.held.contains_key(&mission_id) {
                continue;
            }
            let Some(idx) = self.missions.iter().position(|m| m.id() == mission_id) else {
                continue;
            };
            // Nothing more of work taken away goes out, so it cannot take this run down.
            if self.missions[idx].state().is_terminal()
                || Self::only_hold_left(&self.missions[idx])
                || self.withdrawn.contains_key(&mission_id)
            {
                continue;
            }
            let robot = self.mission_robot.get(&mission_id).copied();
            let mission = &self.missions[idx];
            let Judged { judgement, at } = match robot {
                Some(_) if self.drop_not_aboard(mission) => Judged {
                    judgement: PayloadJudgement::Absent,
                    at: Located::unknown(),
                },
                Some(robot) => crate::payload_hold::judge(mission, robot, &self.failed_unstarted),
                None => Judged::unknown(),
            };
            let at = at.since(self.wall_ms());
            let out = self.stop_tasks_out(mission_id).into_iter();
            stops.extend(out.filter_map(|(task, had, _)| Some((had.or(robot)?, task))));
            if let Some(robot) = robot {
                self.end_route_of(robot, mission_id);
            }
            let stop = self.identity_stop(mission_id);
            let put_away = self.is_to_be_put_away(mission_id);
            let mut kept = Hold {
                robot: robot.unwrap_or_else(Uuid::nil),
                cause: EndReason::RestartSuspect,
                judgement,
                place: at.place,
                grounds: at.grounds,
                outcome: HeldOutcome::MissionFailed,
                since_ms,
                resumable: false,
                withdrawn: false,
                place_given: false,
                unread: false,
                mismatched: false,
                put_away: None,
                refused: None,
                blocked_by: None,
                hangs: false,
                held_with: None,
                kept_by: None,
                word_to_come: false,
            };
            if let Some(stop) = stop.filter(|_| judgement != PayloadJudgement::Absent) {
                stop.stamp(&mut kept, put_away);
            }
            self.held.insert(mission_id, kept);
            held += 1;
        }
        if held > 0 {
            let external_id = self
                .orders
                .records()
                .iter()
                .find(|r| r.order().id() == order_id)
                .map(|r| r.external_id().to_owned())
                .unwrap_or_default();
            self.report_held(
                &external_id,
                order_id,
                EndReason::RestartSuspect,
                Located::unknown(),
            );
            tracing::warn!(%order_id, held, "order quarantined: the runs before kept dying with it under way");
        }
        (held, stops)
    }

    /// The held missions as the console lists them, one row each.
    #[must_use]
    pub fn held_missions(&self) -> Vec<crate::wire::HeldMission> {
        let name = |value: serde_json::Value| {
            value
                .as_str()
                .or_else(|| value.get("kind").and_then(serde_json::Value::as_str))
                .unwrap_or_default()
                .to_owned()
        };
        self.held
            .iter()
            .filter_map(|(mission, hold)| {
                let record = self.orders.record_of_mission(*mission)?;
                let mut place = crate::wire::PayloadPlaceWire::from(&hold.place);
                if let PayloadPlace::OnRobot { robot } = hold.place {
                    place.node_id = self.stands_at(robot);
                }
                Some(crate::wire::HeldMission {
                    order_id: record.order().id().to_string(),
                    external_id: record.external_id().to_owned(),
                    mission_id: mission.to_string(),
                    robot_id: hold.robot.to_string(),
                    slot: self.slot_of_mission(mission.as_uuid()),
                    held_with: hold.held_with.map(|keeper| keeper.to_string()),
                    kept_by: hold.kept_by.map(|keeper| keeper.to_string()),
                    cause: name(serde_json::to_value(hold.cause).unwrap_or_default()),
                    judgement: name(serde_json::to_value(hold.judgement).unwrap_or_default()),
                    outcome: name(serde_json::to_value(hold.outcome).unwrap_or_default()),
                    place,
                    waits_for: if hold.unread {
                        Some("payload_id".to_owned())
                    } else {
                        hold.waits_for_word().then(|| "destination".to_owned())
                    },
                    payload_identity: self
                        .payload_identity(record.order().id().as_uuid())
                        .map(Into::into),
                    evidence: hold
                        .grounds
                        .map(|g| name(serde_json::to_value(g.evidence).unwrap_or_default())),
                    known_at_ms: hold.grounds.and_then(|g| g.known_at_ms),
                    since_ms: hold.since_ms,
                    resumable: hold.resumable,
                    can_resume: hold.may_go_on()
                        || self
                            .pick_to_make_again(*mission, hold.robot)
                            .is_some_and(|_| hold.may_go_on_but_for_its_id()),
                    refused_reason: hold.refused.as_ref().map(|r| r.reason.clone()),
                    blocked_by: hold.blocked_by.clone(),
                    can_redirect: if hold.of_identity() {
                        hold.judgement == PayloadJudgement::Present
                            && self.put_down_elsewhere(*mission).is_some()
                    } else {
                        self.redirect_leg(*mission).is_some()
                    },
                    on_mismatch: self
                        .on_other_id(*mission, hold)
                        .filter(|_| hold.unread)
                        .map(|does| does.as_str().to_owned()),
                    not_put_away: hold.not_put_away().map(|(why, _)| why.as_str().to_owned()),
                    stopped_in: self
                        .stopped_step(*mission, hold.robot)
                        .map(|step| step.task_type().to_owned()),
                    stopped_step_done: self
                        .stopped_step(*mission, hold.robot)
                        .is_some_and(|step| step.state() == TaskState::Completed),
                    can_finish_midway: self.finishes_midway(*mission, hold.robot),
                })
            })
            .collect()
    }

    /// The order `task` belongs to; `None` for a task the fleet made itself
    /// (charging, parking) or does not hold.
    #[must_use]
    pub fn order_of_task(&self, task: Uuid) -> Option<Uuid> {
        self.order_of_mission(self.mission_of_task(task)?.as_uuid())
    }

    /// The order `mission` belongs to.
    #[must_use]
    pub fn order_of_mission(&self, mission: Uuid) -> Option<Uuid> {
        let mission = MissionId::from_uuid(mission);
        self.orders
            .record_of_mission(mission)
            .map(|r| r.order().id().as_uuid())
    }

    /// The held missions an act on `mission` covers: the mission itself and,
    /// once missions couple into groups (ADR-021 ⓓ), the members its coupling
    /// holds with it — a formation holds the whole group, a handoff or an
    /// independent group only that mission.
    fn hold_scope(&self, mission: MissionId) -> Vec<MissionId> {
        if self.held.contains_key(&mission) {
            vec![mission]
        } else {
            Vec::new()
        }
    }

    /// A person has a held mission go on: the same robot carries on from the leg that
    /// stopped. An order not wanted any more goes on where the upstream has said since that
    /// its payload goes, and ends there as it would have when it was held. One whose payload
    /// outstayed its limit as it was held ends overdue there. Returns the robot, whose
    /// circuit breaker the caller clears.
    ///
    /// # Errors
    /// [`HoldError::NotHeld`] for a mission not held;
    /// [`HoldError::NotResumable`] for one whose order was withdrawn or is overdue, with no
    /// word since of where its payload goes.
    pub fn resume_held(&mut self, mission: Uuid) -> Result<Uuid, HoldError> {
        self.resume_from(mission, None, &[])
    }

    /// [`Self::resume_held`] from where the payload is: `found` by the person, or else as the
    /// hold knows it.
    ///
    /// A pick whose payload is aboard is done, and so is a drop whose payload is at the
    /// equipment; either would otherwise be done over. With nothing left after it the mission
    /// ends as its robot would have ended it. Stuck between the two, the robot finishes the
    /// transfer from there. Where nobody says and it is not known, the step runs again. See
    /// ADR-085.
    ///
    /// A step that is done and in doubt ([`Self::step_in_doubt`], [`Self::drop_in_doubt`]) is
    /// one it stopped in too: found elsewhere than it was taken to be, its payload has the
    /// step done over, and found there the drive goes out again. With nobody saying, the drive
    /// goes out again as well, but for a drop whose payload the hold knows to be aboard: that
    /// is done over. A robot not at its drop any more drives back to it first, as `inputs` have
    /// it. A payload nobody could identify is not waited for once it is to be picked again: by
    /// a pick done over, or by one that stopped whose payload a person finds at the equipment.
    /// Nor does one put on the robot for a pick that never went out go on unidentified, where
    /// the fleet reads its type ([`Self::note_done_unsent`]).
    ///
    /// # Errors
    /// As [`Self::resume_held`], [`HoldError::PayloadNotAboard`] for a payload found at
    /// equipment by work that stopped on its way, [`HoldError::NotMidway`] for one found
    /// between where [`Self::finishes_midway`] says no, [`HoldError::PayloadReadAboard`] for
    /// one found put down that the robot reads aboard, in the dock or out of it,
    /// [`HoldError::CannotPutDownThere`] for one to be put down again with no way back there,
    /// [`HoldError::RobotStandsForAnother`] while other held work keeps the robot where it is
    /// ([`Self::kept_by`]), and [`HoldError::NotConfirmedAboard`] where nobody says where it is after a drop in
    /// doubt and the robot is not heard to. Nothing is changed then.
    pub fn resume_from(
        &mut self,
        mission: Uuid,
        found: Option<PayloadFound>,
        inputs: &[RobotInput],
    ) -> Result<Uuid, HoldError> {
        let id = MissionId::from_uuid(mission);
        let hold = self.hold_let_go(id, inputs)?;
        let live = self.missions.of_id(id);
        // Of a pick that never went out only a person's word says that it is done.
        let known = hold.judgement == PayloadJudgement::Present
            && !live.is_some_and(crate::payload_hold::has_yet_to_pick);
        let (robot, said) = (hold.robot, found.is_some());
        let found = found.or(known.then_some(PayloadFound::OnRobot));
        let midway = found == Some(PayloadFound::Between);
        let put_down = live.and_then(crate::payload_hold::put_down_last);
        let stopped_in = self.stopped_step(id, robot);
        // Done by the robot's word, which the hold has in doubt, with nobody to say otherwise.
        let doubted = stopped_in.filter(|step| step.state() == TaskState::Completed);
        let doubted = doubted.filter(|_| found.is_none()).map(Task::id);
        let stopped = stopped_in.or(put_down).map(|step| {
            let pick = step.task_type() == "pick";
            let is_done = found.map(|found| found == PayloadFound::where_done(pick));
            (
                step.id(),
                pick,
                step.state() == TaskState::Completed,
                is_done,
            )
        });
        let over = match stopped {
            Some((step, pick, true, Some(false))) => Some((step, pick)),
            _ => None,
        };
        // Between the two, or with nobody saying, a pick that stopped may go on with the
        // payload that was not read. At the equipment, it takes that up and reads it anew.
        let picks_again = match stopped {
            Some((_, true, false, _)) => found == Some(PayloadFound::AtEquipment),
            _ => over.is_some_and(|(_, pick)| pick),
        };
        if !(hold.may_go_on() || picks_again && hold.may_go_on_but_for_its_id()) {
            return Err(why_not(hold));
        }
        if midway && !self.finishes_midway(id, robot) {
            return Err(HoldError::NotMidway);
        }
        let drops = matches!(stopped, Some((_, false, ..)));
        self.check_against_sensor(id, robot, found.filter(|_| drops), inputs)?;
        let off_its_drop = matches!(stopped, Some((_, false, true, _)))
            && self.step_left_in_dock(id, robot).is_none();
        let back_to = match over {
            Some((step, _)) if off_its_drop => {
                let node = self.way_back_to(id, robot, step, inputs);
                Some(node.ok_or(HoldError::CannotPutDownThere)?)
            }
            _ => None,
        };
        let done = match (stopped, found) {
            (Some((step, _, false, Some(true))), _) => Some(step.as_uuid()),
            (None, Some(PayloadFound::AtEquipment)) => return Err(HoldError::PayloadNotAboard),
            _ => None,
        };
        // A person had sent it on to put the payload down elsewhere than the order says.
        // Put down there, it is no delivery; aboard, it goes where the order says.
        if self.drops_elsewhere(id) && !midway {
            if done.is_some() {
                return Err(HoldError::PayloadNotAboard);
            }
            self.turn_home(id);
        }
        if let Some(step) = done {
            self.note_done_unsent(step);
            if let Some(task) = self.find_task_mut(step) {
                task.reconcile_state(TaskState::Completed);
                // Neither the equipment's signals nor its sensors saw this end of it.
                task.note_signalled(false);
                task.note_port_senses(false);
                if said {
                    task.note_said_done();
                } else {
                    task.note_taken_for_done();
                }
            }
            self.note_task_completed(step, robot);
            // No report of the robot's ended it for its sensor to bear out.
            if let Some(task) = self.find_task_mut(step) {
                task.note_load_agreed(false);
            }
        }
        // Neither its signals nor what the sensors read as it ended bear out what is in doubt
        // all the same: the robot leaves with a load that is not known, is not remembered as
        // empty, and the upstream is told of none of them.
        if let Some(task) = doubted.and_then(|step| self.find_task_mut(step.as_uuid())) {
            task.note_borne_out_by_nothing();
        }
        let was_read = picks_again && self.is_read(id);
        if picks_again && let Some(hold) = self.held.get_mut(&id) {
            hold.unread = false;
        }
        // What goes on is the new try of a step done over, and nothing of one that is done.
        let step = match stopped {
            Some((step, _, true, _)) => over.and_then(|_| self.do_over(id, step, back_to)),
            Some((step, ..)) => Some(step.as_uuid()),
            None => None,
        };
        // With nothing left, the next tick ends the mission as one its robot brought to its
        // end: the payload where the last step leaves it, a withdrawn order withdrawn.
        self.resume_as_it_is(mission)?;
        // Told already where the site has the upstream hear of holds.
        if was_read && self.site.exception_report != ExceptionReport::Notify {
            self.tell_reading(id);
        }
        if let Some(task) = step.and_then(|step| self.find_task_mut(step)) {
            task.note_midway(midway);
            task.note_aboard_again(match found {
                Some(PayloadFound::OnRobot) => Some(true),
                Some(PayloadFound::AtEquipment) => Some(false),
                Some(PayloadFound::Between) | None => None,
            });
        }
        Ok(robot)
    }

    /// Refuses to have `mission`, which stopped in a drop or whose last drop is in doubt, go on
    /// by a word against what its `robot` reads, or with neither: `found` at the equipment while
    /// the robot, as `inputs` have it, reads the payload aboard, and nothing found while the
    /// robot is not heard to say.
    ///
    /// In the dock the fork may stand under a payload that is down, and the word be right. It is
    /// refused all the same: with nothing left after the drop the order would be completed at
    /// once, and nothing would tell of a payload that is on the robot. So it is by what a robot
    /// out of contact read last: nothing has told since that the payload came off. One not heard
    /// since the fleet started has read nothing the fleet knows of.
    ///
    /// A robot that works by slots is asked of the slot the drop is out of
    /// ([`Self::reads_in_hand`]).
    fn check_against_sensor(
        &self,
        mission: MissionId,
        robot: Uuid,
        found: Option<PayloadFound>,
        inputs: &[RobotInput],
    ) -> Result<(), HoldError> {
        let input = inputs.iter().find(|i| i.robot_id == robot && i.heard);
        let hears = input.is_some_and(|i| !i.silent);
        if found.is_none() && !hears && self.drop_in_doubt(mission).is_some() {
            return Err(HoldError::NotConfirmedAboard);
        }
        let slot = self.in_hand(mission, robot).slot();
        let whole = slot.is_none() && self.slots_of(robot).is_none();
        let last = || (whole && self.last_read_loaded.contains(&robot)).then_some(true);
        let reads = input.and_then(|i| match slot.as_deref() {
            Some(slot) => {
                let mut slots = i.reported_slot_loads.iter();
                slots.find(|read| read.slot == slot)?.load
            }
            None => i.reported_load.filter(|_| whole),
        });
        let reads = reads.or_else(|| self.reads_in_hand(robot, mission));
        let reads = reads.or_else(last);
        if found == Some(PayloadFound::AtEquipment) && reads == Some(true) {
            return Err(HoldError::PayloadReadAboard);
        }
        Ok(())
    }

    /// Has `step` of `mission`, which was taken for done, be done over by a new try, with a
    /// drive to `back_to` before it where the robot is not at it any more. Returns that try.
    /// What was read of the payload, or said of which it is, was of the try before; what a
    /// person said of it stays with their act in the ledger.
    fn do_over(
        &mut self,
        mission: MissionId,
        step: TaskId,
        back_to: Option<String>,
    ) -> Option<Uuid> {
        let again = self.find_task(step.as_uuid())?.not_done_after_all();
        let next = again.id();
        let id = next.as_uuid();
        self.replace_task(mission, step, again);
        self.task_robot.remove(&step.as_uuid());
        if let Some(node) = back_to {
            let record = self.orders.record_of_mission(mission);
            let extra = record.and_then(|r| r.order().spec().extra_json.as_ref());
            let drive = drive_to(&node, extra);
            self.missions
                .change_tasks(mission, |dag| dag.insert_before(next, drive));
        }
        tracing::info!(%mission, %step, again = %id, "a step that was taken for done is done over: its payload was found elsewhere");
        Some(id)
    }

    /// The pick of held `mission` that is made again where a person finds its payload at the
    /// equipment: the one it stopped in, or the one done last while that is in doubt.
    fn pick_to_make_again(&self, mission: MissionId, robot: Uuid) -> Option<&Task> {
        let step = self.stopped_step(mission, robot);
        step.filter(|step| step.task_type() == "pick")
    }

    /// Whether `robot` can finish the pick or drop `mission` stopped in with the payload
    /// between it and the equipment: it says it can, and the port's protocol takes that up.
    /// Not once it has left the port.
    fn finishes_midway(&self, mission: MissionId, robot: Uuid) -> bool {
        let there = |step: &&Task| {
            step.state() != TaskState::Completed || self.step_in_doubt(mission, robot).is_some()
        };
        let step = self.stopped_step(mission, robot).filter(there);
        let work = step.and_then(|step| self.work_at_port(step));
        self.finish_midway.contains(&robot)
            && work.is_some_and(|work| work.protocol.is_some_and(|p| p.body.finish_midway))
    }

    /// Notes which robots finish a transfer from midway, as each announces it.
    pub(super) fn learn_who_finishes_midway(&mut self, inputs: &[RobotInput]) {
        use probe_fleet_interface::handover::features::TRANSFER_MIDWAY;
        self.finish_midway.clear();
        self.finish_midway.extend(inputs.iter().filter_map(|robot| {
            let announce = robot.handover.announce.as_ref()?;
            announce.carries(TRANSFER_MIDWAY).then_some(robot.robot_id)
        }));
    }

    /// Has a held mission go on for a person, its steps as they stand.
    fn resume_as_it_is(&mut self, mission: Uuid) -> Result<Uuid, HoldError> {
        let robot = self.go_on(mission, true)?;
        // To its own destination, whatever was to stop it before.
        self.to_wait.remove(&MissionId::from_uuid(mission));
        Ok(robot)
    }

    /// Takes `mission` out of hold, however that comes about, and with it the move to a wait
    /// node its robot was offered for the time of the hold and has not taken.
    pub(super) fn take_out_of_hold(&mut self, mission: MissionId) -> Option<Hold> {
        let hold = self.held.remove(&mission)?;
        self.let_go_untaken_wait_move(hold.robot);
        Some(hold)
    }

    /// Lets go the move to a wait node `robot` was sent on while its work was held, where it
    /// has not taken it: a robot that refuses to come out of a dock would be offered that move
    /// for good, ahead of the work that needs no way out. One it took is called back for the
    /// work.
    fn let_go_untaken_wait_move(&mut self, robot: Uuid) {
        let Some(wait) = self.wait_moves.get(&robot) else {
            return;
        };
        let task = wait.task;
        if wait.accepted || wait.aside || self.sent_unanswered(task).is_some() {
            return;
        }
        self.wait_moves.remove(&robot);
        self.reroutes.remove(&task);
        self.end_route(robot, task);
        self.note_ended_tasks([task]);
    }

    /// Has a held mission go on: `by_person`, or because what held it has cleared. A person's
    /// word takes a payload past its limit to its end, as the upstream's does; with none
    /// aboard, the limit ends the order.
    pub(super) fn go_on(&mut self, mission: Uuid, by_person: bool) -> Result<Uuid, HoldError> {
        let missions = self.hold_scope(MissionId::from_uuid(mission));
        let Some(first) = missions.first() else {
            return Err(HoldError::NotHeld);
        };
        if let Some(hold) = missions
            .iter()
            .map(|m| &self.held[m])
            .find(|h| !h.may_go_on())
        {
            return Err(why_not(hold));
        }
        let robot = self.held[first].robot;
        let order_id = self.order_of_mission(mission).map(OrderId::from_uuid);
        if by_person && let Some(order_id) = order_id {
            for mission in &missions {
                if self.may_carry(*mission).is_some() {
                    self.end_overdue_if_it_is(order_id, *mission, true);
                }
            }
        }
        self.go_on_to_the_place_given(&missions);
        if let Some(order_id) = order_id {
            self.report_running_again(order_id);
        }
        tracing::info!(%mission, %robot, "held mission resumed");
        Ok(robot)
    }

    /// [`Self::run_again`] to where the payloads of `missions` go. An order not wanted any
    /// more still ends as it would have: [`Self::winding_up`] keeps that.
    pub(super) fn go_on_to_the_place_given(&mut self, missions: &[MissionId]) {
        for mission in missions {
            if let Some(hold) = self.held.get(mission)
                && (hold.outcome != HeldOutcome::MissionFailed || hold.is_wrong())
            {
                let mut hold = hold.clone();
                hold.place_given = true;
                self.winding_up.insert(*mission, hold);
            }
        }
        self.run_again(missions);
    }

    /// Put held missions back to work: out of `held`, and every task not done
    /// back to `Pending` for the same robot.
    ///
    /// A drive that went out goes out again under a new name. The robot may have come to its
    /// end as it was stopped, and says so late, or lists it as done for good; it stands
    /// elsewhere since. Any other step keeps its name: a payload picked up or put down, or
    /// work done, is so whenever the robot says it, and is not to be done twice.
    fn run_again(&mut self, missions: &[MissionId]) {
        for &mission in missions {
            self.take_out_of_hold(mission);
            let tasks = self.missions.of_id(mission).map(|m| m.dag().tasks());
            let tasks = tasks.into_iter().flatten();
            let stopped: Vec<(TaskId, Option<Task>)> = tasks
                .filter(|t| t.state() != TaskState::Completed)
                .map(|t| {
                    let went_out = t.state() != TaskState::Pending || t.attempt() > 1;
                    let anew = went_out && t.task_type() == NAVIGATE;
                    (t.id(), anew.then(|| t.anew()))
                })
                .collect();
            for (task, anew) in stopped {
                self.forget_task_notes(task.as_uuid());
                if let Some(anew) = anew {
                    self.replace_task(mission, task, anew);
                } else if let Some(mission) = self.missions.of_id_mut(mission)
                    && let Some(task) = mission.dag_mut().task_mut(task)
                {
                    task.go_again();
                    task.note_aboard_again(None);
                }
            }
        }
    }

    /// Send a held mission on to `place`: its robot drives there instead of the
    /// leg it was on, and on arrival the order ends as a settlement there would
    /// end it (see [`Redirect`]). Returns the robot, whose circuit breaker the
    /// caller clears. Any held mission can go on, a withdrawn or overdue one too:
    /// taking the payload back somewhere is how that work is wound up. One held for what
    /// was read of its payload puts it down there ([`Self::redirect_to_put_down`]).
    ///
    /// # Errors
    /// [`HoldError::NotHeld`] for a mission not held;
    /// [`HoldError::UnknownPlace`] for a place the running world does not have
    /// or no move may end on ([`WorldContext::place_node`]);
    /// [`HoldError::RobotStandsForAnother`] as for [`Self::resume_from`];
    /// [`HoldError::NotRedirectable`] when more than one drive is left; and for a payload
    /// to be put down [`HoldError::NotConfirmedAboard`] and
    /// [`HoldError::CannotPutDownThere`]. Nothing is changed then.
    pub fn redirect_held(
        &mut self,
        mission: Uuid,
        place: &str,
        by: Option<&str>,
        inputs: &[RobotInput],
    ) -> Result<Uuid, HoldError> {
        let missions = self.hold_scope(MissionId::from_uuid(mission));
        let Some(&first) = missions.first() else {
            return Err(HoldError::NotHeld);
        };
        if self.hold_let_go(first, inputs)?.of_identity() {
            let sent = self.redirect_to_put_down(first, place, by, inputs);
            return sent.map_err(HoldError::from);
        }
        let node = self
            .world
            .as_ref()
            .and_then(|w| w.place_node(place))
            .map(str::to_owned)
            .ok_or(HoldError::UnknownPlace)?;
        let mut legs = Vec::new();
        for mission_id in &missions {
            let (leg, original) = self
                .redirect_leg(*mission_id)
                .ok_or(HoldError::NotRedirectable)?;
            legs.push((*mission_id, leg, original));
        }
        for (mission_id, leg, original) in legs {
            self.retarget(mission_id, leg, &node);
            self.send_on(mission_id, place, original, by);
        }
        Ok(self.run_sent_on(&missions, place))
    }

    /// Sends held `mission`, whose payload is another than its order's or one nobody could
    /// read, on to `place`, to put the payload down there by the place's own handshake. A
    /// mission that was to end with it aboard, for another order to put down, drives and
    /// drops there too: that order is not to carry it.
    ///
    /// The robot and the way there are judged as for a destination the upstream changes
    /// ([`Self::judge_destination`]).
    fn redirect_to_put_down(
        &mut self,
        mission: MissionId,
        place: &str,
        by: Option<&str>,
        inputs: &[RobotInput],
    ) -> Result<Uuid, NotSentOn> {
        let world = self.world.as_ref().ok_or(HoldError::UnknownPlace)?;
        let to = world
            .canonical_place(place, self.site.order_targets)
            .to_owned();
        let node = world.place_node(&to).ok_or(HoldError::UnknownPlace)?;
        let node = node.to_owned();
        if self.held[&mission].judgement != PayloadJudgement::Present {
            return Err(HoldError::NotConfirmedAboard.into());
        }
        let left = self.what_puts_it_down(mission);
        let left = left.ok_or(HoldError::NotRedirectable)?;
        let delivery = self.put_down_elsewhere(mission);
        let delivery = delivery.ok_or(HoldError::NotRedirectable)?;
        if left.drop.is_some() && self.is_put_down(mission, delivery, inputs) {
            return Err(HoldError::NotConfirmedAboard.into());
        }
        self.judge_destination(mission, delivery, &to, inputs)
            .map_err(NotSentOn::There)?;

        let mut original = None;
        if left.drop.is_some() {
            self.drive_there_again(mission);
            let left = self.what_puts_it_down(mission).unwrap_or(left);
            if let Some(drive) = left.drive {
                let drives = self.find_task(drive.as_uuid());
                original = drives.and_then(|t| t.target().map(str::to_owned));
                self.retarget(mission, drive, &node);
            }
            if let Some(drop) = left.drop {
                self.retarget(mission, drop, &to);
            }
        } else {
            self.add_drop_at(mission, &node, &to);
        }
        self.send_on(mission, place, original, by);
        Ok(self.run_sent_on(&[mission], place))
    }

    /// Sends each payload that is not its order's and is to be put away on to the site's
    /// put-away port, as a person sends one on, and keeps why for each that does not go: its
    /// robot waits with it from then on.
    ///
    /// Only a robot that stopped for a word of where the payload goes sets off: one that stands
    /// for a fault, an emergency stop or a person moves for the person who has it go on and
    /// nobody else, and so does one whose order is over. One whose sensor reads the payload
    /// gone does not set off at all. It is put off while the robot is not to be sent anywhere
    /// ([`may_set_off`]) and while the solution stops, unless the stop waits for what is held,
    /// and goes after that only where the payload is still aboard ([`PutAway::PutOff`]).
    /// Nothing is judged while a hand-over is awaited.
    pub(super) fn put_wrong_payloads_away(&mut self, inputs: &[RobotInput]) {
        if self.awaiting_handover {
            return;
        }
        let due = self
            .held
            .iter()
            .filter(|(_, hold)| matches!(hold.put_away, Some(PutAway::Due | PutAway::PutOff)));
        for mission in due.map(|(mission, _)| *mission).collect::<Vec<_>>() {
            // The solution that serves now may have it wait, or be carried on.
            let goes_elsewhere = self.held[&mission].place_given;
            let answer = if goes_elsewhere || !self.is_to_be_put_away(mission) {
                None
            } else {
                match self.put_away(mission, inputs) {
                    Ok(()) => continue,
                    Err(None) => Some(PutAway::PutOff),
                    Err(Some(why)) => {
                        tracing::warn!(%mission, why = why.as_str(), "a payload that is not its order's is not put away: its robot waits with it");
                        let port = self.site.put_away_at.clone();
                        Some(PutAway::Not { why, port })
                    }
                }
            };
            if let Some(hold) = self.held.get_mut(&mission) {
                hold.put_away = answer;
            }
        }
    }

    /// Sends held `mission` on to put its payload away. Refused with why it does not go, or
    /// with nothing where that is put off.
    fn put_away(
        &mut self,
        mission: MissionId,
        inputs: &[RobotInput],
    ) -> Result<(), Option<NotPutAway>> {
        let hold = &self.held[&mission];
        if !hold.is_for_a_word() || hold.is_of_an_order_over() {
            return Err(Some(NotPutAway::HeldOtherwise));
        }
        if hold.unread || self.stopping && !self.stop_waits_on_held {
            return Err(None);
        }
        if hold.judgement != PayloadJudgement::Present {
            return Err(Some(NotPutAway::NotAboard));
        }
        let robot = inputs.iter().find(|i| i.robot_id == hold.robot);
        if !robot.is_some_and(may_set_off) || self.kept_by(mission, hold.robot, inputs).is_some() {
            return Err(None);
        }
        let aboard = if hold.put_away == Some(PutAway::PutOff) {
            self.still_aboard(mission, hold)
        } else {
            self.reads_in_hand(hold.robot, mission) != Some(false)
        };
        if !aboard {
            return Err(Some(NotPutAway::NotAboard));
        }
        let world = self.world.as_ref().ok_or(None)?;
        let place = self.site.put_away_at.clone().ok_or(NotPutAway::NoPort)?;
        if !world.is_port(&place) {
            return Err(Some(NotPutAway::UnknownPort));
        }
        let cause = self.held[&mission].cause;
        let robot = self
            .redirect_to_put_down(mission, &place, None, inputs)
            .map_err(NotSentOn::of_putting_away)?;
        if let Some(redirect) = self.redirects.get_mut(&mission) {
            redirect.put_away = true;
        }
        if let Some(order) = self.order_of_mission(mission.as_uuid()) {
            self.put_aways.push(SentToPutAway {
                order,
                mission: mission.as_uuid(),
                robot,
                place,
                cause,
            });
        }
        Ok(())
    }

    /// The payloads set off to the site's put-away port since the last call, oldest first.
    pub fn take_put_aways(&mut self) -> Vec<SentToPutAway> {
        std::mem::take(&mut self.put_aways)
    }

    /// Has a mission that is done drive to `node` and put its payload down at `to`.
    fn add_drop_at(&mut self, mission: MissionId, node: &str, to: &str) {
        let record = self.orders.record_of_mission(mission);
        let extra = record.and_then(|r| r.order().spec().extra_json.as_ref());
        let drive = drive_to(node, extra);
        let Some(drop) = action_at(StepKind::Drop, to, extra) else {
            return;
        };
        let last = self.missions.of_id(mission).and_then(|m| {
            let order = m.dag().topological_order().ok()?;
            order.last().copied()
        });
        let Some(last) = last else {
            return;
        };
        let driven = drive.id();
        self.missions.change_tasks(mission, |dag| {
            dag.append_after(last, drive);
            dag.append_after(driven, drop);
        });
    }

    /// Keeps that `by` sent the hold of `mission` on to `place`, its last drive having gone
    /// to `original` before.
    fn send_on(
        &mut self,
        mission: MissionId,
        place: &str,
        original: Option<String>,
        by: Option<&str>,
    ) {
        let redirect = Redirect {
            hold: self.held[&mission].clone(),
            place: place.to_owned(),
            original,
            by: by.map(str::to_owned),
            put_away: false,
        };
        self.redirects.insert(mission, redirect);
    }

    /// Puts `missions`, sent on to `place`, back to work. Returns their robot.
    fn run_sent_on(&mut self, missions: &[MissionId], place: &str) -> Uuid {
        let mission = missions[0];
        let robot = self.held[&mission].robot;
        self.run_again(missions);
        if let Some(order_id) = self
            .order_of_mission(mission.as_uuid())
            .map(OrderId::from_uuid)
        {
            self.report_running_again(order_id);
        }
        tracing::info!(%mission, %robot, place, "held mission sent on elsewhere");
        robot
    }

    /// Where `robot` is taking a held payload it was sent on with, and who
    /// sent it: `None` for a robot carrying out no redirect. Of two it carries, the one of the
    /// task it is on.
    #[must_use]
    pub fn redirect_of(&self, robot: Uuid) -> Option<&Redirect> {
        let its = self.redirects.iter().filter(|(_, r)| r.hold.robot == robot);
        let its: Vec<(&MissionId, &Redirect)> = its.collect();
        let (_, first) = its.first()?;
        if its.len() == 1 {
            return Some(first);
        }
        let mut out = self.task_robot.iter().filter(|(_, of)| **of == robot);
        let on = out.find_map(|(task, _)| self.mission_of_task(*task));
        let now = its.iter().find(|(mission, _)| Some(**mission) == on);
        Some(now.map_or(first, |(_, redirect)| redirect))
    }

    /// The drive a held mission would be sent on with, and where it drove to: the
    /// one task left, when it is a drive. A pick or a drop still to come has no
    /// single leg to send elsewhere, nor has work whose last drop is in doubt: with that kept
    /// for done, the fleet would have the payload at the port whatever became of the drive.
    fn redirect_leg(&self, mission: MissionId) -> Option<(TaskId, Option<String>)> {
        let [leg] = self.open_tasks(mission)[..] else {
            return None;
        };
        if self.drop_in_doubt(mission).is_some() {
            return None;
        }
        (leg.task_type() == NAVIGATE).then(|| (leg.id(), leg.target().map(str::to_owned)))
    }

    /// What is left of `mission` to put its payload down somewhere: one drop, with the
    /// drive to it where that is still to come, or nothing where the mission ends with the
    /// payload aboard. `None` where more is left, or no payload it took on.
    fn what_puts_it_down(&self, mission: MissionId) -> Option<Delivery> {
        let open = self.open_tasks(mission);
        let drops = |t: &Task| t.task_type() == "drop";
        let drives = |t: &Task| t.task_type() == NAVIGATE;
        let (drive, drop) = match open[..] {
            [] if self.last_handover(mission) == Some(true) => (None, None),
            [last] if drops(last) => (None, Some(last)),
            [drive, drop] | [drop, drive] if drives(drive) && drops(drop) => {
                (Some(drive), Some(drop))
            }
            _ => return None,
        };
        Some(Delivery {
            drive: drive.map(Task::id),
            drop: drop.map(Task::id),
        })
    }

    /// The tasks by which held `mission` may put its payload down at another place: those
    /// that take it where its order says, or none where it ends with the payload aboard.
    /// `None` where more is left to do, or where the order does not tell which payload is put
    /// down where ([`Self::delivery_of`]).
    pub(super) fn put_down_elsewhere(&self, mission: MissionId) -> Option<Delivery> {
        let left = self.what_puts_it_down(mission)?;
        if left.drop.is_none() {
            return Some(left);
        }
        self.delivery_of(mission)
    }

    fn open_tasks(&self, mission: MissionId) -> Vec<&Task> {
        let tasks = self.missions.of_id(mission).map(|m| m.dag().tasks());
        let tasks = tasks.into_iter().flatten();
        tasks
            .filter(|t| t.state() != TaskState::Completed)
            .collect()
    }

    fn retarget(&mut self, mission: MissionId, task: TaskId, to: &str) {
        let mission = self.missions.of_id_mut(mission);
        if let Some(task) = mission.and_then(|m| m.dag_mut().task_mut(task)) {
            task.retarget(to.to_owned());
        }
    }

    /// Has the work of a mission sent on by `redirect` go to the order's own
    /// destination again: a resume drives there, and arriving at the place it was
    /// sent on to is no delivery.
    ///
    /// A drop that went out there keeps that place: until it is known how it ended, that is
    /// where the payload may be ([`Self::turn_home`]).
    fn turn_back(&mut self, mission: MissionId, redirect: &Redirect) {
        let left = self.what_puts_it_down(mission);
        let Some((drive, drop)) = left.and_then(|left| Some((left.drive, left.drop?))) else {
            if let Some(original) = &redirect.original
                && let Some((leg, _)) = self.redirect_leg(mission)
            {
                self.retarget(mission, leg, original);
            }
            return;
        };
        let untouched = self.find_task(drop.as_uuid()).is_some_and(|t| {
            t.state() == TaskState::Pending && self.sent_unanswered(drop.as_uuid()).is_none()
        });
        if !untouched {
            return;
        }
        match (drive, &redirect.original, self.own_drop(mission)) {
            (Some(drive), Some(original), Some(goes)) => {
                self.retarget(mission, drive, original);
                self.retarget(mission, drop, &goes);
            }
            _ => self.turn_home(mission),
        }
    }

    /// Where the order of `mission` has its last payload put down, by its own steps; `None`
    /// where that one stays aboard, whatever was put down before it.
    fn own_drop(&self, mission: MissionId) -> Option<String> {
        let spec = self.orders.record_of_mission(mission)?.order().spec();
        let mut steps = spec.steps.iter().rev();
        let last = steps.find(|step| matches!(step.kind, StepKind::Pick | StepKind::Drop))?;
        (last.kind == StepKind::Drop).then(|| last.target.clone())
    }

    /// How many drops the order of `mission` has it make; none for work of no order.
    fn own_drops(&self, mission: MissionId) -> usize {
        let Some(record) = self.orders.record_of_mission(mission) else {
            return 0;
        };
        let steps = record.order().spec().steps.iter();
        steps.filter(|step| step.kind == StepKind::Drop).count()
    }

    /// Whether `mission` is still to put its payload down elsewhere than its order says, as
    /// a person had it: by the order's last drop, sent to another place, or, where the order
    /// ends with a pick, by one more drop than it has ([`Self::add_drop_at`]).
    fn drops_elsewhere(&self, mission: MissionId) -> bool {
        let Some(dag) = self.missions.of_id(mission).map(Mission::dag) else {
            return false;
        };
        let order = dag.topological_order().unwrap_or_default();
        let steps = order.iter().rev().filter_map(|id| dag.task(*id));
        let mut drops = steps.filter(|t| t.task_type() == "drop");
        let last = drops.next();
        let Some(last) = last.filter(|t| t.state() != TaskState::Completed) else {
            return false;
        };
        match self.own_drop(mission) {
            Some(goes) => last.target() != Some(goes.as_str()),
            None => drops.count() >= self.own_drops(mission),
        }
    }

    /// Has held `mission`, its payload known to be aboard, put that down where its order says
    /// again, a drive there first, or nowhere where its order has no drop. Nothing where that
    /// is what it does.
    fn turn_home(&mut self, mission: MissionId) {
        if !self.drops_elsewhere(mission) {
            return;
        }
        if self.own_drop(mission).is_some() {
            self.aim(mission);
            return;
        }
        let Some(dag) = self.missions.of_id(mission).map(Mission::dag) else {
            return;
        };
        let tasks = dag.tasks().iter();
        let Some(drop) = tasks.rev().find(|t| t.task_type() == "drop") else {
            return;
        };
        let before = drop.dependencies().iter().filter_map(|id| dag.task(*id));
        let added = before.chain([drop]).filter(|t| t.task_type() != "pick");
        let added: Vec<(TaskId, bool)> = added
            .map(|t| {
                let out = Self::is_out(t) || self.sent_unanswered(t.id().as_uuid()).is_some();
                (t.id(), out)
            })
            .collect();
        if added.iter().any(|(_, out)| *out) {
            return;
        }
        for (task, _) in added {
            self.missions.change_tasks(mission, |dag| dag.remove(task));
            self.forget_task_notes(task.as_uuid());
            self.task_robot.remove(&task.as_uuid());
            self.note_ended_tasks([task.as_uuid()]);
        }
    }

    /// A redirected mission arrived: end its order as a settlement at the place
    /// it went to would.
    pub(super) fn end_redirected(&mut self, mission_id: MissionId) {
        let Some(redirect) = self.redirects.remove(&mission_id) else {
            return;
        };
        let tasks = self.missions.of_id(mission_id).map(|m| m.dag().tasks());
        let last = self.last_handover_step(mission_id);
        let drop = last.filter(|t| t.task_type() == "drop");
        let delivered = if let Some(drop) = drop.filter(|_| redirect.hold.of_identity()) {
            let goes = self.orders.record_of_mission(mission_id);
            goes.and_then(|r| r.order().spec().destination()) == drop.target()
        } else {
            let arrived = tasks.and_then(|tasks| tasks.last()).and_then(Task::target);
            arrived.is_some() && arrived == redirect.original.as_deref()
        };
        let settlement = if delivered {
            Settlement::Delivered
        } else {
            Settlement::Elsewhere {
                place: redirect.place.clone(),
            }
        };
        // Put down there, the drop says how that is known. Taken there and no more, nobody has
        // looked.
        let dropped = drop.filter(|_| redirect.hold.of_identity());
        let by = dropped.map_or(
            Grounds::now(PayloadEvidence::Progress),
            Grounds::of_handover,
        );
        // Not put down, it is on the robot still, for an order to come that puts it down.
        let robot = redirect.hold.robot;
        let aboard = self.last_handover(mission_id) != Some(false);
        let aboard = aboard.then(|| self.payload_in_hand(mission_id, robot));
        let slot = self.in_hand(mission_id, robot).slot();
        self.held.insert(mission_id, redirect.hold);
        let said = if redirect.put_away { PUT_AWAY } else { SETTLED };
        if let Err(e) = self.settle_by(mission_id.as_uuid(), &settlement, by, said) {
            tracing::warn!(%mission_id, "redirected mission could not end its order: {e}");
        }
        if let Some(payload) = aboard.flatten() {
            if let Some(slot) = slot {
                let order = self.order_of_mission(mission_id.as_uuid());
                self.keep_id_in_slot(robot, &slot, payload, order);
            } else {
                self.aboard_ids.insert(robot, payload);
            }
        }
    }

    /// Settle a held mission the way a person found it. Delivered completes its
    /// order; otherwise the order ends as it would have when it was held.
    /// Returns where the payload is.
    ///
    /// # Errors
    /// [`HoldError::NotHeld`] for a mission not held.
    pub fn settle_held(
        &mut self,
        mission: Uuid,
        settlement: &Settlement,
    ) -> Result<PayloadPlace, HoldError> {
        let id = MissionId::from_uuid(mission);
        let robot = self.held.get(&id).map(|hold| hold.robot);
        // Asked first: settled, the robot is not known to have it any more.
        let payload = robot.and_then(|robot| Some((self.payload_in_hand(id, robot)?, robot)));
        let by = Grounds::now(PayloadEvidence::Person);
        let place = self.settle_by(mission, settlement, by, SETTLED)?;
        if let Some((payload, robot)) = payload {
            self.note_settlement(id, payload, robot, place.clone());
        }
        Ok(place)
    }

    /// [`Self::settle_held`] with the payload's place known by `grounds`. `said` is what the
    /// timeline says of it.
    fn settle_by(
        &mut self,
        mission: Uuid,
        settlement: &Settlement,
        grounds: Grounds,
        said: &str,
    ) -> Result<PayloadPlace, HoldError> {
        let missions = self.hold_scope(MissionId::from_uuid(mission));
        let Some(order_id) = self.order_of_mission(mission).map(OrderId::from_uuid) else {
            return Err(HoldError::NotHeld);
        };
        if missions.is_empty() {
            return Err(HoldError::NotHeld);
        }
        let place = self.settled_place(missions[0], settlement);
        let delivered = *settlement == Settlement::Delivered;
        let at = self.known_by(place.clone(), grounds);
        self.close_hold(&missions, order_id, at, delivered, said);
        tracing::info!(%order_id, ?place, "held order settled");
        Ok(place)
    }

    /// End the held `missions` of `order_id` with the payload at `place`.
    /// Delivered completes the order; otherwise it ends as it would have when
    /// it was held, and a withdrawn or overdue order ends as such. So does one whose
    /// withdrawal was refused: ended by a person, it is what the upstream asked for, and
    /// no failure. `said` is what the timeline says of a mission that failed by it.
    fn close_hold(
        &mut self,
        missions: &[MissionId],
        order_id: OrderId,
        at: Located,
        delivered: bool,
        said: &str,
    ) {
        let hold = &self.held[&missions[0]];
        let (robot, reason) = (hold.robot, hold.end_reason());
        // A wrong payload taken to the destination is not what the order asked for.
        let delivered = delivered && !hold.is_wrong();
        let outcome = hold.ends_as();
        for mission in missions {
            self.take_out_of_hold(*mission);
        }
        let reason = if delivered {
            EndReason::SettledByPerson
        } else {
            reason
        };
        let ending = Ending {
            reason: Some(reason),
            at,
            equipment: None,
        };
        if !delivered {
            let carrier = (!robot.is_nil()).then_some(robot);
            self.close_withdrawn_or_overdue(order_id, outcome, carrier, &ending);
        }
        self.endings.insert(order_id, ending);
        let in_hand: BTreeSet<_> = missions
            .iter()
            .map(|mission| self.in_hand(*mission, robot))
            .collect();
        for &mission_id in missions {
            self.end_settled_mission(mission_id, delivered, reason, said);
        }
        self.endings.remove(&order_id);
        // A person settled where the payload is: not on the robot. Not evidence
        // the robot is empty: a redirected robot arrives here with its load.
        let order = Some(order_id.as_uuid());
        for hand in in_hand {
            self.remember_off(robot, hand, order, false);
        }
    }

    /// The pick or drop `task` of a held mission whose robot is `robot`, as the
    /// hold cancelled it: the step a robot keeps while its handshake runs to
    /// its end. See ADR-085.
    fn held_handover_step(&self, robot: Uuid, task: Uuid) -> Option<(MissionId, &Task)> {
        let task_id = TaskId::from_uuid(task);
        self.missions.iter().find_map(|mission| {
            let step = mission.dag().task(task_id)?;
            let hold = self.held.get(&mission.id())?;
            (hold.robot == robot
                && step.state() == TaskState::Cancelled
                && crate::payload_hold::HANDOVER_STEPS.contains(&step.task_type()))
            .then_some((mission.id(), step))
        })
    }

    /// How long `robot` may keep reporting `task` after it was told to stop it
    /// before a person is called (sim ms). A held mission's pick or drop runs
    /// its handshake to the end first (ADR-085): the longest pass of the port's
    /// protocol, as many times as the port lets it start over, and the docking
    /// around it. A task through doors clears the door it is at first
    /// (ADR-102), which may take as long.
    pub(super) fn stop_grace_ms(&self, robot: Uuid, task: Uuid) -> u64 {
        let doors = self.door_stop_ms(task).unwrap_or(0);
        let Some((_, step)) = self.held_handover_step(robot, task) else {
            return ENDED_TASK_GRACE_MS.max(doors);
        };
        let direction = if step.task_type() == "pick" {
            TransferDirection::Receive
        } else {
            TransferDirection::Deliver
        };
        step.target()
            .and_then(|place| {
                self.world
                    .as_ref()?
                    .equipment_step(place, direction)
                    .ok()
                    .flatten()
            })
            .and_then(|equipment| {
                let passes = u64::from(equipment.retries) + 1;
                equipment
                    .protocol
                    .map(|p| p.body.longest_pass_s() * passes * 1000)
            })
            .map_or(HANDSHAKE_STOP_FALLBACK_MS, |run| {
                run + HANDSHAKE_STOP_MARGIN_MS
            })
            .max(doors)
    }

    /// How long a robot may take to clear the doors `task` drives through after
    /// it was told to stop (sim ms): each door's longest run, and the driving
    /// round them. `None` for a task through no door. See ADR-102.
    fn door_stop_ms(&self, task: Uuid) -> Option<u64> {
        let doors = self.task_doors.get(&task)?;
        let world = self.world.as_ref()?;
        let runs: u64 = doors
            .iter()
            .map(|door| {
                world
                    .door_run_ms(door)
                    .unwrap_or(HANDSHAKE_STOP_FALLBACK_MS)
            })
            .sum();
        Some(runs + HANDSHAKE_STOP_MARGIN_MS)
    }

    /// [`take_late_ending`](Self::take_late_ending) for a task event: a step
    /// finished, or a failed handshake with its report.
    pub(super) fn take_late_event(&mut self, robot: Uuid, event: &RobotTaskEvent) -> bool {
        match event {
            RobotTaskEvent::TaskCompleted { task_id, .. } => {
                self.take_late_ending(robot, *task_id, None)
            }
            RobotTaskEvent::TaskFailed {
                task_id,
                handshake: Some(report),
                ..
            } => self.take_late_ending(robot, *task_id, Some(report)),
            _ => false,
        }
    }

    /// Take the ending `robot` reports for a pick or drop of a held mission it
    /// was told to stop and ran to the end of its handshake (ADR-085): the
    /// ending says where the payload is, which the hold did not know. A
    /// finished pick leaves it aboard and a finished drop at the destination;
    /// a failed handshake (`failure`) is judged by its report. The hold closes
    /// once the payload is known not to be aboard; otherwise the upstream
    /// hears the new place. Returns whether the ending was taken.
    pub(super) fn take_late_ending(
        &mut self,
        robot: Uuid,
        task: Uuid,
        failure: Option<&HandshakeFailure>,
    ) -> bool {
        let held = self.held_handover_step(robot, task);
        let Some((mission_id, pick)) =
            held.map(|(mission, step)| (mission, step.task_type() == "pick"))
        else {
            return false;
        };
        // Done is done: a person who resumes the work goes on from the next
        // step rather than picking up again. The history hears it done, as from
        // any other ending step.
        if failure.is_none()
            && let Some(step) = self.find_task_mut(task)
        {
            let news = step.state() != TaskState::Completed;
            step.reconcile_state(TaskState::Completed);
            if news {
                self.note_task_completed(task, robot);
            }
        }
        let Some(step) = self.find_task(task) else {
            return false;
        };
        let Judged { judgement, at } = match failure {
            Some(report) => {
                let own_load = self.reads_at(robot, step);
                crate::payload_hold::judge_handshake(step, report, robot, own_load)
            }
            None if pick => Judged::aboard(robot, Grounds::of_handover(step)),
            None => {
                let target = step.target().map(str::to_owned);
                let place = PayloadPlace::Destination { target };
                Judged::off(place, Grounds::of_handover(step))
            }
        };
        let at = at.since(self.wall_ms());
        tracing::info!(%robot, %task, %mission_id, place = ?at.place, "a held mission's robot ended the step it was told to stop");
        if judgement == PayloadJudgement::Absent {
            if let Some(order_id) = self
                .order_of_mission(mission_id.as_uuid())
                .map(OrderId::from_uuid)
            {
                let missions = self.hold_scope(mission_id);
                let why = self.held.get(&mission_id).and_then(Hold::not_put_away);
                let stopped_there = Some(NotPutAway::StoppedOnTheWay) == why.map(|(why, _)| why);
                let said = if stopped_there { PUT_AWAY } else { SETTLED };
                self.close_hold(&missions, order_id, at, false, said);
            }
            return true;
        }
        self.relocate_hold(mission_id, Judged { judgement, at });
        let hangs = judgement == PayloadJudgement::Unknown && self.works_by_slots(robot);
        if let Some(hold) = self.held.get_mut(&mission_id) {
            hold.hangs = hangs;
        }
        if judgement == PayloadJudgement::Present {
            self.turn_home(mission_id);
        }
        true
    }

    /// Moves `mission_id`'s hold to a payload now known as `payload` says, and tells the
    /// upstream when that changes where it is. The same place known anew by something better
    /// than the progress of the work is kept without a word upstream. A port's sensor, which
    /// the fleet does not read, is better than the progress alone.
    fn relocate_hold(&mut self, mission_id: MissionId, payload: Judged) {
        let Judged { judgement, at } = payload;
        let Some(hold) = self.held.get_mut(&mission_id) else {
            return;
        };
        if hold.place == at.place {
            if let Some(grounds) = at.grounds
                && grounds.evidence != PayloadEvidence::Progress
                && hold.grounds.is_none_or(|had| match grounds.evidence {
                    PayloadEvidence::PortSensor => had.evidence == PayloadEvidence::Progress,
                    said => had.evidence != said,
                })
            {
                hold.grounds = Some(grounds);
            }
            return;
        }
        hold.judgement = judgement;
        hold.place = at.place.clone();
        hold.grounds = at.grounds;
        let cause = hold.cause;
        let order = self
            .orders
            .record_of_mission(mission_id)
            .map(|r| (r.order().id(), r.external_id().to_owned()));
        if let Some((order_id, external_id)) = order {
            self.report_held(&external_id, order_id, cause, at);
        }
    }

    /// Learns from a held robot's own load sensor that its payload is not where
    /// the hold has it. It reads one aboard where the hold did not know: a pick or
    /// drop withdrawn before its
    /// handshake began, or a drop withdrawn on its way, leaves the payload on
    /// the robot, which the mission's progress cannot tell from inside the step. And it reads
    /// one aboard past the drop that was to put it down, of work set aside for something else.
    ///
    /// Only a robot on no task of the mission is read: one still on its step may be mid
    /// transfer, and its ending says more (see
    /// [`take_late_ending`](Self::take_late_ending)). At other work a robot that works by slots
    /// is read all the same, where the slot of the payload is known: that work is on another.
    /// One that reads empty where the
    /// hold has the payload aboard leaves nobody knowing where it is, until the
    /// sensor reads it again: people may have taken it off, or the sensor may be
    /// wrong. It does not close the hold, which would end the order with its
    /// payload unaccounted for; a person settles that.
    ///
    /// A reading says nothing to a pick the robot refused for it, or one that never went out,
    /// whatever held the work: whether what it reads is the payload of the order is what a
    /// person is to say, and taken for that it would have the pick be done. Of a robot that
    /// works by slots the slot the payload goes through is read, and no other.
    pub(super) fn learn_load_of_holds(&mut self, inputs: &[RobotInput]) {
        let read: Vec<(MissionId, Uuid, bool)> = self
            .held
            .iter()
            .filter_map(|(mission, hold)| {
                let live = self.missions.of_id(*mission);
                let known = match hold.judgement {
                    PayloadJudgement::Unknown => false,
                    PayloadJudgement::Present => true,
                    PayloadJudgement::Absent => {
                        live.and_then(crate::payload_hold::put_down_last)?;
                        false
                    }
                };
                let of_it = |i: &&RobotInput| i.robot_id == hold.robot && !i.silent;
                let robot = inputs.iter().find(of_it)?;
                let apart = |task: Uuid| {
                    let slot = self.in_hand(*mission, hold.robot).slot();
                    let by_slot = self.slots_of(hold.robot).is_some() && slot.is_some();
                    by_slot && !self.is_or_was_of(*mission, task)
                };
                let load = Some(robot)
                    .filter(|robot| robot.reported_task.is_none_or(apart))
                    .and_then(|_| self.reads_in_hand(hold.robot, *mission))?;
                let no_pick = || live.is_some_and(crate::payload_hold::has_yet_to_pick);
                let mut refused = hold.refused.iter();
                let for_it = refused.any(|refused| refused.reason == ALREADY_CARRYING);
                if load && (for_it || no_pick()) {
                    return None;
                }
                (load != known).then_some((*mission, hold.robot, load))
            })
            .collect();
        for (mission, robot, aboard) in read {
            if !aboard {
                tracing::warn!(%mission, %robot, "a held robot reports its payload gone");
                self.relocate_hold(mission, Judged::unknown());
                continue;
            }
            tracing::info!(%mission, %robot, "a held robot reports its payload aboard");
            let by_sensor = Grounds::now(PayloadEvidence::RobotSensor);
            let mut payload = Judged::aboard(robot, by_sensor);
            payload.at = payload.at.since(self.wall_ms());
            self.relocate_hold(mission, payload);
            self.turn_home(mission);
        }
    }

    /// Settle by hand an unfinished order the ledger kept but this fleet could
    /// not read, so it never drove it: delivered completes it, anything else
    /// fails it as [`HostEndReason::UnreadableRecord`], and the upstream is
    /// told. Returns where the payload is.
    ///
    /// # Errors
    /// [`HoldError::NotHeld`] when the core holds the order (it was read) or a
    /// person already settled it.
    pub fn settle_unreadable(
        &mut self,
        order_id: Uuid,
        external_id: &str,
        settlement: &Settlement,
    ) -> Result<PayloadPlace, HoldError> {
        if self
            .orders
            .records()
            .iter()
            .any(|r| r.order().id().as_uuid() == order_id)
            || !self.settled_unreadable.insert(order_id)
        {
            return Err(HoldError::NotHeld);
        }
        let place = match settlement {
            Settlement::Delivered => PayloadPlace::Destination { target: None },
            Settlement::ReturnedToOrigin => PayloadPlace::Origin { target: None },
            Settlement::Elsewhere { place } => PayloadPlace::Named {
                place: place.clone(),
            },
            Settlement::Unknown => PayloadPlace::Unknown,
        };
        let (state, reason) = if *settlement == Settlement::Delivered {
            (HostOrderState::Completed, HostEndReason::SettledByPerson)
        } else {
            (HostOrderState::Failed, HostEndReason::UnreadableRecord)
        };
        let mut report =
            OrderStatusReport::new(external_id, order_id, state, self.clock.sim_time_ms());
        report.detail = Some("settled by a person: the fleet could not read its record".into());
        report.end_reason = Some(reason);
        let at = self.known_by(place.clone(), Grounds::now(PayloadEvidence::Person));
        let (location, grounds) = self.host_payload(&at);
        report.payload_location = Some(location);
        report.payload_grounds = grounds;
        self.send_report(&report);
        self.signal_unreadable();
        Ok(place)
    }

    /// `place` as known by `grounds`, from now where nothing dates them; nothing says a place
    /// nobody knows.
    fn known_by(&self, place: PayloadPlace, grounds: Grounds) -> Located {
        if place == PayloadPlace::Unknown {
            return Located::unknown();
        }
        Located::by(place, grounds).since(self.wall_ms())
    }

    /// Where a settlement puts the payload of `mission`.
    fn settled_place(&self, mission: MissionId, settlement: &Settlement) -> PayloadPlace {
        let (origin, mut destination) = self.payload_ends(mission);
        if self.drops_elsewhere(mission) {
            let record = self.orders.record_of_mission(mission);
            let goes = record.and_then(|r| r.order().spec().destination());
            destination = goes.map(str::to_owned).or(destination);
        }
        match settlement {
            Settlement::Delivered => PayloadPlace::Destination {
                target: destination,
            },
            Settlement::ReturnedToOrigin => PayloadPlace::Origin { target: origin },
            Settlement::Elsewhere { place } => PayloadPlace::Named {
                place: place.clone(),
            },
            Settlement::Unknown => PayloadPlace::Unknown,
        }
    }

    /// End an order held after it was withdrawn or overdue, put its end on the
    /// timeline as an unheld one's would be, and tell the upstream. The overdue
    /// order's deadline alarm already stood with the hold, so none is raised
    /// here. `carrier` is the robot the hold locked.
    pub(super) fn close_withdrawn_or_overdue(
        &mut self,
        order_id: OrderId,
        outcome: HeldOutcome,
        carrier: Option<Uuid>,
        ending: &Ending,
    ) {
        let external_id = self
            .orders
            .records()
            .iter()
            .find(|r| r.order().id() == order_id)
            .map(|r| r.external_id().to_owned())
            .unwrap_or_default();
        match outcome {
            HeldOutcome::Cancelled { stage } if self.orders.cancel(order_id, stage).is_ok() => {
                let event = ProbeEvent::OrderCancelled {
                    envelope: self.envelope(),
                    order_id: order_id.to_string(),
                    kind: stage.name().to_string(),
                    robot_id: carrier.map(|id| id.to_string()),
                    end_reason: ending.code(),
                };
                self.append(event);
                let sim_time_ms = self.clock.sim_time_ms();
                let mission_uuids = self
                    .orders
                    .missions_of(order_id)
                    .iter()
                    .map(MissionId::as_uuid)
                    .collect();
                let (location, grounds) = self.host_payload(&ending.at);
                self.send_report(
                    &OrderStatusReport::cancelled(
                        &external_id,
                        order_id.as_uuid(),
                        stage.into(),
                        sim_time_ms,
                    )
                    .with_missions(mission_uuids)
                    .with_ending(ending.reason.and_then(EndReason::told), Some(location))
                    .with_fleet_reason(ending.code())
                    .with_payload_grounds(grounds),
                );
            }
            HeldOutcome::DeadlineExceeded if self.orders.expire(order_id).is_ok() => {
                let event = ProbeEvent::OrderFailed {
                    envelope: self.envelope(),
                    order_id: order_id.to_string(),
                    error: "deadline exceeded".to_string(),
                    end_reason: ending.code(),
                };
                self.append(event);
                self.report_ended(
                    &external_id,
                    order_id,
                    HostOrderState::DeadlineExceeded,
                    Some("deadline exceeded".to_string()),
                    Some(ending.clone()),
                );
            }
            _ => {}
        }
    }

    /// End a settled mission for `reason`: completed when delivered, failed otherwise, as
    /// `said`.
    fn end_settled_mission(
        &mut self,
        mission_id: MissionId,
        delivered: bool,
        reason: EndReason,
        said: &str,
    ) {
        let Some(i) = self.missions.iter().position(|m| m.id() == mission_id) else {
            return;
        };
        let open: Vec<TaskId> = self.missions[i]
            .dag()
            .tasks()
            .iter()
            .filter(|t| t.state() != TaskState::Completed)
            .map(Task::id)
            .collect();
        for task_id in open {
            if let Some(task) = self.missions[i].dag_mut().task_mut(task_id) {
                task.reconcile_state(TaskState::Cancelled);
            }
            self.failed_unstarted.remove(&task_id.as_uuid());
        }
        let ended = if delivered {
            self.missions[i].complete().is_ok()
        } else {
            self.missions[i].fail().is_ok()
        };
        if !ended {
            return;
        }
        let envelope = self.envelope();
        let end_reason = Some(reason.code());
        self.append(if delivered {
            ProbeEvent::MissionCompleted {
                envelope,
                mission_id: mission_id.to_string(),
                end_reason,
            }
        } else {
            ProbeEvent::MissionFailed {
                envelope,
                mission_id: mission_id.to_string(),
                error: said.to_owned(),
                end_reason,
            }
        });
        self.release_mission(mission_id, delivered);
    }

    /// Marks the held missions whose cause cleared: the robot is back, healthy and free. One
    /// goes on by itself where the payload is still aboard by evidence the site takes
    /// ([`Self::still_aboard`]) and its next step is safe to start unseen
    /// ([`goes_on_alone`](crate::payload_hold::goes_on_alone)), the step before not in doubt
    /// ([`Self::step_in_doubt`], [`Self::drop_in_doubt`]: that the payload is aboard is
    /// against a drop, and not for it); any other waits for a person. So does work its robot kept
    /// refusing: sent again by itself it would be refused and held again, and nobody would
    /// have the time to see to it. So does work that could not go out to it.
    ///
    /// The robot's circuit breaker keeps its count: work that fails each time it goes on trips
    /// it in the end, and a person is called.
    pub(super) fn watch_holds(&mut self, inputs: &[RobotInput]) {
        let kept: Vec<(MissionId, Option<MissionId>)> = self
            .held
            .iter()
            .map(|(mission, hold)| (*mission, self.kept_by(*mission, hold.robot, inputs)))
            .collect();
        for (mission, by) in kept {
            if let Some(hold) = self.held.get_mut(&mission) {
                hold.kept_by = by;
            }
        }
        let cleared: Vec<(MissionId, bool, bool)> = self
            .held
            .iter()
            .filter(|(_, hold)| hold.clears_by_itself())
            .map(|(mission, hold)| {
                let back = inputs.iter().find(|i| {
                    i.robot_id == hold.robot
                        && hold.kept_by.is_none()
                        && i.available
                        && !i.tripped
                        && i.reported_fault == RobotFaultState::None
                        && self.takes_work(i.robot_id)
                });
                let aboard = back.is_some() && self.still_aboard(*mission, hold);
                (*mission, back.is_some(), aboard)
            })
            .collect();
        let mut alone: BTreeSet<MissionId> = BTreeSet::new();
        for (mission, back, aboard) in cleared {
            if let Some(hold) = self.held.get_mut(&mission) {
                hold.resumable = back;
            }
            let next_is_safe = || {
                let hold = &self.held[&mission];
                let refused = hold.refused.as_ref().is_some_and(|r| !r.in_dock);
                let found = self.missions.of_id(mission);
                found.is_some_and(crate::payload_hold::goes_on_alone)
                    && !refused
                    && hold.blocked_by.is_none()
                    && self.step_in_doubt(mission, hold.robot).is_none()
                    && self.drop_in_doubt(mission).is_none()
            };
            if aboard && next_is_safe() {
                alone.insert(mission);
            }
        }
        // A stop that does not wait for held work leaves it to the next solution.
        if self.stopping && !self.stop_waits_on_held {
            return;
        }
        for mission in &alone {
            // Those that go together go on together, or none does.
            let together = self.hold_scope(*mission);
            if !together.is_empty() && together.iter().all(|m| alone.contains(m)) {
                let _ = self.go_on(mission.as_uuid(), false);
            }
        }
    }

    /// Whether the payload `hold` of `mission` is for is still aboard its robot, back from what
    /// stopped it, by evidence the site takes.
    ///
    /// Its load sensor says so at every site, and one that reads empty says not at any:
    /// somebody took the payload, or the sensor is wrong. Without one, what is known is from
    /// before the stop, a pick the equipment confirmed too, and people do take a payload off
    /// a robot that stands. So that is no more than inference (L3). See ADR-035.
    pub(super) fn still_aboard(&self, mission: MissionId, hold: &Hold) -> bool {
        hold.judgement == PayloadJudgement::Present
            && self
                .reads_in_hand(hold.robot, mission)
                .unwrap_or(self.site.min_grade >= EvidenceGrade::L3)
    }
}

/// Whether a robot may be sent off by itself with a held payload, as `robot` reports: heard,
/// not off automatic, and neither at fault nor tripped. While it is not, nobody sees what
/// people do with the payload.
///
/// Whether it is free is not asked: one that was just stopped on its way is busy still.
pub(super) fn may_set_off(robot: &RobotInput) -> bool {
    robot.heard
        && !robot.silent
        && (robot.automatic || robot.mode_unsaid)
        && !robot.tripped
        && robot.reported_fault == RobotFaultState::None
}

/// What the timeline says of a mission that a person's word ended.
const SETTLED: &str = "settled by a person";
/// What it says of one whose payload the site has put away.
const PUT_AWAY: &str = "put away at the site's port";

/// Why a payload is not sent on to be put down at a place.
enum NotSentOn {
    /// For what is left of the work, or for the place itself.
    Work(HoldError),
    /// For what the place asks of the robot, or for the way there.
    There(DestinationRefusal),
}

impl From<HoldError> for NotSentOn {
    fn from(error: HoldError) -> Self {
        Self::Work(error)
    }
}

impl From<NotSentOn> for HoldError {
    fn from(refusal: NotSentOn) -> Self {
        match refusal {
            NotSentOn::Work(error) => error,
            NotSentOn::There(
                DestinationRefusal::Unavailable
                | DestinationRefusal::NoRoute
                | DestinationRefusal::NotTakenIn,
            ) => Self::CannotPutDownThere,
            NotSentOn::There(_) => Self::NotRedirectable,
        }
    }
}

impl NotSentOn {
    /// The same of a payload that was to be put away. `None` while its robot is not heard to
    /// be judged by.
    const fn of_putting_away(self) -> Option<NotPutAway> {
        Some(match self {
            Self::There(DestinationRefusal::NotTakenIn) => return None,
            Self::There(DestinationRefusal::Unavailable) => NotPutAway::CannotPutDown,
            Self::There(DestinationRefusal::NoRoute) => NotPutAway::NoWay,
            Self::Work(HoldError::UnknownPlace) => NotPutAway::PortUnusable,
            Self::Work(HoldError::NotConfirmedAboard) => NotPutAway::NotAboard,
            Self::There(_) | Self::Work(_) => NotPutAway::NotOneDrop,
        })
    }
}

/// Why `hold` does not go on by a plain resume.
fn why_not(hold: &Hold) -> HoldError {
    if hold.unread {
        HoldError::PayloadUnread
    } else if hold.is_wrong() {
        HoldError::PayloadMismatched
    } else {
        HoldError::NotResumable
    }
}

#[cfg(test)]
mod doubt_tests;
#[cfg(test)]
mod grounds_tests;
#[cfg(test)]
mod refusal_tests;
#[cfg(test)]
mod stuck_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod word_tests;
