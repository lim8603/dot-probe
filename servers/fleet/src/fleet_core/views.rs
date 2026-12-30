//! The views of tasks and robots that allocation reads, and the payload each robot
//! carries.

use super::slots::choose::SlotAsk;
use super::{
    AboardPayload, CapabilityId, Dock, FleetCore, HashMap, HashSet, HostOrder, LearnedSince,
    LoadAboard, Mission, MissionId, MissionState, OrderIntent, PayloadBusy, PayloadJudgement,
    PayloadMark, RobotInput, RobotView, SOFTWARE_UPDATE, SlotAboard, SlotLeft, SlotMark, StepKind,
    Task, TaskId, TaskSpec, TaskState, TaskView, TransferDirection, Uuid, WorldContext, dock_fit,
    may_be_sent, payload_fit,
};

impl FleetCore {
    /// Whether the fleet remembers a payload aboard `robot` between orders: left
    /// there by an order that ended on a pick, or put there by a person. See
    /// ADR-035.
    #[must_use]
    pub fn remembers_payload(&self, robot: Uuid) -> bool {
        self.laden.contains(&robot) || self.remembers_in_a_slot(robot)
    }

    /// Whether each robot carries a payload now, as the fleet judges it for its
    /// own decisions: what its hold says for a held robot, present for one a
    /// finished mission left laden, the judgement of its unfinished mission
    /// otherwise. A robot absent from the map carries nothing the fleet knows
    /// of. The robot's load sensor is not read here; a disagreement with it is
    /// judged apart, as `robot_payload_mismatch`, for robots with no work under
    /// way.
    ///
    /// A held mission is judged by its hold, not again from its progress: the
    /// hold was judged on the robot's own report of the failed transfer, which
    /// the progress alone does not hold, and the held list shows the hold.
    #[must_use]
    pub fn payload_judgements(&self) -> HashMap<Uuid, PayloadJudgement> {
        let rank = |j: PayloadJudgement| match j {
            PayloadJudgement::Absent => 0,
            PayloadJudgement::Unknown => 1,
            PayloadJudgement::Present => 2,
        };
        let mut judged: HashMap<Uuid, PayloadJudgement> = HashMap::new();
        let mut note = |robot: Uuid, judgement: PayloadJudgement| {
            let slot = judged.entry(robot).or_insert(judgement);
            if rank(judgement) > rank(*slot) {
                *slot = judgement;
            }
        };
        for mission in &self.missions {
            if mission.state().is_terminal() || self.held.contains_key(&mission.id()) {
                continue;
            }
            // A software update carries no payload, so its robot may leave to
            // charge between the drive and the hold: an install needs power.
            if Self::updates_software(mission) {
                continue;
            }
            if let Some(&robot) = self.mission_robot.get(&mission.id())
                && !self.drops_later(mission)
            {
                note(
                    robot,
                    crate::payload_hold::judge(mission, robot, &self.failed_unstarted).judgement,
                );
            }
        }
        for hold in self.held.values().filter(|h| !h.robot.is_nil()) {
            note(hold.robot, hold.judgement);
        }
        for robot in self
            .laden
            .iter()
            .copied()
            .chain(self.robots_laden_by_slot())
        {
            judged.insert(robot, PayloadJudgement::Present);
        }
        judged
    }

    /// [`payload_judgements`](Self::payload_judgements) for the screen: of a robot that works
    /// by slots, what its slots say, present with a payload in any, absent only with every
    /// slot known to be empty. The other leaves a robot with a slot not known to be empty
    /// free to take work: one whose slots have no sensors would get none otherwise.
    ///
    /// `decks` are [those of this tick](Self::decks_shown), which the screen is told as well.
    #[must_use]
    pub fn payloads_shown(
        &self,
        decks: &HashMap<Uuid, Vec<SlotAboard>>,
    ) -> HashMap<Uuid, PayloadJudgement> {
        use PayloadJudgement::{Absent, Present, Unknown};
        let mut judged = self.payload_judgements();
        for (&robot, deck) in decks {
            let shown = if deck.iter().all(|slot| slot.judgement == Absent) {
                Absent
            } else if judged.get(&robot) == Some(&Present)
                || deck.iter().any(|slot| slot.judgement == Present)
            {
                Present
            } else {
                Unknown
            };
            judged.insert(robot, shown);
        }
        judged
    }

    /// Whether `mission` is a software update, which carries no payload.
    pub(super) fn updates_software(mission: &Mission) -> bool {
        let tasks = mission.dag().tasks();
        tasks.iter().any(|t| t.task_type() == SOFTWARE_UPDATE)
    }

