//! The payloads of a robot whose slots have names, slot by slot: what each slot's sensor
//! reads, what work now over left in it, and what the fleet makes of the two with the work
//! under way.
//!
//! A robot of one slot has none of it. Its payload is what
//! [`laden`](FleetCore::laden), [`confirmed_empty`](FleetCore::confirmed_empty) and
//! [`aboard_ids`](FleetCore::aboard_ids) say, which for a robot of several say only what
//! nobody can put in a slot, and what it is known by once it no longer works by them. See
//! ADR-115.

pub(super) mod choose;
mod load;

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, HashMap};

use super::payload_moves::steps;
use super::{
    Alarm, AlarmGrade, AlarmRecovery, DECK_MISMATCH_CODE, FleetCore, Mission, MissionId,
    PayloadJudgement, PayloadMark, RobotInput, Task, TaskState, Uuid, alarm_params,
};
use crate::deck::{DeckFit, fit};
use crate::payload_hold::{HANDOVER_STEPS, starts_laden};
use crate::persist::SlotPayloadRow;

/// What work now over left in one slot of a robot, or a person said of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct SlotLeft {
    pub(super) aboard: bool,
    /// Known empty on evidence, not memory alone, as
    /// [`confirmed_empty`](FleetCore::confirmed_empty) is of a whole robot.
    pub(super) confirmed: bool,
    pub(super) payload_type: Option<String>,
    /// Kept with nothing remembered [`aboard`](Self::aboard) where a person sent the robot
    /// elsewhere with it, as [`aboard_ids`](FleetCore::aboard_ids) does.
    pub(super) payload_id: Option<String>,
}

/// What one slot of a robot holds from a [`PayloadMark`] on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SlotMark {
    /// The slot, as the robot's model names it; `None` = aboard, and nobody knows where.
    pub slot: Option<String>,
    /// Whether a payload is in it.
    pub aboard: bool,
    /// The payload's type, where it is known.
    pub payload_type: Option<String>,
    /// The payload's identifier, where it is known.
    pub payload_id: Option<String>,
}

impl SlotMark {
    fn of(slot: &str, left: &SlotLeft) -> Self {
        Self {
            slot: Some(slot.to_owned()),
            aboard: left.aboard,
            payload_type: left.payload_type.clone(),
            payload_id: left.payload_id.clone(),
        }
    }
}

/// What one slot of a robot holds now, for the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotAboard {
    /// The slot, as the robot's model names it.
    pub slot: String,
    /// Whether a payload is in it, as the fleet judges it.
    pub judgement: PayloadJudgement,
    /// Whether the fleet remembers one there between orders.
    pub remembered: bool,
    /// What the slot's own sensor reads; `None` = it has none, or the robot is silent.
    pub reads: Option<bool>,
    /// The type of the payload judged to be there, where it is known.
    pub payload_type: Option<String>,
    /// Its identifier, where it is known.
    pub payload_id: Option<String>,
}

/// What this run has learned of a robot's payload with no word of a slot, each beside what
/// those before it say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum LearnedSince {
    /// One was taken on or off, or is aboard: no word before that says a slot is empty, or
    /// which payload it is.
    Handover,
    /// One aboard in no slot anyone could name is off.
    UnnamedOff,
    /// A person said that there is none.
    SaidEmpty,
}

/// Which of the payloads the fleet remembers aboard a robot that of a mission is.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum LeftIn {
    /// The one left in this slot.
    Slot(String),
    /// One aboard in no slot anyone could name, or that the fleet does not remember.
    Unnamed,
    /// None of them, as the mission took it on itself, or nobody can say which.
    Unsure,
}

/// Where the payload of a mission is on its robot.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct InHand {
    /// The slot the robot was told with the last pick or drop that went out.
    told: Option<String>,
    /// Whether a pick or drop went out.
    moved: bool,
    left: LeftIn,
}

impl InHand {
    /// The same, of a pick or drop that worked the slot `told`.
    pub(super) fn through(self, told: Option<String>) -> Self {
        Self { told, ..self }
    }

    /// The slot it is in or goes through, where that is known.
    pub(super) fn slot(self) -> Option<String> {
        self.told.or(match self.left {
            LeftIn::Slot(slot) => Some(slot),
            LeftIn::Unnamed | LeftIn::Unsure => None,
        })
    }
}

/// What a mission says of the slot its payload goes through.
struct Claim {
    mission: MissionId,
    /// `None` = the robot was told no slot, and the fleet remembers the payload in none.
    slot: Option<String>,
    judgement: PayloadJudgement,
    /// The payload is off, and the equipment confirmed it.
    confirmed: bool,
}

