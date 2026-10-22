//! The drive settings a fleet hands each robot: its model's drive facts joined
//! with the payload types its solution declares. The robot works its limits
//! out of them with the motion kernel. See ADR-099.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use probe_fleet_interface::DriveSettings;
use probe_motion::drive_limits::{Axes, Declared, DriveLimitsError, LoadLimits, Tag};

/// A robot model's drive facts, as a roster declares them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModelDrive {
    /// The site's tuning of the model's empty profile.
    pub tuned: Axes<Option<f64>>,
    pub body_mass_kg: Option<f64>,
    pub max_payload_kg: Option<f64>,
    /// The payload names the model's deck accepts; `None` = any declared one.
    pub accepts: Option<BTreeSet<String>>,
    /// The model's own limits for a payload, by the payload's name.
    pub pairs: HashMap<String, Declared>,
}

impl ModelDrive {
    /// Refuses facts the kernel would refuse to drive by.
    ///
    /// # Errors
    /// The first number that is not a limit, mass or band, named where it sits.
    pub fn check(&self) -> Result<(), DriveLimitsError> {
        DriveSettings {
            tuned: self.tuned,
            body_mass_kg: self.body_mass_kg,
            max_payload_kg: self.max_payload_kg,
            loads: self
                .pairs
                .iter()
                .map(|(payload, pair)| LoadLimits {
                    payload: payload.clone(),
                    pair: pair.clone(),
                    ..LoadLimits::default()
                })
                .collect(),
        }
        .check()
    }
}

/// What a deck accepts from its slots, each as (enabled, the payload names it
/// accepts). A deck with no slots, or an enabled slot naming none, accepts any
/// declared payload; a disabled slot accepts nothing.
#[must_use]
pub fn accepted<'a>(
    slots: impl IntoIterator<Item = (bool, &'a [String])>,
) -> Option<BTreeSet<String>> {
    let mut any_slot = false;
    let mut names = BTreeSet::new();
    for (enabled, payloads) in slots {
        any_slot = true;
        if !enabled {
            continue;
        }
        if payloads.is_empty() {
            return None;
        }
        names.extend(payloads.iter().cloned());
    }
    any_slot.then_some(names)
}

/// One declared payload type, as robots drive by it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CatalogPayload {
    pub weight_kg: Option<f64>,
    pub pinned: Declared,
    pub tags: Vec<Tag>,
}

/// The payload types a solution declares, by name.
pub type Catalog = BTreeMap<String, CatalogPayload>;

/// Refuses a catalog the kernel would refuse to drive by.
///
/// # Errors
/// The first number that is not a limit, mass or band, named where it sits.
pub fn check_catalog(catalog: &Catalog) -> Result<(), DriveLimitsError> {
    DriveSettings {
        loads: loads(catalog, None, &HashMap::new()),
        ..DriveSettings::default()
    }
    .check()
}

/// What a robot of `model` drives by while its solution declares `catalog`:
/// every declared payload its deck accepts, sorted by name, with the model's
/// pair override for it. `None` when that sets nothing, so a robot with no
/// drive facts keeps the settings hash it had.
#[must_use]
pub fn settings_for(model: &ModelDrive, catalog: Option<&Catalog>) -> Option<DriveSettings> {
    let settings = DriveSettings {
        tuned: model.tuned,
        body_mass_kg: model.body_mass_kg,
        max_payload_kg: model.max_payload_kg,
        loads: catalog.map_or_else(Vec::new, |catalog| {
            loads(catalog, model.accepts.as_ref(), &model.pairs)
        }),
    };
    (settings != DriveSettings::default()).then_some(settings)
}