    /// Whether `mission`, not begun, starts by putting down a payload that is not to
    /// be aboard yet, for work the fleet received for the robot before it. Such a drop
    /// says nothing of what the robot carries now. The order received counts, not the
    /// urgency: which payload a drop means is told by what came before it.
    ///
    /// On a robot known to carry a payload, the drop received first means that one,
    /// and those after it later ones. On any other a drop comes after every pick and
    /// drop before it, and after other work that waits, which may lead to where its
    /// payload is put on the robot; a robot that reads loaded has it already. See
    /// ADR-035.
    pub(super) fn drops_later(&self, mission: &Mission) -> bool {
        use crate::payload_hold::{hands_over, starts_laden};
        if Self::under_way(mission) || !starts_laden(mission) {
            return false;
        }
        let Some(robot) = self.mission_robot.get(&mission.id()) else {
            return false;
        };
        if self.remembers_payload(*robot) {
            return self.payload_is_anothers(mission, *robot);
        }
        let reads_loaded = self.loads_read.get(robot) == Some(&true);
        self.received_before(mission, *robot)
            .any(|m| hands_over(m) || !reads_loaded && !Self::under_way(m))
    }

    /// Whether what `robot` carries is for other work than the drop `mission`: that of
    /// a drop received before it, or of a pick or drop under way.
    fn payload_is_anothers(&self, mission: &Mission, robot: Uuid) -> bool {
        use crate::payload_hold::{hands_over, starts_laden};
        self.received_before(mission, robot)
            .any(|m| starts_laden(m) || hands_over(m) && Self::under_way(m))
    }

    /// The missions of `robot`'s not ended that the fleet received before `mission`.
    fn received_before(&self, mission: &Mission, robot: Uuid) -> impl Iterator<Item = &Mission> {
        let own = mission.id();
        self.missions
            .iter()
            .take_while(move |m| m.id() != own)
            .filter(move |m| self.is_for(m, robot))
    }

    /// Whether `mission`, a pick or a drop its robot has not begun, waits for other
    /// work of the robot's: any it has begun, whose end says what is aboard; for a
    /// drop, what comes before its payload ([`Self::drops_later`]); for a pick, a drop
    /// received before it, and on a robot known to carry a payload any drop. So a
    /// robot takes a payload on only once the one before it is off, whichever order
    /// is the more urgent. See ADR-035.
    pub(super) fn awaits_turn(&self, mission: &Mission) -> bool {
        if Self::under_way(mission) || !crate::payload_hold::hands_over(mission) {
            return false;
        }
        let Some(&robot) = self.mission_robot.get(&mission.id()) else {
            return false;
        };
        let puts_down = crate::payload_hold::starts_laden(mission);
        let mut drops_first = self.remembers_payload(robot);
        for other in self.missions.iter().rev() {
            if other.id() == mission.id() {
                // Those left came before it.
                drops_first = true;
            } else if self.is_for(other, robot)
                && (Self::under_way(other)
                    || !puts_down && drops_first && crate::payload_hold::starts_laden(other))
            {
                return true;
            }
        }
        self.drops_later(mission)
    }

    /// Whether `mission` is `robot`'s and not ended, other than an update.
    pub(super) fn is_for(&self, mission: &Mission, robot: Uuid) -> bool {
        !mission.state().is_terminal()
            && self.mission_robot.get(&mission.id()) == Some(&robot)
            && !Self::updates_software(mission)
    }

    /// Notes that the fleet gives up the mission `pick`, its payload overdue: when
    /// nothing of it went to its robot, the drop of that payload has nothing to put
    /// down. Called before the mission's tasks are cancelled.
    ///
    /// Not for a pick the upstream or a person withdraws while its drop stands: the
    /// payload may have been put on the robot by hand. See ADR-035.
    pub(super) fn note_pick_given_up(&mut self, pick: MissionId) {
        let drop = self.drop_of_unsent_pick(pick);
        self.never_picked_up.extend(drop);
    }

    /// The drop of the payload `pick` was to take on, when nothing of `pick` went to
    /// its robot: the next pick or drop received for the robot, if that is a drop. None
    /// on a robot that may carry a payload already, which the drop may mean.
    fn drop_of_unsent_pick(&self, pick: MissionId) -> Option<MissionId> {
        use crate::payload_hold::{ends_laden, hands_over, starts_laden};
        let robot = *self.mission_robot.get(&pick)?;
        let mission = self.missions.of_id(pick)?;
        let takes_on = !starts_laden(mission) && ends_laden(mission);
        if !takes_on || !self.nothing_sent(mission) || self.known_or_read_laden(robot) {
            return None;
        }
        self.missions
            .iter()
            .skip_while(|m| m.id() != pick)
            .skip(1)
            .find(|m| self.is_for(m, robot) && hands_over(m))
            .filter(|m| starts_laden(m))
            .map(Mission::id)
    }

    /// Whether the fleet remembers a payload aboard `robot`, or its load sensor read
    /// one in its last report.
    pub(super) fn known_or_read_laden(&self, robot: Uuid) -> bool {
        self.remembers_payload(robot) || self.last_read_loaded.contains(&robot)
    }