impl FleetCore {
    /// Reads which robots work by slots and what those slots' sensors read. Of a silent
    /// robot no reading counts, as in [`loads_read`](Self::loads_read). A slot reported more
    /// than once has something in it by any of those that say so, and is empty by all.
    pub(super) fn read_decks(&mut self, inputs: &[RobotInput]) {
        self.decks.clear();
        self.of_one_slot.clear();
        self.slots_read.clear();
        self.read_beside_slots.clear();
        for input in inputs {
            let slots = match self.deck_fit(input) {
                DeckFit::BySlot(slots) => slots,
                DeckFit::OneSlot => {
                    if input.handover.announce.is_some() {
                        self.of_one_slot.insert(input.robot_id);
                    }
                    continue;
                }
                DeckFit::Apart { .. } => continue,
            };
            let mut loads: HashMap<String, Option<bool>> = HashMap::new();
            for read in input.reported_slot_loads.iter().filter(|_| !input.silent) {
                if slots.contains(&read.slot) {
                    let known = loads.entry(read.slot.clone()).or_insert(read.load);
                    if *known != Some(true) && *known != read.load {
                        *known = read.load.filter(|aboard| *aboard);
                    }
                } else if read.load != Some(false) {
                    self.read_beside_slots.insert(input.robot_id);
                }
            }
            let read = loads.into_iter();
            let read = read.filter_map(|(slot, load)| Some((slot, load?)));
            self.slots_read.insert(input.robot_id, read.collect());
            self.decks.insert(input.robot_id, slots);
        }
    }

    fn deck_fit(&self, input: &RobotInput) -> DeckFit {
        let announce = input.handover.announce.as_ref();
        fit(announce, self.payload_facts.deck(input.robot_id))
    }

    /// The slots of `robot`, where it works by slots: it says it does, and names the slots
    /// its model has. `None` for a robot of one, which is told no slot and has nothing kept
    /// by slot. A slot switched off is among them: it takes no payload, and may hold one.
    pub(super) fn slots_of(&self, robot: Uuid) -> Option<&[String]> {
        self.decks.get(&robot).map(Vec::as_slice)
    }

    /// What the load sensor of `slot` of `robot` reads; that of the whole robot without one.
    pub(super) fn reads(&self, robot: Uuid, slot: Option<&str>) -> Option<bool> {
        match slot {
            Some(slot) => self.slots_read.get(&robot)?.get(slot).copied(),
            None => self.loads_read.get(&robot).copied(),
        }
    }

    /// What the load sensor over the payload `step` of `robot` moves reads: that of its slot, or
    /// of the whole robot for one of one slot. Of a robot that works by slots and was told none
    /// for it, the whole tells of that payload only that nothing is aboard.
    pub(super) fn reads_at(&self, robot: Uuid, step: &Task) -> Option<bool> {
        self.reads_through(robot, step.slot())
    }

    /// What `robot` reads of the payload of `mission`, wherever on it that is. In a slot nobody
    /// was told, it is aboard where a slot reads loaded that nothing else accounts for: one that
    /// holds another payload says nothing of this one. `None` where no sensor says.
    pub(super) fn reads_in_hand(&self, robot: Uuid, mission: MissionId) -> Option<bool> {
        let slot = self.in_hand(mission, robot).slot();
        let unnamed = || {
            let deck = self.slots_of(robot).filter(|_| slot.is_none())?;
            let claims = self.claims(robot);
            (self.reads_one_unaccounted_for(robot, deck, &claims)).then_some(true)
        };
        self.reads_through(robot, slot.as_deref()).or_else(unnamed)
    }

    /// What the sensor of `slot` of `robot` reads, or that of a robot of one slot. One that reads
    /// nothing aboard at all has nothing in any slot.
    fn reads_through(&self, robot: Uuid, slot: Option<&str>) -> Option<bool> {
        let whole = self.reads(robot, None);
        if slot.is_none() && self.slots_of(robot).is_none() {
            return whole;
        }
        let of_slot = slot.and_then(|slot| self.reads(robot, Some(slot)));
        of_slot.or(whole.filter(|aboard| !aboard))
    }

    /// The same of the pick or drop `mission` stopped in, whose failed handshake its robot
    /// reported.
    pub(super) fn reads_at_failed_handshake(&self, robot: Uuid, mission: &Mission) -> Option<bool> {
        let failed = crate::payload_hold::reported_handshake(mission, &self.handshake_failures);
        failed.and_then(|(step, _)| self.reads_at(robot, step))
    }

    /// Whether `robot` works by slots or has payloads remembered by slot, as one that has
    /// yet to announce itself after a restart.
    pub(super) fn is_kept_by_slot(&self, robot: Uuid) -> bool {
        self.decks.contains_key(&robot) || self.slots_left.contains_key(&robot)
    }

    /// Whether the fleet remembers a payload in a slot of `robot`.
    pub(super) fn remembers_in_a_slot(&self, robot: Uuid) -> bool {
        let slots = self.slots_left.get(&robot);
        slots.is_some_and(|slots| slots.values().any(|left| left.aboard))
    }

    /// The robots the fleet remembers a payload in a slot of.
    pub(super) fn robots_laden_by_slot(&self) -> impl Iterator<Item = Uuid> {
        let robots = self.slots_left.keys().copied();
        robots.filter(|robot| self.remembers_in_a_slot(*robot))
    }

