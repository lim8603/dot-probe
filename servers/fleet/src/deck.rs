//! The payload deck of a robot model as a roster declares it: where each slot sits on the
//! body and which faces its payload passes through. See ADR-115.

use std::collections::BTreeSet;

use probe_fleet_interface::handover::features::PAYLOAD_SLOTS;
use probe_fleet_interface::robot_settings::{DeckSlot, deck};
use probe_fleet_interface::{RobotAnnounce, SlotLoad};
use probe_world::BodyOffset;

/// One slot of a robot model's payload deck.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclaredSlot {
    /// Its id, as the robot model names it.
    pub id: String,
    /// `false` = the slot is there and cannot be used.
    pub enabled: bool,
    /// Where it sits on the body; `None` = not measured, read as the body's centre.
    pub body_offset: Option<BodyOffset>,
    /// The faces its payload passes through, from the heading, counter-clockwise, mrad.
    /// Empty = every transfer face of the model.
    pub transfer_mrad: Vec<i32>,
    /// The payload types it takes, by name. Empty = any declared one.
    pub accepts: Vec<String>,
}

/// The deck a robot of a model with `slots` is handed: none where no slot sets faces of its
/// own, nor for slots a robot would refuse.
#[must_use]
pub fn handed(slots: &[DeclaredSlot]) -> Vec<DeckSlot> {
    deck(named(slots)).unwrap_or_default()
}

fn named(slots: &[DeclaredSlot]) -> Vec<DeckSlot> {
    slots
        .iter()
        .map(|slot| DeckSlot {
            slot: slot.id.clone(),
            transfer_mrad: slot.transfer_mrad.clone(),
        })
        .collect()
}

/// How the slots a robot names fit the deck of its model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeckFit {
    /// The robot is one of one slot: it does not say that it works slots by name, there is
    /// no deck to hold its own against, or neither has a slot.
    OneSlot,
    /// The robot works by these slots, in the order of its model's deck.
    BySlot(Vec<String>),
    /// The robot names other slots than its model has. It is taken for one of one slot.
    Apart {
        /// What it names and its model has not.
        robot: Vec<String>,
        /// What its model has and it does not name.
        model: Vec<String>,
    },
}

/// Holds the slots `announce` names against those `declared`, the deck of the robot's model;
/// `None` = no roster describes the robot.
///
/// A slot switched off counts as any other. It takes no payload while it is off and may hold
/// one all the same, and a robot whose slots have names is told one with every transfer,
/// however many of them are on.
#[must_use]
pub fn fit(announce: Option<&RobotAnnounce>, declared: Option<&[DeclaredSlot]>) -> DeckFit {
    let announce = announce.filter(|announce| announce.carries(PAYLOAD_SLOTS));
    let Some((announce, declared)) = announce.zip(declared) else {
        return DeckFit::OneSlot;
    };
    let names: BTreeSet<&String> = announce.slots.iter().collect();
    let has: BTreeSet<&String> = declared.iter().map(|slot| &slot.id).collect();
    let less = |these: &BTreeSet<&String>, those: &BTreeSet<&String>| {
        these.difference(those).copied().cloned().collect()
    };
    if names != has {
        DeckFit::Apart {
            robot: less(&names, &has),
            model: less(&has, &names),
        }
    } else if has.is_empty() {
        DeckFit::OneSlot
    } else {
        DeckFit::BySlot(declared.iter().map(|slot| slot.id.clone()).collect())
    }
}

/// Whether a robot that `announce`s its slots has something aboard, by what `slots` read
/// and its reading of the whole, `load`: with either reading a payload it has, and it has
/// none only with every slot it names, one at least, and every slot it reports read empty.
/// A robot that does not work slots by name, or names and reports none, is taken at `load`.
#[must_use]
pub fn load_of_all(
    announce: Option<&RobotAnnounce>,
    load: Option<bool>,
    slots: &[SlotLoad],
) -> Option<bool> {
    let announce = announce.filter(|a| a.carries(PAYLOAD_SLOTS));
    let named = announce.map_or(&[][..], |announce| &announce.slots);
    if announce.is_none() || named.is_empty() && slots.is_empty() {
        return load;
    }
    if load == Some(true) || slots.iter().any(|slot| slot.load == Some(true)) {
        return Some(true);
    }
    let reported = |name: &String| slots.iter().any(|slot| slot.slot == *name);
    let empty = !named.is_empty()
        && named.iter().all(reported)
        && slots.iter().all(|slot| slot.load == Some(false));
    empty.then_some(false)
}

