//! What a robot that works by slots is told it carries as it is sent out: each payload with the
//! slot it is in, and the slots nobody can tell of. It drives by the weight of all of it, so a
//! payload left out would have it drive as with a lighter load. See ADR-099 and ADR-115.

use probe_fleet_interface::{AboardPayload, LoadAboard};

use super::{Claim, FleetCore, LeftIn, PayloadJudgement, Uuid};

impl FleetCore {
    /// What the fleet knows to be aboard `robot`, which works by slots, as it is sent out now.
    ///
    /// Of the payload of work the robot has begun that work says ([`Self::aboard_by`]), a
    /// person's word on it before anything else. Every other slot is judged by its memory and
    /// its sensor.
    pub(in crate::fleet_core) fn load_by_slot(&self, robot: Uuid) -> LoadAboard {
        let deck = self.slots_of(robot).unwrap_or_default();
        let claims = self.claims_as_sent_out(robot);
        let (mut payloads, mut unknown) = (Vec::new(), Vec::new());
        for slot in deck {
            match self.judge_slot_alone(robot, slot, &claims) {
                PayloadJudgement::Present => {
                    let payload = self.type_in(robot, slot, &claims);
                    payloads.push(AboardPayload::new(payload, Some(slot.clone())));
                }
                PayloadJudgement::Unknown => unknown.push(slot.clone()),
                PayloadJudgement::Absent => {}
            }
        }
        let in_no_slot = |claim: &&Claim| {
            let named = claim.slot.as_ref();
            !named.is_some_and(|slot| deck.contains(slot))
        };
        // Whether the payload the fleet remembers in no slot is among those told of.
        let mut is_told = false;
        for claim in claims.iter().filter(in_no_slot) {
            match claim.judgement {
                PayloadJudgement::Present => {
                    let payload = self.payload_type_of(claim.mission);
                    payloads.push(AboardPayload::new(payload, None));
                    is_told |= self.in_hand(claim.mission, robot).left == LeftIn::Unnamed;
                }
                // It may be in any of them.
                PayloadJudgement::Unknown => unknown.push(String::new()),
                PayloadJudgement::Absent => {}
            }
        }
        if !is_told && self.has_one_in_no_slot(robot, &claims) {
            payloads.push(AboardPayload::new(None, None));
        }
        LoadAboard::of_slots(payloads, unknown)
    }

    /// The [`Self::claims`] on `robot` by what their work says of the payload as the robot is
    /// sent out: before a drop goes out its payload is aboard, which the step to come leaves
    /// open otherwise.
    fn claims_as_sent_out(&self, robot: Uuid) -> Vec<Claim> {
        let mut claims = self.claims(robot);
        for claim in &mut claims {
            match self.aboard_by(claim.mission, robot) {
                Some(PayloadJudgement::Absent) => {
                    claim.judgement = PayloadJudgement::Absent;
                    claim.confirmed = true;
                }
                // Put down with nothing to confirm it: the sensor of the slot may.
                Some(PayloadJudgement::Unknown) if claim.judgement == PayloadJudgement::Absent => {}
                Some(said) => claim.judgement = said,
                None => {}
            }
        }
        claims
    }

    /// The type of the payload in `slot` of `robot`, by the work that has it there or by what
    /// work now over left.
    fn type_in(&self, robot: Uuid, slot: &str, claims: &[Claim]) -> Option<String> {
        let mut its = claims.iter().filter(|claim| {
            claim.slot.as_deref() == Some(slot) && claim.judgement == PayloadJudgement::Present
        });
        let left = || {
            let left = self.slots_left.get(&robot)?.get(slot)?;
            left.payload_type.clone().filter(|_| left.aboard)
        };
        its.find_map(|claim| self.payload_type_of(claim.mission))
            .or_else(left)
    }
}
