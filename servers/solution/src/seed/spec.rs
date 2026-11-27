//! A reference seed's spec: the site a generator lays out, every value with the
//! record it rests on.
//!
//! A spec value cites one basis: facts of the knowledge pack, a piece of
//! first-hand testimony, or an assumption. A value with no basis does not parse,
//! and one citing a record the pack does not hold, or a record whose conditions
//! leave this site out, is refused. Values that shape the layout the promotion
//! gate judges (`geometry`: body sizes, turning radii, link lengths, aisle
//! widths, passing factors) rest only on grade A facts, testimony or a declared
//! assumption, so a vendor's figure never sets a clearance unmarked.
//!
//! Placements put in to exercise a product function rather than to copy a
//! site sit apart in `test_element`, so the spec alone tells site from test.
//! Product settings (promotion check ratios, fleet defaults) are read from the
//! product, never copied into a spec. See ADR-100.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::knowledge::{
    AppliesTo, Grade, KnowledgePack, PackIssue, Range, check_quantity, is_snake_case, issue,
};
use super::site::{
    BoundarySpec, Composition, EquipmentUse, ExitSpec, FleetShare, FlowSpec, PayloadSpec, ZoneSpec,
};

/// The spec schema this build reads.
pub const SPEC_SCHEMA: u32 = 1;

/// One site to lay out.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteSpec {
    pub schema: u32,
    /// An industry id from the pack's vocabulary.
    pub industry: String,
    /// Fleet size, in robots.
    pub robots: u32,
    /// The random seed; the same spec and generator give the same bytes.
    pub seed: u64,
    /// What sets this spec apart from the others of its industry and fleet
    /// size (`single-line`), in lowercase ASCII words joined by hyphens; it
    /// ends the seed's name. Left out by the first spec of its kind.
    #[serde(default)]
    pub variant: Option<String>,
    /// Values the promotion gate's geometry depends on, by name.
    #[serde(default)]
    pub geometry: BTreeMap<String, Valued>,
    /// Every other site value, by name.
    #[serde(default)]
    pub values: BTreeMap<String, Valued>,
    #[serde(default, rename = "test_element")]
    pub test_elements: Vec<TestElement>,
    /// A site type of the catalogue the layout follows.
    #[serde(default)]
    pub site_type: Option<String>,
    /// Process zones, west to east in flow order.
    #[serde(default, rename = "zone")]
    pub zones: Vec<ZoneSpec>,
    /// Equipment standing across a zone boundary.
    #[serde(default, rename = "boundary")]
    pub boundaries: Vec<BoundarySpec>,
    /// Equipment the goods leave by at the east end.
    #[serde(default, rename = "exit")]
    pub exits: Vec<ExitSpec>,
    /// The fleet's robot models by share.
    #[serde(default)]
    pub fleet: Vec<FleetShare>,
    /// How each placed equipment archetype presents its ports, by id.
    #[serde(default)]
    pub equipment: BTreeMap<String, EquipmentUse>,
    /// The kinds of payload the site moves.
    #[serde(default, rename = "payload")]
    pub payloads: Vec<PayloadSpec>,
    /// Steps of the process flow the seed's order rules come from.
    #[serde(default, rename = "flow")]
    pub flows: Vec<FlowSpec>,
    /// The solution's policy: the site options its runs go by. Left out, every
    /// option is at its default; the bundle carries it whole either way, so the
    /// seed's solution says what its runs ran with.
    #[serde(default)]
    pub policy: probe_fleet_interface::policy::PolicyDocument,
}

/// A value with the record it rests on: a number or a range, its unit, and
/// its basis. Site values and catalogue archetypes both carry these.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Valued {
    #[serde(default)]
    pub value: Option<f64>,
    #[serde(default)]
    pub range: Option<Range>,
    pub unit: String,
    pub basis: Basis,
}

/// What a site value rests on.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Basis {
    /// Facts of the pack, by id; the weakest one's grade is the value's.
    Fact(Vec<String>),
    /// A piece of testimony, by id.
    Testimony(String),
    /// An assumption, by id; it says where the fact is to be found.
    Assumption(String),
}