    /// Whether `robot` is known to be empty on evidence, not memory alone: one that works by
    /// slots only where every slot is, and any other as one of one slot.
    pub(super) fn is_known_empty(&self, robot: Uuid) -> bool {
        if let Some(slots) = self.slots_of(robot) {
            let claims = self.claims(robot);
            let judge = |slot: &String| self.judge_slot(robot, slot, &claims);
            return slots
                .iter()
                .all(|slot| judge(slot) == PayloadJudgement::Absent);
        }
        self.confirmed_empty.contains(&robot) && !self.remembers_in_a_slot(robot)
    }

    /// The identifier of the payload work now over left in `slot` of `robot`, or on the
    /// robot, where it is known.
    pub(super) fn id_aboard(&self, robot: Uuid, slot: Option<&str>) -> Option<&String> {
        match slot {
            Some(slot) => {
                let left = self.slots_left.get(&robot)?.get(slot)?;
                left.payload_id.as_ref()
            }
            None => self.aboard_ids.get(&robot),
        }
    }

    /// Where the payload of `mission` is on `robot`: the slot told with the last pick or drop
    /// that went out, and which of the payloads the fleet remembers aboard it is.
    pub(super) fn in_hand(&self, mission: MissionId, robot: Uuid) -> InHand {
        let found = self.missions.of_id(mission);
        let handovers = found.into_iter().flat_map(steps);
        let handovers = handovers.filter(|t| HANDOVER_STEPS.contains(&t.task_type()));
        let handovers: Vec<&Task> = handovers.collect();
        let went_out = |t: &Task| t.went_out() || self.answer_due(t);
        let mut sent = handovers.iter().rev().filter(|t| went_out(t));
        let told = sent.find_map(|t| t.slot()).map(str::to_owned);
        // One that starts with a drop puts down what the robot came with, until it picks.
        let came_with = handovers.first().is_some_and(|t| t.task_type() == "drop")
            && !handovers.iter().skip(1).any(|t| went_out(t));
        InHand {
            left: if came_with {
                self.left_in(mission, robot, told.as_deref())
            } else {
                LeftIn::Unsure
            },
            moved: handovers.iter().any(|t| went_out(t)),
            told,
        }
    }

    /// Which payload aboard `robot` its order `mission` came to put down, `through` the slot
    /// told for that.
    ///
    /// It is the one the order names, or else the only one there is (ADR-035). Put down
    /// through a slot where the fleet remembers none, it is one nobody can put in a slot, if
    /// the others read empty: with one of them not known, that may be in there. Nor is it known
    /// while the robot is not known to work by slots: the payload remembered in another slot is
    /// in there still.
    fn left_in(&self, mission: MissionId, robot: Uuid, through: Option<&str>) -> LeftIn {
        let deck = self.slots_of(robot);
        let is_of_another = |slot: &String| deck.is_none_or(|deck| deck.contains(slot));
        let held = |left: &SlotLeft| left.aboard || left.payload_id.is_some();
        let slots = self.slots_left.get(&robot).into_iter().flatten();
        let slots: Vec<_> = slots.filter(|(_, left)| held(left)).collect();
        if let Some(told) = through
            && slots.iter().any(|(slot, _)| *slot == told)
        {
            return LeftIn::Slot(told.to_owned());
        }
        let id = self.aboard_ids.get(&robot);
        let unnamed = (self.laden.contains(&robot) || id.is_some()).then_some((None, id));
        let places = slots.into_iter();
        let places = places.filter(|(slot, _)| through.is_none() || !is_of_another(slot));
        let places = places.map(|(slot, left)| (Some(slot), left.payload_id.as_ref()));
        let places: Vec<_> = places.chain(unnamed).collect();
        let place =
            |slot: Option<&String>| slot.map_or(LeftIn::Unnamed, |s| LeftIn::Slot(s.clone()));

        let order = self.orders.record_of_mission(mission);
        let named = order.and_then(|r| r.order().spec().payload_id.as_ref());
        let its = places
            .iter()
            .filter(|(_, id)| named.is_some() && *id == named);
        let its: Vec<_> = its.collect();
        if let [(slot, _)] = its[..] {
            return place(*slot);
        }
        let others_empty = |told: &str| {
            let empty = |slot: &String| self.reads(robot, Some(slot)) == Some(false);
            deck.is_some_and(|deck| deck.iter().all(|slot| slot == told || empty(slot)))
        };
        match places[..] {
            [] if through.is_none() => LeftIn::Unnamed,
            [(slot, id)]
                if (id.is_none() || named.is_none()) && through.is_none_or(others_empty) =>
            {
                place(slot)
            }
            _ => LeftIn::Unsure,
        }
    }

