//! Whether a robot can carry an order's payload: a slot of its model takes the
//! payload type and it bears the payload's weight. The fleet judges it when an
//! order comes in and before it gives a mission to a robot. See ADR-086.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use probe_fleet_interface::ScanSource;
use probe_fleet_interface::policy::{LadenCancel, OnMismatch};
use uuid::Uuid;

/// The capability a mission carrying `payload` asks for, and a robot that can
/// carry it is given for the allocation. Never declared by a robot.
#[must_use]
pub fn capability(payload: &str) -> String {
    format!("payload:{payload}")
}

/// What a robot's model carries, as its roster declares it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Carrier {
    /// The payload types its slots take; `None` = any declared one.
    pub accepts: Option<BTreeSet<String>>,
    /// Its rated payload, kg; `None` = not recorded, and weight is not judged.
    pub max_payload_kg: Option<f64>,
    /// The slots of its payload deck; none = its model names no slots.
    pub slots: Vec<crate::deck::DeclaredSlot>,
}

/// What a declared payload type says about itself.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DeclaredPayload {
    /// Its weight, kg; `None` = not recorded, and weight is not judged.
    pub weight_kg: Option<f64>,
    /// The longest it may stay exposed, seconds; `None` = no limit.
    pub max_exposure_secs: Option<u64>,
    /// What becomes of the upstream's withdrawal while it is aboard; `None` = by the
    /// site's policy.
    pub on_cancel: Option<LadenCancel>,
    /// What its identifier is read from; `None` = it is not read: the type is not
    /// tracked by instance, or names no way to read it. See ADR-115.
    pub scan_by: Option<ScanSource>,
    /// What becomes of one read to be another than its order names; `None` = by the
    /// site's policy.
    pub on_mismatch: Option<OnMismatch>,
    /// Whether one nobody could read is carried on all the same.
    pub carry_unread: bool,
}

/// The payload facts the fleet judges by: what the serving solutions declare
/// and what each robot carries.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PayloadFacts {
    /// Declared payload types by name. `None` = no solution has sent its
    /// declaration, and payload types are not judged; an empty map = it
    /// declares none.
    pub declared: Option<BTreeMap<String, DeclaredPayload>>,
    /// Each robot's carrier facts, by robot id.
    pub carriers: HashMap<Uuid, Carrier>,
}

impl PayloadFacts {
    /// Whether payload types are judged and `payload` is not among the declared
    /// ones: an order naming it is refused.
    #[must_use]
    pub fn unknown(&self, payload: &str) -> bool {
        self.declared
            .as_ref()
            .is_some_and(|declared| !declared.contains_key(payload))
    }

    /// The longest `payload` may stay exposed, seconds. `None` for a type that
    /// sets no limit and for one not declared: only a declared type has a
    /// deadline.
    #[must_use]
    pub fn max_exposure_secs(&self, payload: &str) -> Option<u64> {
        self.declared.as_ref()?.get(payload)?.max_exposure_secs
    }

    /// What `payload` itself says becomes of the upstream's withdrawal while it is
    /// aboard. `None` for a type that leaves it to the site's policy and for one
    /// not declared.
    #[must_use]
    pub fn on_cancel(&self, payload: &str) -> Option<LadenCancel> {
        self.declared.as_ref()?.get(payload)?.on_cancel
    }

    /// What the identifier of a `payload` is read from; `None` for one that is not
    /// read and for one not declared.
    #[must_use]
    pub fn scan_by(&self, payload: &str) -> Option<ScanSource> {
        self.declared.as_ref()?.get(payload)?.scan_by
    }

    /// What `payload` itself says becomes of one read to be another than its order names.
    /// `None` for a type that leaves it to the site's policy and for one not declared.
    #[must_use]
    pub fn on_mismatch(&self, payload: &str) -> Option<OnMismatch> {
        self.declared.as_ref()?.get(payload)?.on_mismatch
    }

    /// Whether a `payload` nobody could read is carried on all the same.
    #[must_use]
    pub fn carries_unread(&self, payload: &str) -> bool {
        let declared = self.declared.as_ref().and_then(|all| all.get(payload));
        declared.is_some_and(|payload| payload.carry_unread)
    }

    /// The payload deck of `robot`'s model; `None` for a robot no roster describes.
    #[must_use]
    pub fn deck(&self, robot: Uuid) -> Option<&[crate::deck::DeclaredSlot]> {
        let carrier = self.carriers.get(&robot)?;
        Some(&carrier.slots)
    }

    /// Whether `slot` takes `payload` in. A payload not declared is not judged, as in
    /// [`carries`](Self::carries).
    #[must_use]
    pub fn takes_in(&self, slot: &crate::deck::DeclaredSlot, payload: &str) -> bool {
        let declared = self.declared.as_ref();
        slot.accepts.is_empty()
            || slot.accepts.iter().any(|name| name == payload)
            || !declared.is_some_and(|declared| declared.contains_key(payload))
    }