    /// Whether the payload `mission` starts by putting down is not aboard its robot:
    /// nothing of it went to the robot, and it is yet to come, its pick was given up
    /// unsent ([`Self::note_pick_given_up`]), or the robot reads empty and the fleet
    /// remembers none. One that reads loaded with what the fleet does not remember may
    /// carry it, unless that is for work received before. Nor is one its order names, where
    /// every slot is empty or holds another ([`Self::has_only_others`]).
    pub(super) fn drop_not_aboard(&self, mission: &Mission) -> bool {
        if !crate::payload_hold::starts_laden(mission) || !self.nothing_sent(mission) {
            return false;
        }
        let Some(robot) = self.mission_robot.get(&mission.id()) else {
            return false;
        };
        if self.has_only_others(mission.id(), *robot) {
            return true;
        }
        match self.loads_read.get(robot) {
            Some(aboard) if !self.remembers_payload(*robot) => {
                !aboard || self.payload_is_anothers(mission, *robot)
            }
            _ => {
                let never_came = self.never_picked_up.contains(&mission.id());
                never_came && !self.known_or_read_laden(*robot) || self.drops_later(mission)
            }
        }
    }

    /// The robots that may carry a payload or are held: bound to an unfinished
    /// mission past its first leg, laden, reading loaded whatever the fleet knows, or
    /// held whatever the hold judges. A held robot takes no other work and no charge
    /// until a person settles it.
    pub(super) fn carrying_robots(&self) -> HashSet<Uuid> {
        let mut robots: HashSet<Uuid> = self
            .payload_judgements()
            .into_iter()
            .filter(|(_, judgement)| *judgement != PayloadJudgement::Absent)
            .map(|(robot, _)| robot)
            .collect();
        robots.extend(self.held_robots());
        let read = self.loads_read.iter().filter(|(_, aboard)| **aboard);
        robots.extend(read.map(|(robot, _)| *robot));
        robots
    }

    /// Notes what `mission`, ending, leaves on `robot`: its payload after a last
    /// pick, nothing after a last drop. A mission that handed nothing over
    /// leaves the robot as it was: a robot carrying a payload keeps it through
    /// work that does not take it off.
    pub(super) fn note_payload_left(&mut self, mission_id: MissionId, robot: Uuid) {
        if let Some(step) = self.last_handover_step(mission_id) {
            let aboard = step.task_type() == "pick";
            let confirmed = !aboard && step.is_signalled();
            let order = self.order_of_mission(mission_id.as_uuid());
            let slot = step.slot().map(str::to_owned);
            if !aboard {
                let hand = self.in_hand(mission_id, robot).through(slot);
                self.remember_off(robot, hand, order, confirmed);
            } else if let Some(slot) = slot {
                let left = SlotLeft {
                    aboard,
                    confirmed,
                    payload_type: self.payload_type_of(mission_id),
                    payload_id: self.payload_in_hand(mission_id, robot),
                };
                self.remember_in_slot(robot, &slot, left, order);
            } else {
                // First, as the change goes to the ledger with it.
                self.remember_which(mission_id, robot);
                self.remember_payload(robot, true, order, false);
            }
        }
    }

    /// Remembers whether `robot` carries a payload in no slot it was told, marking a change that
    /// `order`'s ending made for the ledger. `confirmed` says an empty robot is
    /// known empty on evidence ([`confirmed_empty`](Self::confirmed_empty)).
    ///
    /// Evidence lost is a change too, though the robot was empty before and
    /// after: the ledger's last row would otherwise still be the person's word,
    /// read back on a restart as evidence the work since has overtaken. With it goes that of
    /// every slot: nobody can say which was worked. Of a robot kept by slot a row is written
    /// each time, as a ledger yet to be reached may hold what the fleet does not know of.
    pub(super) fn remember_payload(
        &mut self,
        robot: Uuid,
        aboard: bool,
        order: Option<Uuid>,
        confirmed: bool,
    ) {
        self.learn(robot, LearnedSince::Handover);
        let kept_by_slot = self.is_kept_by_slot(robot);
        let slots = self.lose_slot_evidence(robot);
        let lost_evidence = if !aboard && confirmed {
            self.confirmed_empty.insert(robot);
            false
        } else {
            self.confirmed_empty.remove(&robot)
        };
        let changed = if aboard {
            self.laden.insert(robot)
        } else {
            self.aboard_ids.remove(&robot);
            self.laden.remove(&robot)
        };
        if (changed || lost_evidence || kept_by_slot)
            && let Some(order) = order
        {
            self.payload_marks.push(PayloadMark {
                robot,
                aboard: self.remembers_payload(robot),
                order: Some(order),
                slots: self.unnamed_mark(robot).into_iter().chain(slots).collect(),
            });
        }
    }