/// The slots a roster's entry carries, and why their faces are refused if they are: every
/// slot then goes by the model's own, and the rest of the roster stands.
#[cfg(feature = "serve")]
#[must_use]
pub fn declared_from_wire(
    slots: &[probe_proto::fleet::PayloadSlot],
) -> (
    Vec<DeclaredSlot>,
    Option<probe_fleet_interface::SettingRefused>,
) {
    let mut declared: Vec<DeclaredSlot> = slots
        .iter()
        .map(|slot| DeclaredSlot {
            id: slot.id.clone(),
            enabled: slot.enabled,
            body_offset: slot.body_offset.map(|at| BodyOffset {
                x_mm: at.x_mm,
                y_mm: at.y_mm,
                z_mm: at.z_mm,
            }),
            transfer_mrad: slot.transfer_mrad.clone(),
            accepts: slot.payloads.clone(),
        })
        .collect();
    // Slots that set no faces hand over nothing, so nothing in them is judged.
    if declared.iter().all(|slot| slot.transfer_mrad.is_empty()) {
        return (declared, None);
    }
    let refused = deck(named(&declared)).err();
    if refused.is_some() {
        for slot in &mut declared {
            slot.transfer_mrad.clear();
        }
    }
    (declared, refused)
}

#[cfg(all(test, feature = "serve"))]
mod tests {
    use super::*;
    use probe_proto::fleet::PayloadSlot;

    fn sent(id: &str, transfer_mrad: &[i32]) -> PayloadSlot {
        PayloadSlot {
            id: id.to_owned(),
            enabled: true,
            payloads: Vec::new(),
            body_offset: Some(probe_proto::fleet::BodyOffset {
                x_mm: -350,
                y_mm: 20,
                z_mm: 620,
            }),
            transfer_mrad: transfer_mrad.to_vec(),
        }
    }

    /// A slot's place and faces are kept as they were sent, and the deck is handed only
    /// where a slot sets faces of its own.
    #[test]
    fn a_rosters_slots_are_kept_and_handed_where_they_set_faces() {
        let (slots, refused) = declared_from_wire(&[sent("A1", &[1_571]), sent("A2", &[])]);
        assert_eq!(refused, None);
        assert_eq!(
            slots[0],
            DeclaredSlot {
                id: "A1".to_owned(),
                enabled: true,
                body_offset: Some(BodyOffset {
                    x_mm: -350,
                    y_mm: 20,
                    z_mm: 620,
                }),
                transfer_mrad: vec![1_571],
                accepts: Vec::new(),
            }
        );
        assert_eq!(handed(&slots), named(&slots));

        let bare = PayloadSlot {
            body_offset: None,
            ..sent("A1", &[])
        };
        let (slots, refused) = declared_from_wire(&[bare]);
        assert_eq!((slots[0].body_offset, refused), (None, None));
        assert_eq!(handed(&slots), []);
    }

    fn announce(features: &[&str], slots: &[&str]) -> RobotAnnounce {
        let read = serde_json::from_value(serde_json::json!({
            "robot_id": uuid::Uuid::nil(), "boot_id": "b1", "software_version": "1",
            "contract_version": 1, "model": "m", "capabilities": [], "announced_at_ms": 0,
            "software_features": features, "slots": slots,
        }));
        read.unwrap_or_else(|e| panic!("an announcement: {e}"))
    }

