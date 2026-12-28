//! The pack's catalogue: the archetypes a seed is laid out from, the site
//! types, and the test elements a spec may place.
//!
//! | File | Records |
//! |---|---|
//! | `robots.toml` | robot archetypes, one size class each |
//! | `equipment.toml` | equipment archetypes, by industry and process area |
//! | `site_types.toml` | layout grammars a site follows |
//! | `test_elements.toml` | placements that exercise a product function |
//!
//! An archetype's values rest on pack records as a spec's do, and the ones the
//! promotion gate's geometry reads (outline, turning radius) take the geometry
//! rule. A test element says whether a site shows it, it follows from the
//! layout's structure, or it is put in on purpose; one that sites show names
//! the records that say so. See ADR-100 D4 · D9.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::knowledge::{KnowledgePack, PackIssue, SizeClass, is_snake_case, issue};
use super::spec::{Valued, check_valued};

/// Value names a robot archetype carries, as the generator reads them.
pub const ROBOT_REQUIRED: [&str; 2] = ["length", "width"];
/// Robot values the promotion gate's geometry depends on.
pub const ROBOT_GEOMETRY: [&str; 3] = ["length", "width", "turning_radius"];
/// Value names an equipment archetype carries.
pub const EQUIPMENT_REQUIRED: [&str; 2] = ["width", "depth"];
/// Equipment values the promotion gate's geometry depends on.
pub const EQUIPMENT_GEOMETRY: [&str; 2] = ["width", "depth"];

/// A robot archetype: one body and payload kind within a size class.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RobotArchetype {
    pub id: String,
    /// Two capitals: the model's part of a robot's serial (`RL-001`). A seed's
    /// robots are the site's physical robots, shared by every seed that runs
    /// the model, so the serial carries no seed and no fleet size.
    pub code: String,
    pub name: String,
    /// The name a seed gives the models it puts into the product. English, as
    /// the product stores the names it seeds; `name` is the pack's own word.
    /// See ADR-076.
    pub label: String,
    pub size_class: SizeClass,
    pub statement: String,
    /// Industries it serves; empty = any.
    #[serde(default)]
    pub industry: Vec<String>,
    /// Lengths in m, masses in kg; at least [`ROBOT_REQUIRED`].
    pub values: BTreeMap<String, Valued>,
}

/// An equipment archetype: the outline and ports a kind of equipment brings.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EquipmentArchetype {
    pub id: String,
    /// Three capitals or digits: the kind's part of a unit's tag (`EL-CTR-01`).
    pub code: String,
    pub name: String,
    /// The name a seed gives the units it puts into the product, in English
    /// like [`RobotArchetype::label`].
    pub label: String,
    pub statement: String,
    pub industry: Vec<String>,
    /// Process areas it stands in; one standing between two joins them.
    #[serde(default)]
    pub process_area: Vec<String>,
    /// Lengths in m; at least [`EQUIPMENT_REQUIRED`].
    pub values: BTreeMap<String, Valued>,
}

/// A layout grammar sites follow (a long strip of serial steps, a loop with
/// dead-end branches).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteType {
    pub id: String,
    pub name: String,
    pub statement: String,
    /// Records that show sites laid out this way.
    #[serde(default)]
    pub grounds: Vec<String>,
    /// Test elements it typically brings.
    #[serde(default)]
    pub test_elements: Vec<String>,
}

/// Why a test element is in a seed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Standing {
    /// Sites show it; `grounds` names the records.
    SiteFact,
    /// It follows from the layout's structure.
    Structural,
    /// Put in on purpose, to exercise a product function.
    Intent,
}