fn loads(
    catalog: &Catalog,
    accepts: Option<&BTreeSet<String>>,
    pairs: &HashMap<String, Declared>,
) -> Vec<LoadLimits> {
    catalog
        .iter()
        .filter(|(name, _)| accepts.is_none_or(|accepts| accepts.contains(*name)))
        .map(|(name, payload)| LoadLimits {
            payload: name.clone(),
            weight_kg: payload.weight_kg,
            pair: pairs.get(name).cloned().unwrap_or_default(),
            pinned: payload.pinned.clone(),
            tags: payload.tags.clone(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn speed(mps: f64) -> Declared {
        Declared {
            limits: Axes {
                speed_mps: Some(mps),
                ..Axes::default()
            },
            bands: Vec::new(),
        }
    }

    fn catalog() -> Catalog {
        let mut catalog = Catalog::new();
        catalog.insert(
            "tote".into(),
            CatalogPayload {
                weight_kg: Some(20.0),
                pinned: speed(1.0),
                tags: Vec::new(),
            },
        );
        catalog.insert(
            "drum".into(),
            CatalogPayload {
                weight_kg: None,
                pinned: Declared::default(),
                tags: vec![Tag {
                    name: "liquid".into(),
                    declared: speed(0.6),
                }],
            },
        );
        catalog
    }

    /// A slot that names payloads limits the deck to them; one naming none, or
    /// no slots at all, takes any declared payload; a switched-off slot takes
    /// nothing.
    #[test]
    fn a_deck_accepts_what_its_enabled_slots_name() {
        let tote = vec!["tote".to_owned()];
        let drum = vec!["drum".to_owned()];
        let none: Vec<String> = Vec::new();
        assert_eq!(accepted([]), None);
        assert_eq!(accepted([(true, none.as_slice())]), None);
        assert_eq!(
            accepted([(true, tote.as_slice()), (true, drum.as_slice())]),
            Some(BTreeSet::from(["drum".to_owned(), "tote".to_owned()]))
        );
        assert_eq!(
            accepted([(true, tote.as_slice()), (false, none.as_slice())]),
            Some(BTreeSet::from(["tote".to_owned()])),
            "a switched-off slot that would take anything takes nothing"
        );
        assert_eq!(accepted([(false, tote.as_slice())]), Some(BTreeSet::new()));
    }

    /// The robot gets the declared payloads its deck accepts, sorted by name,
    /// each with the model's own override for it.
    #[test]
    fn a_robot_gets_the_declared_payloads_its_deck_accepts() {
        let model = ModelDrive {
            body_mass_kg: Some(120.0),
            pairs: HashMap::from([
                ("tote".to_owned(), speed(0.9)),
                ("crate".to_owned(), speed(0.5)),
            ]),
            ..ModelDrive::default()
        };
        let settings = settings_for(&model, Some(&catalog())).expect("set");
        let names: Vec<&str> = settings.loads.iter().map(|l| l.payload.as_str()).collect();
        assert_eq!(names, ["drum", "tote"], "only declared payloads, by name");
        assert_eq!(settings.loads[1].pair, speed(0.9));
        assert_eq!(settings.loads[1].pinned, speed(1.0));
        assert_eq!(settings.loads[0].pair, Declared::default());
        assert_eq!(settings.loads[0].tags[0].name, "liquid");
        assert_eq!(settings.check(), Ok(()));

        let only_totes = ModelDrive {
            accepts: Some(BTreeSet::from(["tote".to_owned()])),
            ..model
        };
        let settings = settings_for(&only_totes, Some(&catalog())).expect("set");
        assert_eq!(settings.loads.len(), 1);
        assert_eq!(settings.loads[0].payload, "tote");
    }

    /// Nothing to drive by sets nothing, so the robot's settings hash stays
    /// what it was; a catalog alone is enough to set something.
    #[test]
    fn nothing_to_drive_by_sets_nothing() {
        assert_eq!(settings_for(&ModelDrive::default(), None), None);
        assert_eq!(
            settings_for(&ModelDrive::default(), Some(&Catalog::new())),
            None
        );
        assert!(settings_for(&ModelDrive::default(), Some(&catalog())).is_some());
    }

    /// Facts the kernel refuses are refused where they arrive, named.
    #[test]
    fn what_the_kernel_refuses_is_refused_on_arrival() {
        let mut model = ModelDrive::default();
        model.pairs.insert("tote".into(), speed(-1.0));
        assert!(model.check().unwrap_err().to_string().contains("tote"));

        let mut bad = catalog();
        bad.get_mut("drum").unwrap().weight_kg = Some(f64::NAN);
        assert!(
            check_catalog(&bad)
                .unwrap_err()
                .to_string()
                .contains("drum")
        );
        assert_eq!(check_catalog(&catalog()), Ok(()));
    }
}