    /// The changes made to what the fleet remembers aboard its robots since the
    /// last call, but by a person, oldest first.
    pub fn take_payload_marks(&mut self) -> Vec<PayloadMark> {
        std::mem::take(&mut self.payload_marks)
    }

    /// A person says whether `robot` carries a payload: for a robot with no
    /// load sensor, the only way its memory is cleared, and for one whose
    /// sensor and memory disagree, how they are put back in line. The caller
    /// records the act with its author, and with what is returned: what each slot of a
    /// robot that works by slots holds by it.
    ///
    /// # Errors
    /// [`PayloadBusy`] while the robot has work under way or held: that work's
    /// own evidence says where its payload is, and a hold is settled on the
    /// hold. See ADR-035 Amendment 2.
    pub fn settle_payload(
        &mut self,
        robot: Uuid,
        aboard: bool,
    ) -> Result<Vec<SlotMark>, PayloadBusy> {
        if self.held.values().any(|h| h.robot == robot) {
            return Err(PayloadBusy::Held);
        }
        if self.missions.iter().any(|mission| {
            self.mission_robot.get(&mission.id()) == Some(&robot) && Self::under_way(mission)
        }) {
            return Err(PayloadBusy::UnderWay);
        }
        tracing::info!(%robot, aboard, "a person settled the payload aboard a robot");
        Ok(self.remember_said(robot, aboard))
    }

    /// [`Self::settle_payload`] of one `slot` of `robot`, one it has ([`Self::has_slot`]): what
    /// is in the others, and the work that has it there, is left as it is.
    ///
    /// # Errors
    /// [`PayloadBusy`] while the payload of work under way or held is in that slot, or in one
    /// nobody knows.
    pub fn settle_slot(
        &mut self,
        robot: Uuid,
        slot: &str,
        aboard: bool,
    ) -> Result<Vec<SlotMark>, PayloadBusy> {
        if let Some(mission) = self.work_through(robot, slot) {
            let held = self.held.contains_key(&mission);
            return Err(if held {
                PayloadBusy::Held
            } else {
                PayloadBusy::UnderWay
            });
        }
        tracing::info!(%robot, slot, aboard, "a person settled the payload in a slot of a robot");
        Ok(self.remember_said_of(robot, slot, aboard))
    }

    /// Whether the last pick or drop `mission_id` finished was a pick; `None`
    /// when it finished neither.
    pub(super) fn last_handover(&self, mission_id: MissionId) -> Option<bool> {
        self.last_handover_step(mission_id)
            .map(|t| t.task_type() == "pick")
    }

    /// The last pick or drop `mission_id` finished.
    pub(super) fn last_handover_step(&self, mission_id: MissionId) -> Option<&Task> {
        let mission = self.missions.iter().find(|m| m.id() == mission_id)?;
        let dag = mission.dag();
        dag.topological_order()
            .unwrap_or_default()
            .into_iter()
            .rev()
            .filter_map(|id| dag.task(id))
            .find(|t| {
                t.state() == TaskState::Completed
                    && crate::payload_hold::HANDOVER_STEPS.contains(&t.task_type())
            })
    }

    /// Whether the robot trades signals with the equipment over the pick or drop `step`, as
    /// the world has its port now. One the robot runs a protocol at without any is not
    /// confirmed by the equipment. See ADR-085.
    pub(super) fn trades_signals(&self, step: &Task) -> bool {
        self.work_at_port(step).is_some_and(|w| w.trades_signals())
    }

    /// Whether the port of the pick or drop `step` has a payload sensor of its own, as the
    /// world has the port now.
    pub(super) fn port_senses(&self, step: &Task) -> bool {
        let place = self.world.as_ref().zip(step.target());
        place.is_some_and(|(world, place)| world.senses_payload(place))
    }

    /// The work of the pick or drop `step` at its port, as the world has the port now.
    pub(super) fn work_at_port(
        &self,
        step: &Task,
    ) -> Option<probe_fleet_interface::equipment::EquipmentStep> {
        let direction = match step.task_type() {
            "pick" => TransferDirection::Receive,
            "drop" => TransferDirection::Deliver,
            _ => return None,
        };
        let (world, place) = self.world.as_ref().zip(step.target())?;
        world.equipment_step(place, direction).ok()?
    }

    /// The mission that says what `robot` has aboard now: the one it has begun and not ended,
    /// one held for a person before any other. With none, one that begins by putting down what
    /// is aboard already, whose order says that there is a payload, and not one whose payload
    /// is still to come or the robot reads is not there ([`Self::drop_not_aboard`]).
    fn begun_by(&self, robot: Uuid) -> Option<MissionId> {
        let held = self.held.iter().find(|(_, hold)| hold.robot == robot);
        let begun = || {
            let mut begun = self.missions.iter().filter(|m| Self::under_way(m));
            begun.find(|m| self.is_for(m, robot)).map(Mission::id)
        };
        let puts_down = || {
            let mut its = self.missions.iter().filter(|m| self.is_for(m, robot));
            let aboard =
                |m: &&Mission| crate::payload_hold::starts_laden(m) && !self.drop_not_aboard(m);
            its.find(aboard).map(Mission::id)
        };
        let held = held.map(|(mission, _)| *mission);
        held.or_else(begun).or_else(puts_down)
    }

