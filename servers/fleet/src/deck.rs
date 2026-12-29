//! The payload deck of a robot model as a roster declares it: where each slot sits on the
//! body and which faces its payload passes through. See ADR-115.

use probe_fleet_interface::robot_settings::{DeckSlot, deck};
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