    /// The identifier of the payload `robot` came with for `mission`, which starts by putting
    /// it down, where that is known.
    pub(super) fn id_brought(&self, mission: MissionId, robot: Uuid) -> Option<String> {
        if !self.is_kept_by_slot(robot) {
            return self.aboard_ids.get(&robot).cloned();
        }
        let id = match self.in_hand(mission, robot).left {
            LeftIn::Slot(slot) => self.id_aboard(robot, Some(&slot)),
            LeftIn::Unnamed => self.id_aboard(robot, None),
            LeftIn::Unsure => None,
        };
        id.cloned()
    }

    /// Notes that this run learned `what` of `robot`.
    pub(super) fn learn(&mut self, robot: Uuid, what: LearnedSince) {
        let known = self.learned_since.entry(robot).or_insert(what);
        *known = what.max(*known);
    }

    /// Lets go of what says that slots of `robot` are empty, and returns those it was said of.
    pub(super) fn lose_slot_evidence(&mut self, robot: Uuid) -> Vec<SlotMark> {
        let slots = self.slots_left.get_mut(&robot).into_iter().flatten();
        let lost = slots.filter_map(|(slot, left)| {
            std::mem::take(&mut left.confirmed).then(|| SlotMark::of(slot, left))
        });
        lost.collect()
    }

    /// Remembers that the payload of work now over, `in_hand` until then, is off `robot`, by the
    /// ending of `order`; `confirmed` by the equipment.
    ///
    /// Where nobody can say which payload that was, none is forgotten.
    pub(super) fn remember_off(
        &mut self,
        robot: Uuid,
        in_hand: InHand,
        order: Option<Uuid>,
        confirmed: bool,
    ) {
        let InHand { told, moved, left } = in_hand;
        let kept_by_slot = self.is_kept_by_slot(robot);
        let unnamed = left == LeftIn::Unnamed;
        if unnamed {
            self.learn(robot, LearnedSince::UnnamedOff);
        }
        if let LeftIn::Slot(slot) = left
            && told.as_ref() != Some(&slot)
        {
            self.remember_in_slot(robot, &slot, SlotLeft::default(), order);
        }
        if told.is_none() && (moved || !kept_by_slot) {
            let another = kept_by_slot && !unnamed && self.laden.contains(&robot);
            // The equipment confirms the one payload. Of the other slots that says nothing, nor
            // where it is not known whether the robot has others.
            let confirmed = confirmed && (!kept_by_slot || self.of_one_slot.contains(&robot));
            self.remember_payload(robot, another, order, confirmed);
            return;
        }
        if unnamed && (self.laden.remove(&robot) | self.aboard_ids.remove(&robot).is_some()) {
            self.payload_marks.push(PayloadMark {
                robot,
                aboard: self.remembers_payload(robot),
                order,
                slots: self.unnamed_mark(robot).into_iter().collect(),
            });
        }
        if let Some(told) = told {
            let left = SlotLeft {
                confirmed,
                ..SlotLeft::default()
            };
            self.remember_in_slot(robot, &told, left, order);
        }
    }

    /// Remembers what is left in `slot` of `robot`, marking a change for the ledger with the
    /// `order` that made it.
    pub(super) fn remember_in_slot(
        &mut self,
        robot: Uuid,
        slot: &str,
        left: SlotLeft,
        order: Option<Uuid>,
    ) {
        // Said of the whole robot, that is overtaken.
        self.confirmed_empty.remove(&robot);
        let slots = self.slots_left.entry(robot).or_default();
        if slots.get(slot) == Some(&left) {
            return;
        }
        let mut marks = vec![SlotMark::of(slot, &left)];
        slots.insert(slot.to_owned(), left);
        marks.extend(self.unnamed_mark(robot).filter(|mark| mark.aboard));
        self.payload_marks.push(PayloadMark {
            robot,
            aboard: self.remembers_payload(robot),
            order,
            slots: marks,
        });
    }

    /// What the fleet remembers aboard `robot` in no slot it could name; `None` for a robot
    /// of one slot, whose payload needs none.
    pub(super) fn unnamed_mark(&self, robot: Uuid) -> Option<SlotMark> {
        self.is_kept_by_slot(robot).then(|| SlotMark {
            slot: None,
            aboard: self.laden.contains(&robot),
            payload_type: None,
            payload_id: self.aboard_ids.get(&robot).cloned(),
        })
    }