    /// What the fleet knows to be aboard `robot` as `task` starts. See
    /// ADR-099 and [`LoadAboard`].
    ///
    /// Within a mission, the last pick or drop it finished says: aboard after a
    /// pick, named by the order's payload type; empty after a drop only when the
    /// equipment's handshake confirmed it. A pick or drop that went out and did
    /// not finish may have moved the payload, so the robot's load is then not
    /// known, unless the word it was resumed on says where the payload is: a robot
    /// without a load sensor leaves the dock by nothing else. A mission that finished neither yet starts as the robot was left:
    /// laden when its first handover is a drop or the fleet remembers a load,
    /// empty only when [`confirmed_empty`](Self::confirmed_empty).
    ///
    /// A move of the fleet's own is judged by the mission the robot is amid, held or not:
    /// what the fleet remembers of a robot is of the work it ended last, and would call one
    /// empty that has taken a payload on since.
    ///
    /// Work let go of for a person before any of it was begun
    /// ([`kept_for_robot`](Self::kept_for_robot)) moved no payload: the load is what it was
    /// when that went out. A leg people load for went out with it aboard.
    ///
    /// A robot that works by slots is told of each payload with its slot
    /// ([`Self::load_by_slot`]).
    pub(super) fn load_at_start(&self, robot: Uuid, task: Uuid) -> LoadAboard {
        if self.slots_of(robot).is_some() {
            return self.load_by_slot(robot);
        }
        let work = self.mission_of_task(task).or_else(|| self.begun_by(robot));
        let named = |mission| {
            self.payload_type_of(mission)
                .map_or_else(Vec::new, |payload| vec![AboardPayload::named(payload)])
        };
        let said = work.and_then(|mission| Some((mission, self.aboard_by(mission, robot)?)));
        match said {
            Some((mission, PayloadJudgement::Present)) => LoadAboard::Laden(named(mission)),
            Some((_, PayloadJudgement::Absent)) => LoadAboard::Empty,
            None if self.remembers_payload(robot) => LoadAboard::Laden(Vec::new()),
            None if self.is_known_empty(robot) => LoadAboard::Empty,
            Some((_, PayloadJudgement::Unknown)) | None => LoadAboard::Unknown,
        }
    }

    /// Whether the payload of `mission` is aboard `robot` as something is sent out to it now;
    /// `None` where the mission has moved none yet, and the robot is as it was left. See
    /// [`Self::load_at_start`].
    pub(super) fn aboard_by(&self, mission_id: MissionId, robot: Uuid) -> Option<PayloadJudgement> {
        let mission = self.missions.of_id(mission_id)?;
        let handovers: Vec<&Task> = mission
            .dag()
            .tasks()
            .iter()
            .filter(|t| crate::payload_hold::HANDOVER_STEPS.contains(&t.task_type()))
            .collect();
        let untouched = self.kept_for_robot.contains(&mission_id);
        let mut unsettled = handovers.iter().filter(|t| {
            t.state() != TaskState::Completed
                && (t.state() != TaskState::Pending || t.attempt() > 1 && !untouched)
        });
        let people_loaded = || {
            let tasks = mission.dag().tasks();
            untouched
                && handovers.is_empty()
                && tasks.iter().any(|t| t.state() == TaskState::Completed)
        };
        if let Some(first) = unsettled.next() {
            let said = first.aboard_again().filter(|_| unsettled.next().is_none());
            // The payload of a pick still at the equipment says nothing of one taken on
            // before it.
            let laden_before = || {
                let last = self.last_handover_step(mission_id);
                last.is_some_and(|step| step.task_type() == "pick")
            };
            return Some(match said {
                Some(aboard) if aboard || laden_before() => PayloadJudgement::Present,
                Some(_) => PayloadJudgement::Absent,
                None => PayloadJudgement::Unknown,
            });
        }
        match self.last_handover_step(mission_id) {
            Some(step) if step.task_type() == "pick" => Some(PayloadJudgement::Present),
            Some(step) if step.is_signalled() => Some(PayloadJudgement::Absent),
            Some(_) => Some(PayloadJudgement::Unknown),
            None => {
                let judged =
                    || crate::payload_hold::judge(mission, robot, &self.failed_unstarted).judgement;
                let aboard = people_loaded() || judged() == PayloadJudgement::Present;
                aboard.then_some(PayloadJudgement::Present)
            }
        }
    }