    /// A robot works by slots when it says so and names those its model has, on or off,
    /// however many. Other names leave it a robot of one, and say which; so does saying
    /// nothing, a robot no roster describes and a model of no slots.
    #[test]
    fn a_robot_works_by_the_slots_both_sides_name() {
        let mut off = sent("A2", &[]);
        off.enabled = false;
        let (two, _) = declared_from_wire(&[sent("A1", &[]), off]);
        let one = &two[..1];
        let named = |slots: &[&str]| announce(&[PAYLOAD_SLOTS], slots);
        let words = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
        let by = |ids| DeckFit::BySlot(words(ids));
        assert_eq!(
            fit(Some(&named(&["A2", "A1"])), Some(&two)),
            by(&["A1", "A2"])
        );
        assert_eq!(fit(Some(&named(&["A1"])), Some(one)), by(&["A1"]));
        let apart = DeckFit::Apart {
            robot: words(&["A3"]),
            model: words(&["A2"]),
        };
        assert_eq!(fit(Some(&named(&["A1", "A3"])), Some(&two)), apart);
        for (announce, declared) in [
            (None, Some(&two[..])),
            (Some(announce(&[], &["A1", "A2"])), Some(&two[..])),
            (Some(named(&["A1"])), None),
            (Some(named(&[])), Some(&[][..])),
        ] {
            assert_eq!(fit(announce.as_ref(), declared), DeckFit::OneSlot);
        }
    }

    /// One slot full makes the robot laden and every slot empty makes it empty; a slot that
    /// does not say leaves it unknown. A robot that does not work by slots is taken at its
    /// one word, and so is one that reports none of them.
    #[test]
    fn a_robot_reads_loaded_by_any_slot_and_empty_by_all() {
        let by_slot = announce(&[PAYLOAD_SLOTS], &["A1", "A2"]);
        let read = |one, two| [SlotLoad::new("A1", one), SlotLoad::new("A2", two)];
        for (slots, load) in [
            (read(Some(false), Some(true)), Some(true)),
            (read(None, Some(true)), Some(true)),
            (read(Some(false), Some(false)), Some(false)),
            (read(Some(false), None), None),
        ] {
            assert_eq!(
                load_of_all(Some(&by_slot), Some(false), &slots),
                load,
                "{slots:?}"
            );
            let of_one = announce(&[], &[]);
            assert_eq!(load_of_all(Some(&of_one), None, &slots), None);
        }
        let of_none = announce(&[PAYLOAD_SLOTS], &[]);
        assert_eq!(load_of_all(Some(&of_none), Some(false), &[]), Some(false));
    }

    /// A robot that names its slots and leaves one out, or reports one it does not name, is
    /// empty only with every slot of either known to be, and loaded where it says it is.
    #[test]
    fn a_robot_that_leaves_a_slot_out_is_not_read_empty() {
        for (names, slots) in [
            (&[][..], &[("A1", None)][..]),
            (&[], &[("A1", Some(false))]),
            (&["A1"], &[("A1", Some(false)), ("A2", None)]),
            (&["A1", "A2"], &[("A1", Some(false))]),
            (&["A1", "A2"], &[]),
        ] {
            let robot = announce(&[PAYLOAD_SLOTS], names);
            let slots: Vec<_> = slots.iter().map(|(s, l)| SlotLoad::new(*s, *l)).collect();
            for (load, all) in [(Some(true), Some(true)), (Some(false), None), (None, None)] {
                let read = load_of_all(Some(&robot), load, &slots);
                assert_eq!(read, all, "{names:?} {slots:?} {load:?}");
            }
        }
    }

    /// Faces no robot would take are left out and named, and the slots stay.
    #[test]
    fn faces_that_cannot_be_set_are_refused_and_the_slots_stay() {
        let (slots, refused) = declared_from_wire(&[sent("A1", &[1_571]), sent("A2", &[4_000])]);
        assert_eq!(refused.expect("refused").path, "deck");
        assert_eq!(slots.len(), 2);
        assert!(slots.iter().all(|slot| slot.transfer_mrad.is_empty()));
        assert!(slots[1].body_offset.is_some());
        assert_eq!(handed(&slots), []);
    }
}