    /// Whether `robot` can carry `payload`: a slot takes it and the robot bears
    /// its weight. A robot no roster describes is not judged, and carries it. Nor
    /// is a payload not declared: one that left the declaration after its order
    /// came in still finds a robot rather than waiting for none.
    #[must_use]
    pub fn carries(&self, robot: Uuid, payload: &str) -> bool {
        let Some(weight) = self
            .declared
            .as_ref()
            .and_then(|d| d.get(payload))
            .map(|d| d.weight_kg)
        else {
            return true;
        };
        let Some(carrier) = self.carriers.get(&robot) else {
            return true;
        };
        let takes = carrier
            .accepts
            .as_ref()
            .is_none_or(|names| names.contains(payload));
        let bears = match (weight, carrier.max_payload_kg) {
            (Some(weight), Some(rated)) => weight <= rated,
            _ => true,
        };
        takes && bears
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn weighing(weight_kg: Option<f64>) -> DeclaredPayload {
        DeclaredPayload {
            weight_kg,
            ..DeclaredPayload::default()
        }
    }

    const LIFT: Uuid = Uuid::from_u128(1);
    const SMALL: Uuid = Uuid::from_u128(2);
    const STRANGER: Uuid = Uuid::from_u128(3);

    fn facts() -> PayloadFacts {
        PayloadFacts {
            declared: Some(BTreeMap::from([
                ("roll".to_owned(), weighing(Some(800.0))),
                ("cart".to_owned(), weighing(Some(300.0))),
                ("loose".to_owned(), weighing(None)),
            ])),
            carriers: HashMap::from([
                (
                    LIFT,
                    Carrier {
                        accepts: Some(BTreeSet::from(["roll".to_owned()])),
                        max_payload_kg: Some(1500.0),
                        slots: Vec::new(),
                    },
                ),
                (
                    SMALL,
                    Carrier {
                        accepts: None,
                        max_payload_kg: Some(600.0),
                        slots: Vec::new(),
                    },
                ),
            ]),
        }
    }

    /// A robot carries what a slot takes and it bears; another robot's
    /// payload, or one too heavy for it, it does not.
    #[test]
    fn a_robot_carries_what_its_slot_takes_and_it_bears() {
        let facts = facts();
        assert!(facts.carries(LIFT, "roll"));
        assert!(!facts.carries(LIFT, "cart"), "its slot takes rolls only");
        assert!(facts.carries(SMALL, "cart"), "any slot, light enough");
        assert!(!facts.carries(SMALL, "roll"), "800 kg over its 600");
        assert!(facts.carries(SMALL, "loose"), "no weight, not judged");
        assert!(facts.carries(STRANGER, "roll"), "not described");
    }

    /// Without a declaration nothing is judged; with one, an undeclared type
    /// is unknown at intake and not judged once work goes to robots.
    #[test]
    fn only_a_declaration_makes_payload_types_judged() {
        let none = PayloadFacts::default();
        assert!(!none.unknown("roll"));
        assert!(none.carries(LIFT, "cart"));

        let facts = facts();
        assert!(facts.unknown("drum"));
        assert!(facts.carries(LIFT, "drum"));

        let declares_none = PayloadFacts {
            declared: Some(BTreeMap::new()),
            ..PayloadFacts::default()
        };
        assert!(declares_none.unknown("roll"));
    }

    /// A declared type's exposure limit reads back; one without a limit and one
    /// not declared have none, and nothing declared means nothing is stamped.
    #[test]
    fn only_a_declared_type_has_an_exposure_limit() {
        let mut facts = facts();
        facts.declared.as_mut().unwrap().insert(
            "wafer".to_owned(),
            DeclaredPayload {
                max_exposure_secs: Some(300),
                ..DeclaredPayload::default()
            },
        );
        assert_eq!(facts.max_exposure_secs("wafer"), Some(300));
        assert_eq!(facts.max_exposure_secs("roll"), None, "declared, no limit");
        assert_eq!(facts.max_exposure_secs("drum"), None, "not declared");
        assert_eq!(PayloadFacts::default().max_exposure_secs("wafer"), None);
    }

    /// What a declared type says of a withdrawal reads back; one that says nothing
    /// and one not declared leave it to the site.
    #[test]
    fn only_a_declared_type_says_what_becomes_of_a_withdrawal() {
        let mut facts = facts();
        facts.declared.as_mut().unwrap().insert(
            "wafer".to_owned(),
            DeclaredPayload {
                on_cancel: Some(LadenCancel::RefuseWait),
                ..DeclaredPayload::default()
            },
        );
        assert_eq!(facts.on_cancel("wafer"), Some(LadenCancel::RefuseWait));
        assert_eq!(facts.on_cancel("roll"), None, "declared, says nothing");
        assert_eq!(facts.on_cancel("drum"), None, "not declared");
        assert_eq!(PayloadFacts::default().on_cancel("wafer"), None);
    }

    /// So with what it says of a wrong payload, and of one nobody could read: where it
    /// says nothing, that is not carried on.
    #[test]
    fn only_a_declared_type_says_what_becomes_of_a_wrong_or_an_unread_payload() {
        let mut facts = facts();
        facts.declared.as_mut().unwrap().insert(
            "wafer".to_owned(),
            DeclaredPayload {
                on_mismatch: Some(OnMismatch::PutAway),
                carry_unread: true,
                ..DeclaredPayload::default()
            },
        );
        for (payload, on_mismatch, unread) in [
            ("wafer", Some(OnMismatch::PutAway), true),
            ("roll", None, false),
            ("drum", None, false),
        ] {
            assert_eq!(facts.on_mismatch(payload), on_mismatch, "{payload}");
            assert_eq!(facts.carries_unread(payload), unread, "{payload}");
        }
        assert!(!PayloadFacts::default().carries_unread("wafer"));
    }
}