    /// The payload type `spec` takes on or puts down, if its order names one.
    pub(super) fn payload_handled_by(&self, spec: &TaskSpec) -> Option<String> {
        let hands_over = crate::payload_hold::HANDOVER_STEPS.contains(&spec.task_type.as_str());
        let mission = self.mission_of_task(spec.task_id).filter(|_| hands_over)?;
        self.payload_type_of(mission)
    }

    /// The payload type the order `mission_id` serves carries, if it or its job template
    /// names one.
    pub(super) fn payload_type_of(&self, mission_id: MissionId) -> Option<String> {
        let record = self.orders.record_of_mission(mission_id)?;
        record.order().spec().payload_type().map(str::to_owned)
    }

    /// Whether `input`'s robot handles `payload` by its own word. One that lists no loads is
    /// taken at its roster ([`PayloadFacts::carries`]).
    pub(super) fn handles_load(input: &RobotInput, payload: &str) -> bool {
        let announce = input.handover.announce.as_ref();
        let listed = announce.and_then(|announce| announce.load_types.as_ref());
        listed.is_none_or(|listed| listed.iter().any(|one| one == payload))
    }

    /// Whether `mission` is one `input`'s robot can start by the loads it says it handles, or
    /// one to go on with whatever it says: it has begun, or puts down what is aboard.
    pub(super) fn handles_load_of(&self, input: &RobotInput, mission: &Mission) -> bool {
        Self::under_way(mission)
            || crate::payload_hold::starts_laden(mission)
            || self
                .payload_type_of(mission.id())
                .is_none_or(|payload| Self::handles_load(input, &payload))
    }

    pub(super) fn gather_task_views(&self) -> Vec<TaskView> {
        let mut views = Vec::new();
        for mission in &self.missions {
            if mission.state() != MissionState::Running
                || self.held.contains_key(&mission.id())
                || self.withdrawn.contains_key(&mission.id())
                || self.to_turn.contains(&mission.id())
            {
                continue;
            }
            let completed: HashSet<TaskId> = mission
                .dag()
                .tasks()
                .iter()
                .filter(|t| t.state() == TaskState::Completed)
                .map(Task::id)
                .collect();
            // The robot that takes a mission's first task is held to the rest of
            // it, so it must field everything the rest asks for: a robot that can
            // drive but not lift, given the drive to a pick, would hold the pick
            // no one else may take. The PIO modules its ports ask for count too.
            let rest: Vec<CapabilityId> = if self.mission_robot.contains_key(&mission.id()) {
                Vec::new()
            } else {
                mission
                    .dag()
                    .tasks()
                    .iter()
                    .filter(|t| t.state() == TaskState::Pending)
                    .flat_map(|t| t.required_capabilities().iter().cloned())
                    .chain(self.mission_pio(mission).into_iter().map(CapabilityId::new))
                    .chain(
                        self.mission_docks(mission)
                            .into_iter()
                            .map(CapabilityId::new),
                    )
                    .chain(self.mission_payload(mission).map(CapabilityId::new))
                    .chain(self.not_kept_off(mission.id()))
                    .collect()
            };
            for task_id in mission.dag().ready_tasks(&completed) {
                if let Some(task) = mission.dag().task(task_id)
                    && task.state() == TaskState::Pending
                    && !self.unanswered.contains_key(&task.id().as_uuid())
                {
                    let mut required = task.required_capabilities().to_vec();
                    for cap in &rest {
                        if !required.iter().any(|c| c.as_str() == cap.as_str()) {
                            required.push(cap.clone());
                        }
                    }
                    views.push(TaskView {
                        task_id: task.id().as_uuid(),
                        required_capabilities: required,
                        place: task.target().map(str::to_owned),
                    });
                }
            }
        }
        views
    }