/// A placement that tests a product function; its purpose stands in for a
/// basis, and its values are chosen for the test.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestElement {
    /// The kind of test element (a speed door, a fixed robot cell).
    pub element: String,
    /// What it exercises.
    pub purpose: String,
    #[serde(default)]
    pub values: BTreeMap<String, TestValue>,
}

/// A value of a test element.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestValue {
    #[serde(default)]
    pub value: Option<f64>,
    #[serde(default)]
    pub range: Option<Range>,
    pub unit: String,
}

/// How far a spec value is to be trusted, as the report counts it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BasisClass {
    Fact(Grade),
    Testimony,
    Assumption,
}

/// What a checked spec rests on: site values by basis class, and the test
/// elements counted apart.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpecReport {
    pub by_basis: BTreeMap<BasisClass, usize>,
    pub test_elements: usize,
}

impl SpecReport {
    /// Site values counted.
    #[must_use]
    pub fn site_values(&self) -> usize {
        self.by_basis.values().sum()
    }

    /// The share of site values that rest on an assumption, 0 – 1.
    #[must_use]
    #[allow(
        clippy::cast_precision_loss,
        reason = "value counts stay far below 2^52"
    )]
    pub fn assumed_share(&self) -> f64 {
        let total = self.site_values();
        if total == 0 {
            return 0.0;
        }
        self.by_basis
            .get(&BasisClass::Assumption)
            .copied()
            .unwrap_or(0) as f64
            / total as f64
    }
}

impl SiteSpec {
    /// Parses a spec and checks it against `pack`.
    ///
    /// # Errors
    /// The parse error, or every defect [`SiteSpec::check`] finds.
    pub fn parse(text: &str, pack: &KnowledgePack) -> Result<(Self, SpecReport), Vec<PackIssue>> {
        let spec: Self =
            toml::from_str(text).map_err(|e| vec![issue("spec", e.message().to_owned())])?;
        let report = spec.check(pack)?;
        Ok((spec, report))
    }

    /// The seed's name: its industry's code, its fleet size and its variant
    /// (`BATT-100`, `BATT-300-single-line`). The solution, its map, its fleet
    /// package and its equipment types are named after it, and the spec's file
    /// is too, so a seed is found by the name a person reads in the console.
    ///
    /// `None` when the industry is not in `pack`, which [`Self::check`] reports.
    #[must_use]
    pub fn name(&self, pack: &KnowledgePack) -> Option<String> {
        let code = &pack.industries.get(&self.industry)?.code;
        Some(match &self.variant {
            Some(variant) => format!("{code}-{}-{variant}", self.robots),
            None => format!("{code}-{}", self.robots),
        })
    }