    /// Remembers what a person says is aboard `robot`, and returns what each of its slots
    /// holds by it, none for a robot of one slot.
    ///
    /// Empty is said of every slot. A payload aboard is where the fleet remembers one; where
    /// it remembers none, nobody has said in which slot it is, and none is known to be empty
    /// any more. That is marked apart: in the person's own row a slot not aboard is one they
    /// said to be empty.
    pub(super) fn remember_said(&mut self, robot: Uuid, aboard: bool) -> Vec<SlotMark> {
        if !aboard {
            self.learn(robot, LearnedSince::SaidEmpty);
        }
        if !self.is_kept_by_slot(robot) {
            self.remember_payload(robot, aboard, None, true);
            return Vec::new();
        }
        if !aboard {
            self.remember_payload(robot, false, None, true);
            let named = self.slots_of(robot).unwrap_or_default().to_vec();
            let slots = self.slots_left.entry(robot).or_default();
            for slot in named {
                slots.entry(slot).or_default();
            }
            for left in slots.values_mut() {
                *left = SlotLeft {
                    confirmed: true,
                    ..SlotLeft::default()
                };
            }
        } else if !self.remembers_payload(robot) {
            let slots = self.lose_slot_evidence(robot);
            self.remember_payload(robot, true, None, true);
            if !slots.is_empty() {
                self.payload_marks.push(PayloadMark {
                    robot,
                    aboard: true,
                    order: None,
                    slots,
                });
            }
        }
        let slots = self.slots_left.get(&robot).into_iter().flatten();
        let mut marks: Vec<SlotMark> = slots.map(|(slot, left)| SlotMark::of(slot, left)).collect();
        // The person's word stands for the slots it was said of, and for no other: read back,
        // a slot this says to be empty is one a person said so of.
        marks.retain(|mark| mark.aboard == aboard);
        marks.extend(self.unnamed_mark(robot));
        marks
    }

    /// Remembers what a person says is in `slot` of `robot`, a slot of its model, and returns
    /// what it changed. Of the other slots that says nothing.
    ///
    /// A payload aboard in no slot anyone could name is the one they found there, unless the
    /// fleet remembers another in it.
    pub(super) fn remember_said_of(
        &mut self,
        robot: Uuid,
        slot: &str,
        aboard: bool,
    ) -> Vec<SlotMark> {
        let known = self.slots_left.get(&robot).and_then(|s| s.get(slot));
        let known = known.filter(|left| left.aboard).cloned();
        let mut found = false;
        let left = match known {
            _ if !aboard => SlotLeft {
                confirmed: true,
                ..SlotLeft::default()
            },
            Some(known) => known,
            None => {
                let payload_id = self.aboard_ids.remove(&robot);
                found = self.laden.remove(&robot) | payload_id.is_some();
                SlotLeft {
                    aboard,
                    payload_id,
                    ..SlotLeft::default()
                }
            }
        };
        if found {
            self.learn(robot, LearnedSince::UnnamedOff);
        }
        // Said of the whole robot, that is overtaken.
        self.confirmed_empty.remove(&robot);
        let mut marks = vec![SlotMark::of(slot, &left)];
        let slots = self.slots_left.entry(robot).or_default();
        slots.insert(slot.to_owned(), left);
        marks.extend(self.unnamed_mark(robot).filter(|_| found));
        marks
    }

    /// Whether the fleet remembers a payload aboard `robot`, which works by slots, and nobody
    /// has said in which.
    #[must_use]
    pub fn remembers_in_no_slot(&self, robot: Uuid) -> bool {
        self.unnamed_mark(robot).is_some_and(|mark| mark.aboard)
    }

    /// Whether `robot` works by slots and has one called `slot`.
    #[must_use]
    pub fn has_slot(&self, robot: Uuid, slot: &str) -> bool {
        let mut slots = self.slots_of(robot).into_iter().flatten();
        slots.any(|named| named == slot)
    }

    /// The slot of its robot the payload of `mission` is in or goes through, where the robot
    /// works by slots and that is known.
    #[must_use]
    pub fn slot_of_mission(&self, mission: Uuid) -> Option<String> {
        let mission = MissionId::from_uuid(mission);
        let robot = *self.mission_robot.get(&mission)?;
        self.slots_of(robot)?;
        self.in_hand(mission, robot).slot()
    }

    /// The work of `robot`, begun or held, whose payload is or may be in `slot`: one in a slot
    /// nobody was told may be in any.
    pub(super) fn work_through(&self, robot: Uuid, slot: &str) -> Option<MissionId> {
        let is_begun = |mission: &MissionId| {
            let live = self.missions.of_id(*mission);
            self.held.contains_key(mission) || live.is_some_and(Self::under_way)
        };
        let claims = self.claims(robot).into_iter();
        let may_be_there = |claim: &Claim| {
            claim.judgement != PayloadJudgement::Absent
                && claim.slot.as_deref().is_none_or(|its| its == slot)
                && is_begun(&claim.mission)
        };
        claims
            .filter(may_be_there)
            .map(|claim| claim.mission)
            .next()
    }

    /// Keeps `payload_id` for `slot` of `robot`, which was sent elsewhere with that payload
    /// by a person: the fleet does not remember it aboard, and the next drop may be of it.
    pub(super) fn keep_id_in_slot(
        &mut self,
        robot: Uuid,
        slot: &str,
        payload_id: String,
        order: Option<Uuid>,
    ) {
        let slots = self.slots_left.get(&robot);
        let mut left = slots.and_then(|s| s.get(slot)).cloned().unwrap_or_default();
        left.payload_id = Some(payload_id);
        self.remember_in_slot(robot, slot, left, order);
    }