/// A kind of test element a spec may place.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestElementKind {
    pub id: String,
    pub name: String,
    pub statement: String,
    pub standing: Standing,
    #[serde(default)]
    pub grounds: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RobotsFile {
    #[serde(default)]
    pub robot: Vec<RobotArchetype>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct EquipmentFile {
    #[serde(default)]
    pub equipment: Vec<EquipmentArchetype>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SiteTypesFile {
    #[serde(default)]
    pub site_type: Vec<SiteType>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TestElementsFile {
    #[serde(default)]
    pub test_element: Vec<TestElementKind>,
}

/// Checks the catalogue against the rest of the pack.
pub(crate) fn check_catalogue(pack: &KnowledgePack, issues: &mut Vec<PackIssue>) {
    let mut robot_codes: BTreeMap<&str, &str> = BTreeMap::new();
    for robot in pack.robots.values() {
        let at = format!("robot {}", robot.id);
        if !is_tag_code(&robot.code, 2) {
            issues.push(issue(&at, "`code` is not two capitals or digits"));
        }
        if let Some(other) = robot_codes.insert(&robot.code, &robot.id) {
            issues.push(issue(
                &at,
                format!("code `{}` is `{other}`'s too", robot.code),
            ));
        }
        check_head(&at, &robot.id, &robot.name, &robot.statement, issues);
        check_label(&at, &robot.label, issues);
        check_industries(&at, &robot.industry, pack, issues);
        check_values(
            &at,
            &robot.values,
            &ROBOT_REQUIRED,
            &ROBOT_GEOMETRY,
            pack,
            issues,
        );
    }
    let mut codes: BTreeMap<&str, &str> = BTreeMap::new();
    for equipment in pack.equipment.values() {
        let at = format!("equipment {}", equipment.id);
        if !is_tag_code(&equipment.code, 3) {
            issues.push(issue(&at, "`code` is not three capitals or digits"));
        }
        if let Some(other) = codes.insert(&equipment.code, &equipment.id) {
            issues.push(issue(
                &at,
                format!("code `{}` is `{other}`'s too", equipment.code),
            ));
        }
        check_head(
            &at,
            &equipment.id,
            &equipment.name,
            &equipment.statement,
            issues,
        );
        check_label(&at, &equipment.label, issues);
        if equipment.industry.is_empty() {
            issues.push(issue(
                &at,
                "`industry` names none; equipment belongs to an industry",
            ));
        }
        check_industries(&at, &equipment.industry, pack, issues);
        check_process_areas(&at, equipment, pack, issues);
        check_values(
            &at,
            &equipment.values,
            &EQUIPMENT_REQUIRED,
            &EQUIPMENT_GEOMETRY,
            pack,
            issues,
        );
    }
    for site_type in pack.site_types.values() {
        let at = format!("site type {}", site_type.id);
        check_head(
            &at,
            &site_type.id,
            &site_type.name,
            &site_type.statement,
            issues,
        );
        check_grounds(&at, &site_type.grounds, pack, issues);
        for id in &site_type.test_elements {
            if !pack.test_elements.contains_key(id) {
                issues.push(issue(
                    &at,
                    format!("test element `{id}` is not in the catalogue"),
                ));
            }
        }
    }
    for element in pack.test_elements.values() {
        let at = format!("test element {}", element.id);
        check_head(&at, &element.id, &element.name, &element.statement, issues);
        check_grounds(&at, &element.grounds, pack, issues);
        if element.standing == Standing::SiteFact && element.grounds.is_empty() {
            issues.push(issue(
                &at,
                "a site fact names the records that show it in `grounds`",
            ));
        }
    }
}

/// Each process area an equipment archetype stands in is in the vocabulary,
/// under one of its industries.
fn check_process_areas(
    at: &str,
    equipment: &EquipmentArchetype,
    pack: &KnowledgePack,
    issues: &mut Vec<PackIssue>,
) {
    for id in &equipment.process_area {
        match pack.process_areas.get(id) {
            None => issues.push(issue(
                at,
                format!("process area `{id}` is not in the vocabulary"),
            )),
            // With no industry named, that defect is reported once by the caller.
            Some(area)
                if !equipment.industry.is_empty()
                    && !equipment.industry.contains(&area.industry) =>
            {
                issues.push(issue(
                    at,
                    format!(
                        "process area `{id}` belongs to `{}`, not a listed industry",
                        area.industry
                    ),
                ));
            }
            Some(_) => {}
        }
    }
}

/// Whether `code` is `len` ASCII capitals or digits, starting with a capital.
pub(crate) fn is_tag_code(code: &str, len: usize) -> bool {
    code.len() == len
        && code.bytes().next().is_some_and(|b| b.is_ascii_uppercase())
        && code
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

fn check_head(at: &str, id: &str, name: &str, statement: &str, issues: &mut Vec<PackIssue>) {
    if !is_snake_case(id) {
        issues.push(issue(at, "the id is not snake_case ASCII"));
    }
    for (field, value) in [("name", name), ("statement", statement)] {
        if value.trim().is_empty() {
            issues.push(issue(at, format!("`{field}` is empty")));
        }
    }
}

/// A label goes into the product as a name, so it is printable ASCII.
fn check_label(at: &str, label: &str, issues: &mut Vec<PackIssue>) {
    if label.trim().is_empty() {
        issues.push(issue(at, "`label` is empty"));
    } else if !label.bytes().all(|b| b.is_ascii_graphic() || b == b' ') {
        issues.push(issue(at, "`label` is not printable ASCII"));
    }
}

fn check_industries(
    at: &str,
    industries: &[String],
    pack: &KnowledgePack,
    issues: &mut Vec<PackIssue>,
) {
    for id in industries {
        if !pack.industries.contains_key(id) {
            issues.push(issue(
                at,
                format!("industry `{id}` is not in the vocabulary"),
            ));
        }
    }
}

fn check_values(
    at: &str,
    values: &BTreeMap<String, Valued>,
    required: &[&str],
    geometry: &[&str],
    pack: &KnowledgePack,
    issues: &mut Vec<PackIssue>,
) {
    for name in required {
        if !values.contains_key(*name) {
            issues.push(issue(at, format!("no `{name}` value")));
        }
    }
    for (name, value) in values {
        let at = format!("{at}.values.{name}");
        if !is_snake_case(name) {
            issues.push(issue(&at, "the name is not snake_case ASCII"));
        }
        check_valued(
            &at,
            value,
            geometry.contains(&name.as_str()),
            pack,
            None,
            issues,
        );
    }
}

/// Grounds name records of any kind: facts, testimony, assumptions.
fn check_grounds(at: &str, grounds: &[String], pack: &KnowledgePack, issues: &mut Vec<PackIssue>) {
    for id in grounds {
        let known = pack.facts.contains_key(id)
            || pack.testimony.contains_key(id)
            || pack.assumptions.contains_key(id);
        if !known {
            issues.push(issue(
                at,
                format!("ground `{id}` is not a record of the pack"),
            ));
        }
    }
}
