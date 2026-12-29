//! The payloads of a robot whose slots have names, slot by slot: what each slot's sensor
//! reads, what work now over left in it, and what the fleet makes of the two with the work
//! under way.
//!
//! A robot of one slot has none of it. Its payload is what
//! [`laden`](FleetCore::laden), [`confirmed_empty`](FleetCore::confirmed_empty) and
//! [`aboard_ids`](FleetCore::aboard_ids) say, which for a robot of several say only what
//! nobody can put in a slot. See ADR-115.

use std::collections::BTreeMap;

use super::payload_moves::steps;
use super::{
    Alarm, AlarmGrade, AlarmRecovery, DECK_MISMATCH_CODE, FleetCore, Mission, MissionId,
    PayloadJudgement, PayloadMark, RobotInput, Uuid, alarm_params,
};
use crate::deck::{DeckFit, fit};
use crate::payload_hold::HANDOVER_STEPS;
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

/// What a mission says of the slot its payload goes through.
struct Claim<'a> {
    mission: MissionId,
    /// `None` = the robot was told no slot.
    slot: Option<&'a str>,
    judgement: PayloadJudgement,
    /// The payload is off, and the equipment confirmed it.
    confirmed: bool,
}

impl FleetCore {
    /// Reads which robots work by slots and what those slots' sensors read. Of a silent
    /// robot no reading counts, as in [`loads_read`](Self::loads_read).
    pub(super) fn read_decks(&mut self, inputs: &[RobotInput]) {
        self.decks.clear();
        self.slots_read.clear();
        for input in inputs {
            let DeckFit::BySlot(slots) = self.deck_fit(input) else {
                continue;
            };
            let read = input.reported_slot_loads.iter().filter(|_| !input.silent);
            let read = read.filter(|read| slots.contains(&read.slot));
            let read = read.filter_map(|read| Some((read.slot.clone(), read.load?)));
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

    /// Whether `robot` works by slots or has payloads remembered by slot, as one that has
    /// yet to announce itself after a restart.
    fn is_kept_by_slot(&self, robot: Uuid) -> bool {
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
    /// slots only where every slot is.
    pub(super) fn is_known_empty(&self, robot: Uuid) -> bool {
        if let Some(slots) = self.slots_of(robot) {
            let claims = self.claims(robot);
            let judge = |slot: &String| self.judge_slot(robot, slot, &claims);
            return slots
                .iter()
                .all(|slot| judge(slot) == PayloadJudgement::Absent);
        }
        self.confirmed_empty.contains(&robot) && !self.slots_left.contains_key(&robot)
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

    /// The slot the payload of `mission` is in or goes through: that of the last pick or
    /// drop that went out. `None` where it was told none, or none went out.
    pub(super) fn slot_in_hand(&self, mission: MissionId) -> Option<&str> {
        let mission = self.missions.of_id(mission)?;
        let mut sent = steps(mission)
            .rev()
            .filter(|t| HANDOVER_STEPS.contains(&t.task_type()))
            .filter(|t| t.went_out() || self.answer_due(t));
        sent.find_map(|t| t.slot())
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
    /// it remembers none, nobody has said in which slot it is.
    pub(super) fn remember_said(&mut self, robot: Uuid, aboard: bool) -> Vec<SlotMark> {
        if !self.is_kept_by_slot(robot) {
            self.remember_payload(robot, aboard, None, true);
            return Vec::new();
        }
        if !aboard {
            self.remember_payload(robot, false, None, false);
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
            self.remember_payload(robot, true, None, true);
        }
        let slots = self.slots_left.get(&robot).into_iter().flatten();
        let mut marks: Vec<SlotMark> = slots.map(|(slot, left)| SlotMark::of(slot, left)).collect();
        // The person's word stands for the slots it was said of, and for no other: read back,
        // a slot this says to be empty is one a person said so of.
        marks.retain(|mark| mark.aboard == aboard);
        marks.extend(self.unnamed_mark(robot));
        marks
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

    /// What the work `robot` has and may have begun says of its slots.
    fn claims(&self, robot: Uuid) -> Vec<Claim<'_>> {
        let its = |m: &&Mission| self.is_for(m, robot) && !self.nothing_sent(m);
        let missions = self.missions.iter().filter(its);
        missions
            .map(|mission| {
                let id = mission.id();
                let slot = self.slot_in_hand(id);
                let judgement = self.held.get(&id).map_or_else(
                    || crate::payload_hold::judge(mission, robot, &self.failed_unstarted).judgement,
                    |hold| hold.judgement,
                );
                let put_down = self.last_handover_step(id).filter(|step| {
                    step.task_type() == "drop" && step.is_signalled() && step.slot() == slot
                });
                Claim {
                    mission: id,
                    slot,
                    judgement,
                    confirmed: judgement == PayloadJudgement::Absent && put_down.is_some(),
                }
            })
            .collect()
    }

    /// Whether a payload is in `slot` of `robot`, by its work's `claims`, by what work now
    /// over left there and by the slot's sensor.
    ///
    /// Work under way speaks for the slot it uses before what was left there. A slot nothing
    /// is known to be in is empty where its sensor says so or there is evidence of it; one
    /// without a sensor is not known. Neither is one whose sensor reads what the fleet knows
    /// nothing of, nor any that is not known to be laden while a payload is aboard that
    /// nobody can put in one of them, as in a slot the model has no more. See ADR-099.
    fn judge_slot(&self, robot: Uuid, slot: &str, claims: &[Claim<'_>]) -> PayloadJudgement {
        let its = || claims.iter().filter(|claim| claim.slot == Some(slot));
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
        let deck = self.slots_of(robot).unwrap_or_default();
        let is_of_deck = |slot: &str| deck.iter().any(|named| named == slot);
        let mut remembered = self.slots_left.get(&robot).into_iter().flatten();
        let somewhere = self.laden.contains(&robot)
            || remembered.any(|(slot, left)| left.aboard && !is_of_deck(slot))
            || claims.iter().any(|claim| {
                claim.judgement != PayloadJudgement::Absent && !claim.slot.is_some_and(is_of_deck)
            });
        let confirmed =
            left.is_some_and(|left| left.confirmed) || its().any(|claim| claim.confirmed);
        let empty = match self.reads(robot, Some(slot)) {
            Some(aboard) => !aboard,
            None => confirmed,
        };
        if empty && !somewhere {
            PayloadJudgement::Absent
        } else {
            PayloadJudgement::Unknown
        }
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
                .find(|claim| claim.slot == Some(slot.as_str()) && claim.judgement == present);
            let left = left_in(slot).filter(|left| left.aboard);
            let (payload_type, payload_id) = match (carried, left) {
                (Some(claim), _) => (
                    self.payload_type_of(claim.mission),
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
    /// What the fleet has learned of a slot since it started stands over it.
    pub(super) fn restore_slots(&mut self, rows: Vec<SlotPayloadRow>) -> BTreeMap<Uuid, bool> {
        let mut spoken_for: BTreeMap<Uuid, bool> = BTreeMap::new();
        for row in rows {
            let robot = row.robot_id;
            *spoken_for.entry(robot).or_default() |= row.aboard;
            let Some(slot) = row.slot else {
                if row.aboard && !self.confirmed_empty.contains(&robot) {
                    self.laden.insert(robot);
                }
                if let Some(id) = row.payload_id {
                    self.aboard_ids.entry(robot).or_insert(id);
                }
                continue;
            };
            let slots = self.slots_left.entry(robot).or_default();
            slots.entry(slot).or_insert(SlotLeft {
                aboard: row.aboard,
                confirmed: !row.aboard && row.said,
                payload_type: row.payload_type,
                payload_id: row.payload_id,
            });
        }
        spoken_for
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