    /// Checks the spec against `pack` and counts what it rests on.
    ///
    /// # Errors
    /// Every defect found: an unknown schema or industry, no robots, a variant
    /// that is not lowercase words joined by hyphens, a name
    /// that is not `snake_case` or is both geometry and a value, a value
    /// without a number or unit, a basis that is empty or names a record the
    /// pack does not hold or whose conditions leave this site out, geometry on
    /// a basis weaker than grade A, and a test element without a purpose.
    pub fn check(&self, pack: &KnowledgePack) -> Result<SpecReport, Vec<PackIssue>> {
        let mut issues = Vec::new();
        if self.schema != SPEC_SCHEMA {
            issues.push(issue(
                "spec",
                format!(
                    "schema {} is not the one this build reads ({SPEC_SCHEMA})",
                    self.schema
                ),
            ));
        }
        if !pack.industries.contains_key(&self.industry) {
            issues.push(issue(
                "spec",
                format!("industry `{}` is not in the vocabulary", self.industry),
            ));
        }
        if self.robots == 0 {
            issues.push(issue("spec", "`robots` is 0"));
        }
        if let Some(variant) = &self.variant
            && !is_variant(variant)
        {
            issues.push(issue(
                "spec",
                format!("variant `{variant}` is not lowercase ASCII words joined by hyphens"),
            ));
        }

        let site = Site {
            industry: &self.industry,
            robots: self.robots,
        };
        let mut report = SpecReport::default();
        for (section, values, gate) in [
            ("geometry", &self.geometry, true),
            ("values", &self.values, false),
        ] {
            for (name, value) in values {
                let at = format!("{section}.{name}");
                if !is_snake_case(name) {
                    issues.push(issue(&at, "the name is not snake_case ASCII"));
                }
                if gate && self.values.contains_key(name) {
                    issues.push(issue(&at, "the name is both geometry and a value"));
                }
                if let Some(class) = check_valued(&at, value, gate, pack, Some(&site), &mut issues)
                {
                    *report.by_basis.entry(class).or_default() += 1;
                }
            }
        }
        for (i, element) in self.test_elements.iter().enumerate() {
            let at = format!("test_element[{i}]");
            if !pack.test_elements.contains_key(&element.element) {
                issues.push(issue(
                    &at,
                    format!(
                        "`{}` is not a test element of the catalogue",
                        element.element
                    ),
                ));
            }
            if element.purpose.trim().is_empty() {
                issues.push(issue(
                    &at,
                    "`purpose` is empty; a test element says what it exercises",
                ));
            }
            for (name, value) in &element.values {
                let at = format!("{at}.values.{name}");
                if !is_snake_case(name) {
                    issues.push(issue(&at, "the name is not snake_case ASCII"));
                }
                check_spec_quantity(&at, value.value, value.range, &value.unit, &mut issues);
            }
            report.test_elements += 1;
        }
        if let Some(id) = &self.site_type
            && !pack.site_types.contains_key(id)
        {
            issues.push(issue(
                "spec",
                format!("site type `{id}` is not in the catalogue"),
            ));
        }
        Composition {
            zones: &self.zones,
            boundaries: &self.boundaries,
            exits: &self.exits,
            fleet: &self.fleet,
            equipment: &self.equipment,
            payloads: &self.payloads,
            flows: &self.flows,
        }
        .check(pack, &site, &mut report, &mut issues);
        if issues.is_empty() {
            Ok(report)
        } else {
            Err(issues)
        }
    }
}

/// The site a value is used for: a record whose conditions leave it out is
/// refused.
pub(crate) struct Site<'a> {
    pub industry: &'a str,
    pub robots: u32,
}

/// Checks a value's number, unit and basis, and answers its basis class, or
/// `None` once a defect is recorded. `gate` holds the value to the geometry
/// rule; `site`, when given, to the records' conditions.
pub(crate) fn check_valued(
    at: &str,
    value: &Valued,
    gate: bool,
    pack: &KnowledgePack,
    site: Option<&Site<'_>>,
    issues: &mut Vec<PackIssue>,
) -> Option<BasisClass> {
    let before = issues.len();
    check_spec_quantity(at, value.value, value.range, &value.unit, issues);
    let class = check_basis(at, &value.basis, gate, pack, site, issues);
    check_rests_on(at, value, pack, issues);
    if issues.len() == before { class } else { None }
}

/// Checks that a basis names records the pack holds, for this site, and of
/// the strength `gate` asks for; answers its class, or `None` once a defect
/// is recorded.
pub(crate) fn check_basis(
    at: &str,
    basis: &Basis,
    gate: bool,
    pack: &KnowledgePack,
    site: Option<&Site<'_>>,
    issues: &mut Vec<PackIssue>,
) -> Option<BasisClass> {
    let before = issues.len();
    let fit = |id: &str, applies_to: &AppliesTo, issues: &mut Vec<PackIssue>| {
        if let Some(site) = site {
            check_fit(at, id, applies_to, site, issues);
        }
    };
    let class = match basis {
        Basis::Fact(ids) => {
            if ids.is_empty() {
                issues.push(issue(at, "`basis.fact` lists no fact"));
            }
            for id in ids {
                match pack.facts.get(id) {
                    None => issues.push(issue(at, format!("fact `{id}` is not in the pack"))),
                    Some(fact) => fit(id, &fact.applies_to, issues),
                }
            }
            pack.weakest_grade(ids).map(BasisClass::Fact)
        }
        Basis::Testimony(id) => match pack.testimony.get(id) {
            None => {
                issues.push(issue(at, format!("testimony `{id}` is not in the pack")));
                None
            }
            Some(record) => {
                fit(id, &record.applies_to, issues);
                Some(BasisClass::Testimony)
            }
        },
        Basis::Assumption(id) => match pack.assumptions.get(id) {
            None => {
                issues.push(issue(at, format!("assumption `{id}` is not in the pack")));
                None
            }
            Some(record) => {
                fit(id, &record.applies_to, issues);
                Some(BasisClass::Assumption)
            }
        },
    };
    if gate
        && let Some(BasisClass::Fact(grade)) = class.filter(|c| *c != BasisClass::Fact(Grade::A))
    {
        issues.push(issue(
            at,
            format!(
                "geometry rests on a grade {grade:?} fact; it takes grade A, testimony, or an assumption that says so"
            ),
        ));
    }
    if issues.len() == before { class } else { None }
}