    /// Forgets which payload was left in a slot that reads empty, as
    /// [`forget_ids_taken_off`](Self::forget_ids_taken_off) does of a whole robot.
    pub(super) fn forget_ids_taken_out(&mut self) {
        let mut taken_out = Vec::new();
        for (robot, slots) in &self.slots_left {
            for (slot, left) in slots {
                if left.payload_id.is_some()
                    && !left.aboard
                    && self.reads(*robot, Some(slot)) == Some(false)
                    && !self.mission_robot.values().any(|of| of == robot)
                {
                    let left = SlotLeft {
                        payload_id: None,
                        ..left.clone()
                    };
                    taken_out.push((*robot, slot.clone(), left));
                }
            }
        }
        for (robot, slot, left) in taken_out {
            self.remember_in_slot(robot, &slot, left, None);
        }
    }

    /// What the work `robot` has and may have begun says of its slots: nothing, where it has
    /// come to its first pick and that has not gone out. One that begins by putting down what is
    /// aboard says so before it has begun ([`Self::says_aboard_unsent`]).
    fn claims(&self, robot: Uuid) -> Vec<Claim> {
        let its = |m: &&Mission| {
            self.is_for(m, robot) && (!self.nothing_sent(m) || self.says_aboard_unsent(m, robot))
        };
        let missions = self.missions.iter().filter(its);
        missions
            .filter_map(|mission| {
                let id = mission.id();
                let slot = self.in_hand(id, robot).slot();
                let mut judgement = self.held.get(&id).map_or_else(
                    || crate::payload_hold::judge(mission, robot, &self.failed_unstarted).judgement,
                    |hold| hold.judgement,
                );
                let last = self.last_handover_step(id);
                let put_down = last.filter(|step| step.task_type() == "drop");
                if judgement == PayloadJudgement::Unknown && self.is_yet_to_pick(mission) {
                    last?;
                    if put_down.is_some() {
                        judgement = PayloadJudgement::Absent;
                    }
                }
                let confirmed = judgement == PayloadJudgement::Absent
                    && put_down
                        .is_some_and(|step| step.is_signalled() && step.slot() == slot.as_deref());
                Some(Claim {
                    mission: id,
                    slot,
                    judgement,
                    confirmed,
                })
            })
            .collect()
    }

    /// Whether `mission`, of which nothing went out to `robot`, is a word all the same that the
    /// robot has a payload: it begins by putting one down, which is aboard as far as anything
    /// tells, or was as the work was held. Of a robot the fleet knows to have one it says nothing
    /// new.
    fn says_aboard_unsent(&self, mission: &Mission, robot: Uuid) -> bool {
        let is_aboard = || match self.held.get(&mission.id()) {
            Some(hold) => hold.judgement != PayloadJudgement::Absent,
            None => !self.drop_not_aboard(mission),
        };
        starts_laden(mission) && !self.remembers_payload(robot) && is_aboard()
    }

    /// Whether `mission` stands before a pick no robot was sent.
    pub(super) fn is_yet_to_pick(&self, mission: &Mission) -> bool {
        let next = steps(mission).find(|t| t.state() != TaskState::Completed);
        next.is_some_and(|t| t.task_type() == "pick" && !t.went_out() && !self.answer_due(t))
    }

    /// Whether a payload is in `slot` of `robot`, by its work's `claims`, by what work now
    /// over left there and by the slot's sensor.
    ///
    /// Work under way speaks for the slot it uses before what was left there. A slot nothing
    /// is known to be in is empty where its sensor says so or there is evidence of it; one
    /// without a sensor is not known. Neither is one whose sensor reads what the fleet knows
    /// nothing of, nor any that is not known to be laden while a payload is aboard that
    /// nobody can put in one of them ([`Self::has_one_in_no_slot`]). See ADR-099.
    fn judge_slot(&self, robot: Uuid, slot: &str, claims: &[Claim]) -> PayloadJudgement {
        match self.judge_slot_alone(robot, slot, claims) {
            PayloadJudgement::Absent if self.has_one_in_no_slot(robot, claims) => {
                PayloadJudgement::Unknown
            }
            judged => judged,
        }
    }

    /// [`Self::judge_slot`] by what is said of `slot` itself.
    fn judge_slot_alone(&self, robot: Uuid, slot: &str, claims: &[Claim]) -> PayloadJudgement {
        let its = || {
            claims
                .iter()
                .filter(|claim| claim.slot.as_deref() == Some(slot))
        };
        for judgement in [PayloadJudgement::Present, PayloadJudgement::Unknown] {
            if its().any(|claim| claim.judgement == judgement) {
                return judgement;
            }
        }
        let left = self.slots_left.get(&robot).and_then(|s| s.get(slot));
        let left = left.filter(|_| its().next().is_none());
        if left.is_some_and(|left| left.aboard) {
            return PayloadJudgement::Present;
        }
        let confirmed =
            left.is_some_and(|left| left.confirmed) || its().any(|claim| claim.confirmed);
        let empty = match self.reads(robot, Some(slot)) {
            Some(aboard) => !aboard,
            None => confirmed,
        };
        if empty {
            PayloadJudgement::Absent
        } else {
            PayloadJudgement::Unknown
        }
    }

