//! Which slot of a robot can do the work an order asks for. One slot takes the payload in and
//! puts it down again, so one must do for all of it: that some slot takes the payload and that
//! some slot faces the dock does not say that any does both. See ADR-115.

use super::{FleetCore, HANDOVER_STEPS, Mission, RobotInput, Task, TaskState, Uuid};
use crate::deck::DeclaredSlot;
use crate::dock_fit::{self, Dock};

/// What a mission asks of the one slot its payload goes through.
#[derive(Debug, Clone)]
pub(in crate::fleet_core) struct SlotAsk {
    /// The capability a robot with such a slot has, and the mission asks for.
    pub(in crate::fleet_core) capability: String,
    /// The payload type, where the order names one.
    pub(in crate::fleet_core) payload: Option<String>,
    /// The docks it is picked and dropped in.
    pub(in crate::fleet_core) docks: Vec<Dock>,
    /// Whether the payload is still to be taken in: one aboard is in its slot already, which
    /// lets it out though it is switched off.
    pub(in crate::fleet_core) takes_in: bool,
}

impl FleetCore {
    /// What `mission` has yet to ask of a slot; `None` where it hands nothing over, or no robot
    /// here works by slots and there is nothing to tell apart.
    pub(in crate::fleet_core) fn slot_ask_of(&self, mission: &Mission) -> Option<SlotAsk> {
        if self.decks.is_empty() {
            return None;
        }
        let world = self.world.as_ref()?;
        let is_left =
            |t: &&Task| t.state() == TaskState::Pending && HANDOVER_STEPS.contains(&t.task_type());
        let left: Vec<&Task> = mission.dag().tasks().iter().filter(is_left).collect();
        let takes_in = left.iter().any(|t| t.task_type() == "pick");
        let payload = self.payload_type_of(mission.id());
        let docks = left
            .iter()
            .filter_map(|t| t.target().and_then(|place| world.dock_at(place)));
        let mut docks: Vec<(&str, Dock)> = docks.collect();
        docks.sort_by_key(|(contact, _)| *contact);
        docks.dedup_by_key(|(contact, _)| *contact);
        if left.is_empty() || payload.is_none() && docks.is_empty() && !takes_in {
            return None;
        }
        let contacts: Vec<&str> = docks.iter().map(|(contact, _)| *contact).collect();
        Some(SlotAsk {
            capability: format!(
                "slot:{}:{}:{}",
                if takes_in { "in" } else { "out" },
                payload.as_deref().unwrap_or_default(),
                contacts.join(",")
            ),
            payload,
            docks: docks.into_iter().map(|(_, dock)| dock).collect(),
            takes_in,
        })
    }

    /// Whether one slot of `input`'s robot does for all of an ask: is switched on and takes
    /// `payload` where that is still to come aboard (`takes_in`), and works every one of
    /// `docks`. A robot of one slot is not judged by its slots.
    pub(in crate::fleet_core) fn has_a_slot_for(
        &self,
        input: &RobotInput,
        payload: Option<&str>,
        docks: &[Dock],
        takes_in: bool,
    ) -> bool {
        if self.slots_of(input.robot_id).is_none() {
            return true;
        }
        let takes = |slot: &DeclaredSlot| {
            let accepts = payload.is_none_or(|payload| self.payload_facts.takes_in(slot, payload));
            !takes_in || slot.enabled && accepts
        };
        let mut slots = self.declared_slots(input.robot_id).iter();
        slots.any(|slot| takes(slot) && Self::slot_works(input, slot, docks))
    }

    /// Whether the slot named `slot` of `input`'s robot, which has the payload, works every one
    /// of `docks`. One its model has no more is judged by the robot's own word as it is sent.
    pub(in crate::fleet_core) fn named_slot_works(
        &self,
        input: &RobotInput,
        slot: &str,
        docks: &[Dock],
    ) -> bool {
        let mut slots = self.declared_slots(input.robot_id).iter();
        let slot = slots.find(|declared| declared.id == slot);
        slot.is_none_or(|slot| Self::slot_works(input, slot, docks))
    }

    fn declared_slots(&self, robot: Uuid) -> &[DeclaredSlot] {
        self.payload_facts.deck(robot).unwrap_or_default()
    }

    /// Whether the payload of `slot` passes to the port in each of `docks`, through one of the
    /// faces set for the slot, or of the robot's own where none is, as the robot judges it. A
    /// robot that does not say how it drives is not judged.
    fn slot_works(input: &RobotInput, slot: &DeclaredSlot, docks: &[Dock]) -> bool {
        let announce = input.handover.announce.as_ref();
        let drive = announce.and_then(|announce| announce.drive.as_ref());
        drive.is_none_or(|drive| {
            let mut docks = docks.iter();
            docks.all(|dock| dock_fit::can_work_through(drive, dock, &slot.transfer_mrad))
        })
    }
}