/// A value lies within the numbers the records it cites hold in its unit: a
/// spec saying 7.5 m on an assumption of 7.0 m is refused. A record in
/// another unit, or with no number, is something the value was worked out
/// from, and is not compared.
fn check_rests_on(at: &str, value: &Valued, pack: &KnowledgePack, issues: &mut Vec<PackIssue>) {
    let held = |v: Option<f64>, r: Option<Range>, unit: Option<&String>| {
        if unit.map(String::as_str) != Some(value.unit.as_str()) {
            return None;
        }
        v.map(|v| (v, v)).or_else(|| r.map(|r| (r.min, r.max)))
    };
    let records: Vec<(f64, f64)> = match &value.basis {
        Basis::Fact(ids) => ids
            .iter()
            .filter_map(|id| pack.facts.get(id))
            .filter_map(|f| held(f.value, f.range, f.unit.as_ref()))
            .collect(),
        Basis::Testimony(id) => pack
            .testimony
            .get(id)
            .and_then(|t| held(t.value, t.range, t.unit.as_ref()))
            .into_iter()
            .collect(),
        Basis::Assumption(id) => pack
            .assumptions
            .get(id)
            .and_then(|a| held(a.value, a.range, a.unit.as_ref()))
            .into_iter()
            .collect(),
    };
    let Some((low, high)) = records
        .iter()
        .copied()
        .reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
    else {
        return;
    };
    let Some((from, to)) = value
        .value
        .map(|v| (v, v))
        .or_else(|| value.range.map(|r| (r.min, r.max)))
    else {
        return;
    };
    let slack = 1e-9 * high.abs().max(1.0);
    if from < low - slack || to > high + slack {
        issues.push(issue(
            at,
            format!(
                "{from} – {to} {} lies outside {low} – {high}, what the records it cites hold",
                value.unit
            ),
        ));
    }
}

/// Refuses a record whose conditions leave the site out: another industry, or
/// a fleet size outside its band.
fn check_fit(
    at: &str,
    id: &str,
    applies_to: &AppliesTo,
    site: &Site<'_>,
    issues: &mut Vec<PackIssue>,
) {
    if !applies_to.industry.is_empty() && !applies_to.industry.iter().any(|i| i == site.industry) {
        issues.push(issue(
            at,
            format!(
                "`{id}` holds for {:?}, not `{}`",
                applies_to.industry, site.industry
            ),
        ));
    }
    if let Some(scale) = applies_to.robots
        && !(scale.min..=scale.max).contains(&site.robots)
    {
        issues.push(issue(
            at,
            format!(
                "`{id}` holds for {} – {} robots, not {}",
                scale.min, scale.max, site.robots
            ),
        ));
    }
}

/// A value always has a number or a range, and its unit.
fn check_spec_quantity(
    at: &str,
    value: Option<f64>,
    range: Option<Range>,
    unit: &str,
    issues: &mut Vec<PackIssue>,
) {
    if value.is_none() && range.is_none() {
        issues.push(issue(at, "no `value` or `range`"));
    } else {
        check_quantity(at, value, range, Some(unit), issues);
    }
}

/// Whether `variant` is lowercase ASCII words of letters and digits joined by
/// single hyphens, so the seed's name reads and sorts as one token.
fn is_variant(variant: &str) -> bool {
    !variant.is_empty()
        && variant.split('-').all(|word| {
            !word.is_empty()
                && word
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}
