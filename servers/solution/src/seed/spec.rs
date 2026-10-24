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
    /// Values the promotion gate's geometry depends on, by name.
    #[serde(default)]
    pub geometry: BTreeMap<String, SpecValue>,
    /// Every other site value, by name.
    #[serde(default)]
    pub values: BTreeMap<String, SpecValue>,
    #[serde(default, rename = "test_element")]
    pub test_elements: Vec<TestElement>,
}

/// A site value: a number or a range, its unit, and its basis.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpecValue {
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

    /// Checks the spec against `pack` and counts what it rests on.
    ///
    /// # Errors
    /// Every defect found: an unknown schema or industry, no robots, a name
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
                check_spec_quantity(&at, value.value, value.range, &value.unit, &mut issues);
                if let Some(class) = self.check_basis(&at, &value.basis, gate, pack, &mut issues) {
                    *report.by_basis.entry(class).or_default() += 1;
                }
            }
        }
        for (i, element) in self.test_elements.iter().enumerate() {
            let at = format!("test_element[{i}]");
            if !is_snake_case(&element.element) {
                issues.push(issue(&at, "`element` is not a snake_case kind"));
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
        if issues.is_empty() {
            Ok(report)
        } else {
            Err(issues)
        }
    }

    /// The basis class of a value, or `None` once a defect is recorded.
    fn check_basis(
        &self,
        at: &str,
        basis: &Basis,
        gate: bool,
        pack: &KnowledgePack,
        issues: &mut Vec<PackIssue>,
    ) -> Option<BasisClass> {
        let before = issues.len();
        let class = match basis {
            Basis::Fact(ids) => {
                if ids.is_empty() {
                    issues.push(issue(at, "`basis.fact` lists no fact"));
                }
                for id in ids {
                    match pack.facts.get(id) {
                        None => issues.push(issue(at, format!("fact `{id}` is not in the pack"))),
                        Some(fact) => self.check_fit(at, id, &fact.applies_to, issues),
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
                    self.check_fit(at, id, &record.applies_to, issues);
                    Some(BasisClass::Testimony)
                }
            },
            Basis::Assumption(id) => match pack.assumptions.get(id) {
                None => {
                    issues.push(issue(at, format!("assumption `{id}` is not in the pack")));
                    None
                }
                Some(record) => {
                    self.check_fit(at, id, &record.applies_to, issues);
                    Some(BasisClass::Assumption)
                }
            },
        };
        if gate
            && let Some(BasisClass::Fact(grade)) =
                class.filter(|c| *c != BasisClass::Fact(Grade::A))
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

    /// Refuses a record whose conditions leave this site out: another industry,
    /// or a fleet size outside its band.
    fn check_fit(&self, at: &str, id: &str, applies_to: &AppliesTo, issues: &mut Vec<PackIssue>) {
        if !applies_to.industry.is_empty() && !applies_to.industry.contains(&self.industry) {
            issues.push(issue(
                at,
                format!(
                    "`{id}` holds for {:?}, not `{}`",
                    applies_to.industry, self.industry
                ),
            ));
        }
        if let Some(scale) = applies_to.robots
            && !(scale.min..=scale.max).contains(&self.robots)
        {
            issues.push(issue(
                at,
                format!(
                    "`{id}` holds for {} – {} robots, not {}",
                    scale.min, scale.max, self.robots
                ),
            ));
        }
    }
}

/// A spec value always has a number or a range, and its unit.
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
