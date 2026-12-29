//! The payload deck: the slots a robot carries payloads in, each with a transfer
//! device and, where it has one, a load sensor of its own.

use probe_fleet_interface::types::LoadAboard;
use probe_robot::Load;
use probe_runtime::attachment_runtime::AttachmentEnds;
use probe_runtime::control_runtime::RuntimeMode;

/// One slot of a payload deck.
#[derive(Debug, Clone)]
pub struct DeckSlot {
    /// The slot's id in the robot model's payload deck; `None` on a robot that
    /// carries one payload and knows its slot by no name.
    pub name: Option<String>,
    /// The device that moves the payload in and out of the slot.
    pub ends: AttachmentEnds,
    /// The device has a load sensor.
    pub senses_load: bool,
}

impl DeckSlot {
    /// What the slot's own sensor makes of its load: unknown without one, or
    /// while it cannot tell.
    #[must_use]
    pub fn load(&self) -> Load {
        Load::sensed(self.senses_load, self.ends.snapshot().loaded)
    }
}

/// A named slot, as the robot is told of in a task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedSlot {
    /// The slot's id in the robot model's payload deck.
    pub name: String,
    /// Its device has a load sensor.
    pub senses_load: bool,
}

/// The slots of a robot, in the order its model names them; none on a robot with
/// no transfer device.
#[derive(Debug, Clone, Default)]
pub struct Deck {
    slots: Vec<DeckSlot>,
}

impl Deck {
    #[must_use]
    pub fn new(slots: Vec<DeckSlot>) -> Self {
        Self { slots }
    }

    /// Whether the robot has a transfer device at all.
    #[must_use]
    pub fn is_fitted(&self) -> bool {
        !self.slots.is_empty()
    }

    /// The slot a transfer names; that of a robot that knows it by no name for one that
    /// names none. `None` where the robot has no such slot, and for a transfer that names
    /// none on a robot of named slots: which of them is meant has to be said.
    #[must_use]
    pub fn slot(&self, name: Option<&str>) -> Option<&DeckSlot> {
        self.slots.iter().find(|slot| slot.name.as_deref() == name)
    }

    /// What the sensor of each slot reads, by the name a transfer gives it.
    pub fn loads(&self) -> impl Iterator<Item = (Option<&str>, Load)> {
        let slots = self.slots.iter();
        slots.map(|slot| (slot.name.as_deref(), slot.load()))
    }

    /// The slot whose transfer device moves now; `None` with all of them at rest.
    #[must_use]
    pub fn moving(&self) -> Option<&DeckSlot> {
        let mut slots = self.slots.iter();
        slots.find(|slot| slot.ends.mode() == RuntimeMode::Active)
    }

    /// Whether each named slot but `own` is known to hold what the fleet says it does in
    /// `told`: a payload that its sensor and the fleet's word do not agree on, or that
    /// neither knows of, may hang between the robot and the port it stands at. A slot with
    /// no sensor goes by the fleet's word.
    #[must_use]
    pub fn agrees_beside(&self, own: Option<&str>, told: &LoadAboard) -> bool {
        self.slots.iter().all(|slot| {
            let Some(name) = slot.name.as_deref().filter(|name| Some(*name) != own) else {
                return true;
            };
            match told.in_slot(name) {
                LoadAboard::Unknown | LoadAboard::PartlyKnown(_) => false,
                _ if !slot.senses_load => true,
                LoadAboard::Empty => slot.load() == Load::Absent,
                LoadAboard::Laden(_) => slot.load() == Load::Present,
            }
        })
    }

    /// The first named slot but `own` whose sensor reads otherwise than the fleet says in
    /// `told`: its payload may hang between the robot and the port it stands at, or people
    /// moved it. One of which the fleet does not know, or whose sensor cannot tell, is none.
    #[must_use]
    pub fn astray_beside(&self, own: Option<&str>, told: &LoadAboard) -> Option<&DeckSlot> {
        self.slots.iter().find(|slot| {
            let Some(name) = slot.name.as_deref().filter(|name| Some(*name) != own) else {
                return false;
            };
            match told.in_slot(name) {
                LoadAboard::Unknown | LoadAboard::PartlyKnown(_) => false,
                LoadAboard::Empty => slot.load() == Load::Present,
                LoadAboard::Laden(_) => slot.load() == Load::Absent,
            }
        })
    }

    /// Whether the sensor of a named slot reads a payload where the fleet says in `told`
    /// that there is none.
    #[must_use]
    pub fn carries_untold(&self, told: &LoadAboard) -> bool {
        self.slots.iter().any(|slot| {
            let empty = |name: &str| told.in_slot(name) == LoadAboard::Empty;
            slot.name.as_deref().is_some_and(empty) && slot.load() == Load::Present
        })
    }

    /// What the robot makes of its load as a whole: a payload in any slot is one
    /// aboard, and it carries none only where every slot is known to be empty.
    /// See ADR-114.
    #[must_use]
    pub fn load(&self) -> Load {
        let loads: Vec<Load> = self.slots.iter().map(DeckSlot::load).collect();
        if loads.contains(&Load::Present) {
            Load::Present
        } else if loads.is_empty() || loads.contains(&Load::Unknown) {
            Load::Unknown
        } else {
            Load::Absent
        }
    }