    /// Whether something is, or may be, aboard `robot` that nobody can put in one of its slots:
    /// remembered or claimed in none of them, as in a slot the model has no more, reported by the
    /// robot in a slot the model has not, or read by its sensor for the whole while each slot
    /// would be taken to be empty.
    fn has_one_in_no_slot(&self, robot: Uuid, claims: &[Claim]) -> bool {
        let deck = self.slots_of(robot).unwrap_or_default();
        let is_of_deck = |slot: &str| deck.iter().any(|named| named == slot);
        let mut remembered = self.slots_left.get(&robot).into_iter().flatten();
        let reads_empty =
            |slot: &String| self.judge_slot_alone(robot, slot, claims) == PayloadJudgement::Absent;
        self.laden.contains(&robot)
            || self.read_beside_slots.contains(&robot)
            || remembered.any(|(slot, left)| left.aboard && !is_of_deck(slot))
            || claims.iter().any(|claim| {
                claim.judgement != PayloadJudgement::Absent
                    && !claim.slot.as_deref().is_some_and(is_of_deck)
            })
            || self.reads(robot, None) == Some(true) && deck.iter().all(reads_empty)
    }

    /// Whether something is, or may be, aboard `robot` beside what the fleet knows to be in its
    /// slots: read there and accounted for by no work and no memory, or in no slot anyone can
    /// name. On a robot of one slot it is whatever is known or read to be aboard.
    pub(super) fn may_have_one_unaccounted_for(&self, robot: Uuid) -> bool {
        let Some(deck) = self.slots_of(robot) else {
            return self.known_or_read_laden(robot) || self.reads(robot, None) == Some(true);
        };
        let claims = self.claims(robot);
        self.reads_one_unaccounted_for(robot, deck, &claims)
            || self.has_one_in_no_slot(robot, &claims)
    }

    /// Whether `robot` reads a payload in a slot of its `deck` that neither its work nor the
    /// fleet's memory has there, or read one aboard last while they have none in any.
    fn reads_one_unaccounted_for(&self, robot: Uuid, deck: &[String], claims: &[Claim]) -> bool {
        let is_known =
            |slot: &String| self.judge_slot_alone(robot, slot, claims) == PayloadJudgement::Present;
        let reads_loaded = |slot: &&String| self.reads(robot, Some(slot)) == Some(true);
        !deck.iter().filter(reads_loaded).all(is_known)
            || self.last_read_loaded.contains(&robot) && !deck.iter().any(is_known)
    }

    /// The first slot of `robot` whose sensor reads otherwise than the fleet remembers, with
    /// whether it remembers a payload there. A slot that work uses is that work's to judge; one
    /// that reads loaded may hold a payload nobody has put in a slot.
    pub(super) fn slot_apart(&self, robot: Uuid) -> Option<(&str, bool)> {
        let deck = self.slots_of(robot)?;
        let left = self.slots_left.get(&robot);
        let remembers = |slot: &String| left.and_then(|l| l.get(slot)).is_some_and(|l| l.aboard);
        let is_apart = |slot: &&String| {
            let reads = self.reads(robot, Some(slot));
            reads.is_some_and(|aboard| aboard != remembers(slot))
        };
        let mut apart = deck.iter().filter(is_apart).peekable();
        apart.peek()?;
        let claims = self.claims(robot);
        let unnamed = self.laden.contains(&robot)
            || (claims.iter())
                .any(|claim| claim.slot.is_none() && claim.judgement != PayloadJudgement::Absent);
        let is_used = |slot: &String| claims.iter().any(|claim| claim.slot.as_ref() == Some(slot));
        let slot = apart.find(|slot| !is_used(slot) && (remembers(slot) || !unnamed))?;
        Some((slot, remembers(slot)))
    }

    /// Whether the payload the order of `mission` names is certain to be in no slot of `robot`:
    /// each holds one known to be another, or reads empty.
    pub(super) fn has_only_others(&self, mission: MissionId, robot: Uuid) -> bool {
        let order = self.orders.record_of_mission(mission);
        let named = order.and_then(|r| r.order().spec().payload_id.as_ref());
        let Some((deck, named)) = self.slots_of(robot).zip(named) else {
            return false;
        };
        let left = self.slots_left.get(&robot);
        let mut strays = left.into_iter().flatten();
        let unnamed = self.laden.contains(&robot) || self.aboard_ids.contains_key(&robot);
        let is_another = |slot: &String| {
            let left = left.and_then(|left| left.get(slot));
            match left.filter(|left| left.aboard) {
                Some(left) => left.payload_id.as_ref().is_some_and(|id| id != named),
                None => self.reads(robot, Some(slot)) == Some(false),
            }
        };
        !unnamed
            && !self.read_beside_slots.contains(&robot)
            && !strays.any(|(slot, left)| left.aboard && !deck.contains(slot))
            && deck.iter().all(is_another)
    }