    /// The PIO modules the pending picks and drops of `mission` ask for, against
    /// the world in force.
    pub(super) fn mission_pio(&self, mission: &Mission) -> Vec<&'static str> {
        let Some(world) = self.world.as_ref() else {
            return Vec::new();
        };
        let mut pio = Vec::new();
        for task in mission.dag().tasks() {
            if task.state() != TaskState::Pending || !Self::hands_over(task) {
                continue;
            }
            if let Some(cap) = task
                .target()
                .and_then(|place| world.pio_capability_of(place))
                && !pio.contains(&cap)
            {
                pio.push(cap);
            }
        }
        pio
    }

    /// The payload `mission` carries, as the capability a robot needs to be
    /// given it. See ADR-086.
    pub(super) fn mission_payload(&self, mission: &Mission) -> Option<String> {
        self.payload_type_of(mission.id())
            .map(|p| payload_fit::capability(&p))
    }

    /// The payloads of the running missions, each as its capability and its type.
    pub(super) fn wanted_payloads(&self) -> Vec<(String, String)> {
        let mut wanted: Vec<(String, String)> = Vec::new();
        for mission in &self.missions {
            if mission.state() != MissionState::Running {
                continue;
            }
            if let Some(payload) = self.payload_type_of(mission.id())
                && !wanted.iter().any(|(_, p)| *p == payload)
            {
                wanted.push((payload_fit::capability(&payload), payload));
            }
        }
        wanted
    }

    /// Whether `task` is a pick or a drop: the only work that hands a payload
    /// over at a port, and so the only work that goes into a dock. See ADR-094.
    fn hands_over(task: &Task) -> bool {
        [StepKind::Pick, StepKind::Drop]
            .map(StepKind::action_task_type)
            .contains(&Some(task.task_type()))
    }

    /// The docks `mission`'s pending picks and drops go into, each as the
    /// capability a robot needs to be given them: only a robot whose model can
    /// drive the dock takes the mission. See ADR-094. With them comes that one of its slots
    /// does for all of it ([`Self::slot_ask_of`]).
    pub(super) fn mission_docks(&self, mission: &Mission) -> Vec<String> {
        let Some(world) = self.world.as_ref() else {
            return Vec::new();
        };
        let mut docks: Vec<String> = Vec::new();
        for task in mission.dag().tasks() {
            if task.state() != TaskState::Pending || !Self::hands_over(task) {
                continue;
            }
            if let Some((contact, _)) = task.target().and_then(|place| world.dock_at(place)) {
                let cap = dock_fit::capability(contact);
                if !docks.contains(&cap) {
                    docks.push(cap);
                }
            }
        }
        docks.extend(self.slot_ask_of(mission).map(|ask| ask.capability));
        docks
    }

    /// The docks of the running missions' pending picks and drops, by the
    /// capability that names each, and what those missions ask of one slot.
    pub(super) fn wanted_docks(&self) -> WantedDocks {
        let Some(world) = self.world.as_ref() else {
            return WantedDocks::default();
        };
        let mut docks: Vec<(String, Dock)> = Vec::new();
        let mut slots: Vec<SlotAsk> = Vec::new();
        for mission in &self.missions {
            if mission.state() != MissionState::Running {
                continue;
            }
            if let Some(ask) = self.slot_ask_of(mission)
                && !slots.iter().any(|had| had.capability == ask.capability)
            {
                slots.push(ask);
            }
            for task in mission.dag().tasks() {
                if task.state() != TaskState::Pending || !Self::hands_over(task) {
                    continue;
                }
                if let Some((contact, dock)) = task.target().and_then(|place| world.dock_at(place))
                {
                    let cap = dock_fit::capability(contact);
                    if !docks.iter().any(|(c, _)| *c == cap) {
                        docks.push((cap, dock));
                    }
                }
            }
        }
        WantedDocks { docks, slots }
    }

    /// The docks `order`'s picks and drops go into. Only a pick or a drop goes
    /// into a dock; other work at a dock's port is done at its entry node, and an
    /// order without steps only drives. See ADR-094.
    pub(super) fn order_docks(world: &WorldContext, order: &HostOrder) -> Vec<Dock> {
        order
            .steps
            .iter()
            .filter(|s| {
                matches!(
                    Self::host_step_kind(s.kind),
                    StepKind::Pick | StepKind::Drop
                )
            })
            .filter_map(|s| world.dock_at(&s.target).map(|(_, dock)| dock))
            .collect()
    }

    /// Whether `robot` can drive every dock in `docks`. A robot that does not
    /// say how it drives is not judged: it refuses a dock it cannot drive when
    /// it takes the work.
    pub(super) fn drives_docks<'a>(
        robot: &RobotInput,
        mut docks: impl Iterator<Item = &'a Dock>,
    ) -> bool {
        let drive = robot
            .handover
            .announce
            .as_ref()
            .and_then(|announce| announce.drive.as_ref());
        drive.is_none_or(|drive| docks.all(|dock| dock_fit::can_work(drive, dock)))
    }

    /// Whether a pinned task goes to its robot even while the fleet gives that
    /// robot no new work: its mission is under way, and work a robot holds goes
    /// on, or it is a software update, which is how a robot the fleet holds
    /// back for its software is put right.
    pub(super) fn goes_on_regardless(&self, task_uuid: Uuid) -> bool {
        let Some(mission_id) = self.mission_of_task(task_uuid) else {
            return false;
        };
        self.mission_of(task_uuid).is_some_and(Self::under_way)
            || self.orders.record_of_mission(mission_id).is_some_and(|r| {
                matches!(r.order().spec().intent, OrderIntent::SoftwareUpdate { .. })
            })
    }

    /// The mission `task_uuid` belongs to.
    pub(super) fn mission_of(&self, task_uuid: Uuid) -> Option<&Mission> {
        let id = self.mission_of_task(task_uuid)?;
        self.missions.iter().find(|m| m.id() == id)
    }

    pub(super) fn gather_robot_views(&self, inputs: &[RobotInput]) -> Vec<RobotView> {
        self.robot_views(inputs, false)
    }

    /// The robots work can go to, as [`gather_robot_views`](Self::gather_robot_views)
    /// gathers them, and with `waiting` also those on their way to a wait node,
    /// which can be called back for it (ADR-095).
    pub(super) fn robot_views(&self, inputs: &[RobotInput], waiting: bool) -> Vec<RobotView> {
        let docks = self.wanted_docks();
        let payloads = self.wanted_payloads();
        self.robot_views_of(inputs, waiting, &docks, &payloads, |_| true)
    }

    /// The robots bound to a mission under way.
    pub(super) fn robots_begun(&self) -> HashSet<Uuid> {
        let begun = self.missions.iter().filter(|m| Self::under_way(m));
        let robots = begun.filter_map(|m| self.mission_robot.get(&m.id()));
        robots.copied().collect()
    }

    /// Why `input`'s robot is given no work that is not pinned to it; `None` where it is, as far
    /// as the fleet's own judgement goes: whether it is available is its own to say. With
    /// `waiting`, one on its way to a wait node may be called back for it (ADR-095). `carrying`
    /// are the [robots that may carry a payload](Self::carrying_robots), `begun` those with a
    /// [mission under way](Self::robots_begun).
    ///
    /// Everything that gives work, or counts on a robot for it, asks this, so none counts on a
    /// robot that the others would not give it to.
    pub(super) fn kept_from_work(
        &self,
        input: &RobotInput,
        waiting: bool,
        carrying: &HashSet<Uuid>,
        begun: &HashSet<Uuid>,
    ) -> Option<KeptFromWork> {
        let robot = input.robot_id;
        // One still running work it was told to stop takes new work once it says it is done.
        let standing = input.tripped
            || self.ended_stops.keys().any(|(told, _)| *told == robot)
            || self.charge_unknown(input)
            || !self.robot_in_service(input)
            || !self.takes_work(robot)
            || !may_be_sent(input);
        if standing {
            return Some(KeptFromWork::Standing);
        }
        // A robot that may carry a payload takes only work pinned to it: one a finished order
        // left carrying, and one a drop yet to go out says is loaded.
        if carrying.contains(&robot) {
            return Some(KeptFromWork::Carrying);
        }
        // One whose mission is ending takes none either: what that leaves aboard is known, and
        // the robot free for all, only once it has ended. One in a charge cycle is reserved for
        // charging.
        let until_done = begun.contains(&robot)
            || self.charge_assignments.contains_key(&robot)
            || self.park_moves.contains_key(&robot)
            || self.rejoin_moves.contains_key(&robot)
            || !waiting && self.wait_moves.contains_key(&robot)
            || self.has_work_out(robot)
            || self.needs_charging(input);
        until_done.then_some(KeptFromWork::UntilDone)
    }

    /// [`robot_views`](Self::robot_views) of the robots `among` keeps, with
    /// the docks and payloads work asks for worked out already.
    pub(super) fn robot_views_of(
        &self,
        inputs: &[RobotInput],
        waiting: bool,
        docks: &WantedDocks,
        payloads: &[(String, String)],
        among: impl Fn(&RobotInput) -> bool,
    ) -> Vec<RobotView> {
        let (carrying, begun) = (self.carrying_robots(), self.robots_begun());
        inputs
            .iter()
            .filter(|input| among(input))
            .filter(|input| {
                let kept = self.kept_from_work(input, waiting, &carrying, &begun);
                kept.is_none()
            })
            .map(|input| RobotView {
                robot_id: input.robot_id,
                capabilities: self.work_capabilities(input, docks, payloads),
                available: input.available,
            })
            .collect()
    }
}

/// The docks work asks for, and what it asks of the one slot its payload goes through.
#[derive(Debug, Default)]
pub(super) struct WantedDocks {
    /// Each by the capability that names it.
    pub(super) docks: Vec<(String, Dock)>,
    /// None where no robot works by slots.
    pub(super) slots: Vec<SlotAsk>,
}

/// Why a robot is given no work that is not pinned to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum KeptFromWork {
    /// It is at work, on a move of the fleet's or to charge, which ends by itself.
    UntilDone,
    /// It has a payload, or may have. That ends by itself only where work of its own puts it
    /// down.
    Carrying,
    /// It waits for a person, or for its own word.
    Standing,
}

impl PayloadBusy {
    /// The refusal's code, for a console to word it and to point at the work.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Held => crate::message_codes::HELD,
            Self::UnderWay => crate::message_codes::UNDER_WAY,
        }
    }
}

#[cfg(test)]
mod one_slot_tests;
#[cfg(test)]
mod tests;