    /// Each named slot with what its own sensor reads; empty on a robot whose one
    /// slot has no name, where [`load`](Self::load) says all it senses.
    #[must_use]
    pub fn slot_loads(&self) -> Vec<(String, Load)> {
        let slots = self.slots.iter();
        slots
            .filter_map(|slot| Some((slot.name.clone()?, slot.load())))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use probe_runtime::attachment_runtime::{SharedRuntimeMode, SharedSnapshot};
    use probe_runtime::teleop_interlock::AttachmentSnapshot;

    use super::*;

    /// A slot whose device reads `loaded`.
    fn slot(name: Option<&str>, senses_load: bool, loaded: Option<bool>) -> DeckSlot {
        let snapshot = SharedSnapshot::default();
        snapshot.set(AttachmentSnapshot {
            loaded,
            ..AttachmentSnapshot::default()
        });
        DeckSlot {
            name: name.map(str::to_owned),
            ends: AttachmentEnds::detached(SharedRuntimeMode::default(), snapshot),
            senses_load,
        }
    }

    #[test]
    fn a_deck_carries_nothing_only_where_every_slot_is_known_to_be_empty() {
        use Load::{Absent, Present, Unknown};
        for (left, right, whole) in [
            (Some(false), Some(false), Absent),
            (Some(true), Some(false), Present),
            (Some(false), Some(true), Present),
            (Some(true), None, Present),
            (Some(false), None, Unknown),
            (None, None, Unknown),
        ] {
            let deck = Deck::new(vec![
                slot(Some("left"), true, left),
                slot(Some("right"), true, right),
            ]);
            assert_eq!(deck.load(), whole, "{left:?} {right:?}");
        }
        // A slot with no sensor is not known to be empty, whatever its device says.
        let deck = Deck::new(vec![
            slot(Some("left"), true, Some(false)),
            slot(Some("right"), false, Some(false)),
        ]);
        assert_eq!(deck.load(), Unknown);
        assert_eq!(Deck::default().load(), Unknown, "no transfer device");
    }

    /// What each slot beside a transfer's own reads must be what the fleet says of it.
    #[test]
    fn a_slot_agrees_with_the_fleet_only_where_both_know_the_same() {
        use probe_fleet_interface::types::AboardPayload;
        let tote = |slot: &str| AboardPayload::new(Some("tote".into()), Some(slot.into()));
        let laden = || LoadAboard::Laden(vec![tote("left")]);
        let unknown = || LoadAboard::of_slots(Vec::new(), vec!["left".into()]);
        for (senses, reads, told, agrees, untold) in [
            (true, Some(true), laden(), true, false),
            (true, Some(false), laden(), false, false),
            (true, None, laden(), false, false),
            (true, Some(false), LoadAboard::Empty, true, false),
            (true, Some(true), LoadAboard::Empty, false, true),
            (true, None, LoadAboard::Empty, false, false),
            (true, Some(false), unknown(), false, false),
            (true, Some(true), LoadAboard::Unknown, false, false),
            (false, None, laden(), true, false),
            (false, None, LoadAboard::Empty, true, false),
            (false, None, unknown(), false, false),
        ] {
            let deck = Deck::new(vec![
                slot(Some("left"), senses, reads),
                slot(Some("right"), true, None),
            ]);
            let case = format!("{senses} {reads:?} {told:?}");
            assert_eq!(deck.agrees_beside(Some("right"), &told), agrees, "{case}");
            assert_eq!(deck.carries_untold(&told), untold, "{case}");
            // Known on both sides, and not the same.
            let known = reads.is_some() && senses && told.in_slot("left") != LoadAboard::Unknown;
            let astray = deck.astray_beside(Some("right"), &told).is_some();
            assert_eq!(astray, known && !agrees, "{case}");
            assert!(deck.astray_beside(Some("left"), &told).is_none(), "{case}");
        }
        // One slot without a name is the transfer's own.
        let one = Deck::new(vec![slot(None, true, Some(true))]);
        assert!(one.agrees_beside(None, &LoadAboard::Empty));
        assert!(!one.carries_untold(&LoadAboard::Empty));
    }

    #[test]
    fn each_named_slot_says_what_its_own_sensor_reads() {
        let deck = Deck::new(vec![
            slot(Some("left"), true, Some(true)),
            slot(Some("right"), false, Some(true)),
        ]);
        let said = [("left", Load::Present), ("right", Load::Unknown)];
        assert_eq!(
            deck.slot_loads(),
            said.map(|(name, load)| (name.to_owned(), load))
        );
        assert!(deck.slot(None).is_none(), "which slot has to be said");
        let right = deck.slot(Some("right")).expect("a slot");
        assert!(!right.senses_load);
        assert!(deck.slot(Some("middle")).is_none(), "no slot of this robot");

        let one = Deck::new(vec![slot(None, true, Some(true))]);
        assert!(one.slot_loads().is_empty(), "the whole load says it");
        assert_eq!(one.load(), Load::Present);
        assert!(one.slot(None).is_some());
        assert!(one.slot(Some("left")).is_none(), "it has no name");
    }
}