    /// What the slots of each robot that works by slots hold ([`Self::deck_of`]).
    #[must_use]
    pub fn decks_shown(&self) -> HashMap<Uuid, Vec<SlotAboard>> {
        let robots = self.decks.keys();
        robots.map(|robot| (*robot, self.deck_of(*robot))).collect()
    }

    /// What each slot of `robot` holds, in the order of its model's deck; none for a robot of
    /// one slot.
    #[must_use]
    pub fn deck_of(&self, robot: Uuid) -> Vec<SlotAboard> {
        let Some(slots) = self.slots_of(robot) else {
            return Vec::new();
        };
        let claims = self.claims(robot);
        let left_in = |slot: &String| self.slots_left.get(&robot).and_then(|s| s.get(slot));
        let shown = |slot: &String| {
            let judgement = self.judge_slot(robot, slot, &claims);
            let present = PayloadJudgement::Present;
            let carried = claims
                .iter()
                .find(|claim| claim.slot.as_ref() == Some(slot) && claim.judgement == present);
            let left = left_in(slot).filter(|left| left.aboard);
            let (payload_type, payload_id) = match (carried, left) {
                (Some(claim), left) => (
                    self.payload_type_of(claim.mission)
                        .or_else(|| left.and_then(|left| left.payload_type.clone())),
                    self.payload_in_hand(claim.mission, robot),
                ),
                (None, Some(left)) if judgement == present => {
                    (left.payload_type.clone(), left.payload_id.clone())
                }
                (None, _) => (None, None),
            };
            SlotAboard {
                slot: slot.clone(),
                judgement,
                remembered: left.is_some(),
                reads: self.reads(robot, Some(slot)),
                payload_type,
                payload_id,
            }
        };
        slots.iter().map(shown).collect()
    }

    /// Takes back what the ledger holds of the robots' slots, and returns the robots it
    /// speaks for, each with whether it has a payload aboard one of them by it.
    ///
    /// What the fleet has learned since it started, of a slot or of the whole robot, stands
    /// over it. Returned too are the slots the ledger says are empty on a word that is
    /// overtaken by that: it would say so to the next run.
    pub(super) fn restore_slots(
        &mut self,
        rows: Vec<SlotPayloadRow>,
    ) -> (BTreeMap<Uuid, bool>, BTreeMap<Uuid, Vec<SlotMark>>) {
        let mut spoken_for: BTreeMap<Uuid, bool> = BTreeMap::new();
        let mut overtaken: BTreeMap<Uuid, Vec<SlotMark>> = BTreeMap::new();
        for row in rows {
            let robot = row.robot_id;
            *spoken_for.entry(robot).or_default() |= row.aboard;
            let since = self.learned_since.get(&robot).copied();
            let Some(slot) = row.slot else {
                let off = since >= Some(LearnedSince::UnnamedOff);
                if row.aboard && !off && !self.confirmed_empty.contains(&robot) {
                    self.laden.insert(robot);
                }
                if let Some(id) = row.payload_id.filter(|_| since.is_none()) {
                    self.aboard_ids.entry(robot).or_insert(id);
                }
                continue;
            };
            if since == Some(LearnedSince::SaidEmpty) {
                continue;
            }
            let slots = self.slots_left.entry(robot).or_default();
            let Entry::Vacant(unknown) = slots.entry(slot) else {
                continue;
            };
            let said_empty = !row.aboard && row.said;
            let left = SlotLeft {
                aboard: row.aboard,
                confirmed: said_empty && since.is_none(),
                payload_type: row.payload_type,
                payload_id: row.payload_id,
            };
            if said_empty && since.is_some() {
                let mark = SlotMark::of(unknown.key(), &left);
                overtaken.entry(robot).or_default().push(mark);
            }
            unknown.insert(left);
        }
        (spoken_for, overtaken)
    }

    /// [`DECK_MISMATCH_CODE`] for `input`'s robot if it works by slots and does not name those
    /// its model has.
    pub(super) fn deck_alarm(&self, input: &RobotInput) -> Option<Alarm> {
        let DeckFit::Apart { robot, model } = self.deck_fit(input) else {
            return None;
        };
        let listed = |slots: Vec<String>| {
            if slots.is_empty() {
                "-".to_owned()
            } else {
                slots.join(", ")
            }
        };
        let alarm = Alarm::new(
            DECK_MISMATCH_CODE,
            AlarmGrade::Warning,
            "the robot does not name the slots its model has by the roster — it is taken for a \
             robot of one slot and told none, so it may refuse every transfer; correct the \
             slots of the robot model or the robot's own model file",
            input.robot_id.to_string(),
            self.clock.sim_time_ms(),
        );
        let params = [("robot_only", listed(robot)), ("model_only", listed(model))];
        Some(
            alarm
                .with_recovery(AlarmRecovery::Auto)
                .with_params(alarm_params(params)),
        )
    }
}

#[cfg(test)]
mod tests;
