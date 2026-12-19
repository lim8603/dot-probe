//! Whether a robot can carry an order's payload: a slot of its model takes the
//! payload type and it bears the payload's weight. The fleet judges it when an
//! order comes in and before it gives a mission to a robot. See ADR-086.

use std::collections::{BTreeMap, BTreeSet, HashMap};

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
}

/// What a declared payload type says about itself.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DeclaredPayload {
    /// Its weight, kg; `None` = not recorded, and weight is not judged.
    pub weight_kg: Option<f64>,
    /// The longest it may stay exposed, seconds; `None` = no limit.
    pub max_exposure_secs: Option<u64>,
}

/// The payload facts the fleet judges by: what the serving solutions declare
/// and what each robot carries.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PayloadFacts {
    /// Declared payload types by name. `None` = no solution has sent its
    /// declaration, and payload types are not judged; an empty map = it
    /// declares none.
    pub declared: Option<BTreeMap<String, DeclaredPayload>>,
    /// Each robot's carrier facts, by serial.
    pub carriers: HashMap<String, Carrier>,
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

    /// Whether `payload` is judged when work goes to robots: a declared type.
    /// A type that left the declaration after the order came in is not judged,
    /// so its work still finds a robot rather than waiting for none.
    #[must_use]
    pub fn judged(&self, payload: &str) -> bool {
        self.declared
            .as_ref()
            .is_some_and(|declared| declared.contains_key(payload))
    }

    /// Whether the robot `serial` can carry `payload`: a slot takes it and the
    /// robot bears its weight. A payload not judged, a robot without a serial or
    /// one its roster does not describe is not judged, and carries it.
    #[must_use]
    pub fn carries(&self, serial: Option<&str>, payload: &str) -> bool {
        let Some(weight) = self
            .declared
            .as_ref()
            .and_then(|d| d.get(payload))
            .map(|d| d.weight_kg)
        else {
            return true;
        };
        let Some(carrier) = serial.and_then(|s| self.carriers.get(s)) else {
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

    fn facts() -> PayloadFacts {
        PayloadFacts {
            declared: Some(BTreeMap::from([
                ("roll".to_owned(), weighing(Some(800.0))),
                ("cart".to_owned(), weighing(Some(300.0))),
                ("loose".to_owned(), weighing(None)),
            ])),
            carriers: HashMap::from([
                (
                    "lift".to_owned(),
                    Carrier {
                        accepts: Some(BTreeSet::from(["roll".to_owned()])),
                        max_payload_kg: Some(1500.0),
                    },
                ),
                (
                    "small".to_owned(),
                    Carrier {
                        accepts: None,
                        max_payload_kg: Some(600.0),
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
        assert!(facts.carries(Some("lift"), "roll"));
        assert!(
            !facts.carries(Some("lift"), "cart"),
            "its slot takes rolls only"
        );
        assert!(
            facts.carries(Some("small"), "cart"),
            "any slot, light enough"
        );
        assert!(!facts.carries(Some("small"), "roll"), "800 kg over its 600");
        assert!(
            facts.carries(Some("small"), "loose"),
            "no weight, not judged"
        );
        assert!(facts.carries(Some("stranger"), "roll"), "not described");
        assert!(facts.carries(None, "roll"), "no serial");
    }

    /// Without a declaration nothing is judged; with one, an undeclared type
    /// is unknown at intake and not judged once work goes to robots.
    #[test]
    fn only_a_declaration_makes_payload_types_judged() {
        let none = PayloadFacts::default();
        assert!(!none.unknown("roll"));
        assert!(!none.judged("roll"));
        assert!(none.carries(Some("lift"), "cart"));

        let facts = facts();
        assert!(facts.unknown("drum"));
        assert!(!facts.judged("drum"));
        assert!(facts.carries(Some("lift"), "drum"));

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
}
