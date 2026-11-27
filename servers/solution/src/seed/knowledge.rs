//! The site knowledge pack: the background facts a reference seed's spec cites,
//! and the ones a model running the console would later read beside it.
//!
//! The pack is one directory of TOML files (`data/site_knowledge/`):
//!
//! | File | Records |
//! |---|---|
//! | `pack.toml` | the schema edition |
//! | `vocabulary.toml` | industries and their process areas |
//! | `sources.toml` | public sources (`S-####`) |
//! | `facts.toml` | facts (`F-####`) with a grade and the sources they rest on |
//! | `assumptions.toml` | assumptions (`A-###`) with where their basis is to be found |
//! | `testimony.toml` | first-hand testimony (`M-##`) with its date |
//! | `robots.toml` · `equipment.toml` · `site_types.toml` · `test_elements.toml` | the catalogue ([`super::catalog`]) |
//!
//! Every record reads on its own: a sentence, a value or a range with its unit,
//! the conditions it holds under, and how far it is to be trusted. Conditions
//! are written in the product's own words (zone taxonomy is not one of them:
//! a process area is where a step of the industry runs, not what a zone is
//! for), so a value is never taken for a site it was not measured on.
//!
//! Reading collects every defect rather than stopping at the first, so one run
//! shows what an import still has to fix. Every table refuses keys it does not
//! know: a misspelt key would otherwise drop the value silently. See ADR-100.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

use probe_fleet_interface::capability;
use serde::Deserialize;

use super::catalog::{
    EquipmentArchetype, EquipmentFile, RobotArchetype, RobotsFile, SiteType, SiteTypesFile,
    TestElementKind, TestElementsFile, check_catalogue, is_tag_code,
};
use toml::value::Datetime;

/// The pack schema this build reads.
pub const PACK_SCHEMA: u32 = 1;

/// How far a fact is to be trusted, strongest first.
///
/// Testimony and assumptions are records of their own kind, not grades a fact
/// can carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grade {
    /// A primary source: an official drawing or spec sheet, a measurement on
    /// site, a figure a company published as its own.
    A,
    /// A vendor catalogue, a paper, an institution's report.
    B,
    /// The press, a blog, or another text quoting it.
    C,
    /// Worked out from other facts; it names them in `derived_from`.
    Estimated,
    /// Reported but not checked against its source.
    Unconfirmed,
}

/// The four robot size classes a site's process areas are laid out for
/// (nominal widths 1, 1.5, 2 and 2.5 m are testimony, not part of the word).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SizeClass {
    Small,
    Medium,
    Large,
    Forklift,
}

/// A range read as minimum, usual and maximum; `typical` may be left out.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Range {
    pub min: f64,
    #[serde(default)]
    pub typical: Option<f64>,
    pub max: f64,
}

/// Where a record holds. At least one condition, or `universal = true`
/// said outright: a value with no condition would be read for every site.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppliesTo {
    #[serde(default)]
    pub industry: Vec<String>,
    /// Process area ids from the vocabulary; each belongs to one industry.
    #[serde(default)]
    pub process_area: Vec<String>,
    #[serde(default)]
    pub size_class: Vec<SizeClass>,
    /// Capability ids from the product catalogue.
    #[serde(default)]
    pub capability: Vec<String>,
    /// Fleet sizes the record holds for, in robots.
    #[serde(default)]
    pub robots: Option<RobotScale>,
    #[serde(default)]
    pub universal: bool,
}

/// A fleet size band, in robots, both ends included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RobotScale {
    pub min: u32,
    pub max: u32,
}

/// One public source. Only sources a fact cites belong in the pack.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub id: String,
    pub title: String,
    pub publisher: String,
    #[serde(default)]
    pub year: Option<u16>,
    #[serde(default)]
    pub url: Option<String>,
}

/// A fact's pointer into a source: which one, and where in it (page, table).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Citation {
    pub source: String,
    #[serde(default)]
    pub locator: Option<String>,
}

/// One fact, restated in a sentence of our own rather than quoted.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fact {
    pub id: String,
    pub statement: String,
    #[serde(default)]
    pub value: Option<f64>,
    #[serde(default)]
    pub range: Option<Range>,
    #[serde(default)]
    pub unit: Option<String>,
    pub applies_to: AppliesTo,
    pub grade: Grade,
    #[serde(default)]
    pub sources: Vec<Citation>,
    /// The facts an `estimated` one was worked out from.
    #[serde(default)]
    pub derived_from: Vec<String>,
    /// The day the fact was taken from its source (a TOML local date).
    pub collected: Datetime,
}

/// One assumption: a value used until a fact replaces it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Assumption {
    pub id: String,
    pub statement: String,
    #[serde(default)]
    pub value: Option<f64>,
    #[serde(default)]
    pub range: Option<Range>,
    #[serde(default)]
    pub unit: Option<String>,
    pub applies_to: AppliesTo,
    /// Where a fact that would settle it is to be looked for.
    pub where_to_look: String,
    pub recorded: Datetime,
}

/// One piece of first-hand testimony about how sites run.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Testimony {
    pub id: String,
    pub statement: String,
    #[serde(default)]
    pub value: Option<f64>,
    #[serde(default)]
    pub range: Option<Range>,
    #[serde(default)]
    pub unit: Option<String>,
    pub applies_to: AppliesTo,
    pub date: Datetime,
    /// The witness said the memory is not certain.
    #[serde(default)]
    pub uncertain: bool,
}

/// An industry a seed can be laid out for.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Industry {
    pub id: String,
    /// Four capitals or digits, unique among industries (`BATT`): the head of
    /// the names of the seeds laid out for it (`BATT-100`).
    pub code: String,
    pub name: String,
}

/// A place where one step of an industry's process runs (electrode coating,
/// cell assembly); the condition a fact about that step holds under.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProcessArea {
    pub id: String,
    pub industry: String,
    pub name: String,
}

/// What the three record kinds carry besides their own fields.
struct Body<'a> {
    statement: &'a str,
    value: Option<f64>,
    range: Option<Range>,
    unit: Option<&'a str>,
    applies_to: &'a AppliesTo,
}

macro_rules! body {
    ($($record:ty),*) => {$(
        impl $record {
            fn body(&self) -> Body<'_> {
                Body {
                    statement: &self.statement,
                    value: self.value,
                    range: self.range,
                    unit: self.unit.as_deref(),
                    applies_to: &self.applies_to,
                }
            }
        }
    )*};
}

body!(Fact, Assumption, Testimony);

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct PackFile {
    schema: u32,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct VocabularyFile {
    #[serde(default)]
    industry: Vec<Industry>,
    #[serde(default)]
    process_area: Vec<ProcessArea>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct SourcesFile {
    #[serde(default)]
    source: Vec<Source>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct FactsFile {
    #[serde(default)]
    fact: Vec<Fact>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct AssumptionsFile {
    #[serde(default)]
    assumption: Vec<Assumption>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct TestimonyFile {
    #[serde(default)]
    testimony: Vec<Testimony>,
}

/// One defect in a pack: the file or record it is in, and what is wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackIssue {
    pub at: String,
    pub problem: String,
}

impl fmt::Display for PackIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.at, self.problem)
    }
}

/// The pack as read and checked; ids index every record.
#[derive(Debug, Clone, Default)]
pub struct KnowledgePack {
    pub industries: BTreeMap<String, Industry>,
    pub process_areas: BTreeMap<String, ProcessArea>,
    pub sources: BTreeMap<String, Source>,
    pub facts: BTreeMap<String, Fact>,
    pub assumptions: BTreeMap<String, Assumption>,
    pub testimony: BTreeMap<String, Testimony>,
    pub robots: BTreeMap<String, RobotArchetype>,
    pub equipment: BTreeMap<String, EquipmentArchetype>,
    pub site_types: BTreeMap<String, SiteType>,
    pub test_elements: BTreeMap<String, TestElementKind>,
}

/// The pack's files' text, as [`KnowledgePack::parse`] takes them. A file that is
/// absent reads as empty, except `pack.toml`, which must say its schema.
#[derive(Debug, Clone, Default)]
pub struct PackText {
    pub pack: Option<String>,
    pub vocabulary: String,
    pub sources: String,
    pub facts: String,
    pub assumptions: String,
    pub testimony: String,
    pub robots: String,
    pub equipment: String,
    pub site_types: String,
    pub test_elements: String,
}

impl PackText {
    /// Reads the pack's files from `dir`.
    ///
    /// # Errors
    /// The issues for files that exist but cannot be read.
    pub fn read(dir: &Path) -> Result<Self, Vec<PackIssue>> {
        let mut issues = Vec::new();
        let mut read = |name: &str| -> Option<String> {
            match std::fs::read_to_string(dir.join(name)) {
                Ok(text) => Some(text),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => {
                    issues.push(PackIssue {
                        at: name.to_owned(),
                        problem: e.to_string(),
                    });
                    None
                }
            }
        };
        let text = Self {
            pack: read("pack.toml"),
            vocabulary: read("vocabulary.toml").unwrap_or_default(),
            sources: read("sources.toml").unwrap_or_default(),
            facts: read("facts.toml").unwrap_or_default(),
            assumptions: read("assumptions.toml").unwrap_or_default(),
            testimony: read("testimony.toml").unwrap_or_default(),
            robots: read("robots.toml").unwrap_or_default(),
            equipment: read("equipment.toml").unwrap_or_default(),
            site_types: read("site_types.toml").unwrap_or_default(),
            test_elements: read("test_elements.toml").unwrap_or_default(),
        };
        if issues.is_empty() {
            Ok(text)
        } else {
            Err(issues)
        }
    }
}

impl KnowledgePack {
    /// Reads and checks the pack in `dir`.
    ///
    /// # Errors
    /// Every defect found, as [`KnowledgePack::parse`] reports them.
    pub fn load(dir: &Path) -> Result<Self, Vec<PackIssue>> {
        Self::parse(&PackText::read(dir)?)
    }

    /// Parses the six files and checks them as one pack.
    ///
    /// # Errors
    /// Every defect found: unparsable files, an unknown schema, malformed or
    /// repeated ids, records missing what makes them readable on their own,
    /// conditions outside the vocabulary, and pointers to records that are not
    /// there. A source no fact cites is a defect too.
    pub fn parse(text: &PackText) -> Result<Self, Vec<PackIssue>> {
        let mut issues = Vec::new();
        check_schema(text.pack.as_deref(), &mut issues);
        let vocabulary =
            parse_file::<VocabularyFile>("vocabulary.toml", &text.vocabulary, &mut issues)
                .unwrap_or_default();
        let sources = parse_file::<SourcesFile>("sources.toml", &text.sources, &mut issues)
            .unwrap_or_default();
        let facts =
            parse_file::<FactsFile>("facts.toml", &text.facts, &mut issues).unwrap_or_default();
        let assumptions =
            parse_file::<AssumptionsFile>("assumptions.toml", &text.assumptions, &mut issues)
                .unwrap_or_default();
        let testimony = parse_file::<TestimonyFile>("testimony.toml", &text.testimony, &mut issues)
            .unwrap_or_default();

        let mut pack = Self::default();
        let mut industry_codes: BTreeMap<String, String> = BTreeMap::new();
        for industry in vocabulary.industry {
            check_word("industry", &industry.id, &industry.name, &mut issues);
            let at = format!("industry {}", industry.id);
            if !is_tag_code(&industry.code, 4) {
                issues.push(issue(&at, "`code` is not four capitals or digits"));
            }
            if let Some(other) = industry_codes.insert(industry.code.clone(), industry.id.clone()) {
                issues.push(issue(
                    &at,
                    format!("code `{}` is `{other}`'s too", industry.code),
                ));
            }
            insert_unique(
                "industry",
                industry.id.clone(),
                industry,
                &mut pack.industries,
                &mut issues,
            );
        }
        for area in vocabulary.process_area {
            check_word("process area", &area.id, &area.name, &mut issues);
            insert_unique(
                "process area",
                area.id.clone(),
                area,
                &mut pack.process_areas,
                &mut issues,
            );
        }
        for area in pack.process_areas.values() {
            if !pack.industries.contains_key(&area.industry) {
                issues.push(issue(
                    format!("process area {}", area.id),
                    format!("industry `{}` is not in the vocabulary", area.industry),
                ));
            }
        }
        for source in sources.source {
            let at = format!("source {}", source.id);
            check_id(&at, &source.id, "S-", 4, &mut issues);
            for (field, value) in [("title", &source.title), ("publisher", &source.publisher)] {
                if value.trim().is_empty() {
                    issues.push(issue(&at, format!("`{field}` is empty")));
                }
            }
            insert_unique(
                "source",
                source.id.clone(),
                source,
                &mut pack.sources,
                &mut issues,
            );
        }
        for fact in facts.fact {
            insert_unique("fact", fact.id.clone(), fact, &mut pack.facts, &mut issues);
        }
        for assumption in assumptions.assumption {
            insert_unique(
                "assumption",
                assumption.id.clone(),
                assumption,
                &mut pack.assumptions,
                &mut issues,
            );
        }
        for record in testimony.testimony {
            insert_unique(
                "testimony",
                record.id.clone(),
                record,
                &mut pack.testimony,
                &mut issues,
            );
        }
        pack.parse_catalogue(text, &mut issues);

        pack.check_records(&mut issues);
        check_catalogue(&pack, &mut issues);
        if issues.is_empty() {
            Ok(pack)
        } else {
            Err(issues)
        }
    }

    /// Parses the catalogue files into the pack; [`check_catalogue`] checks
    /// them once every record is in.
    fn parse_catalogue(&mut self, text: &PackText, issues: &mut Vec<PackIssue>) {
        let robots =
            parse_file::<RobotsFile>("robots.toml", &text.robots, issues).unwrap_or_default();
        let equipment = parse_file::<EquipmentFile>("equipment.toml", &text.equipment, issues)
            .unwrap_or_default();
        let site_types = parse_file::<SiteTypesFile>("site_types.toml", &text.site_types, issues)
            .unwrap_or_default();
        let test_elements =
            parse_file::<TestElementsFile>("test_elements.toml", &text.test_elements, issues)
                .unwrap_or_default();
        for robot in robots.robot {
            insert_unique("robot", robot.id.clone(), robot, &mut self.robots, issues);
        }
        for record in equipment.equipment {
            insert_unique(
                "equipment",
                record.id.clone(),
                record,
                &mut self.equipment,
                issues,
            );
        }
        for record in site_types.site_type {
            insert_unique(
                "site type",
                record.id.clone(),
                record,
                &mut self.site_types,
                issues,
            );
        }
        for record in test_elements.test_element {
            insert_unique(
                "test element",
                record.id.clone(),
                record,
                &mut self.test_elements,
                issues,
            );
        }
    }

    fn check_records(&self, issues: &mut Vec<PackIssue>) {
        let mut cited = BTreeSet::new();
        for fact in self.facts.values() {
            let at = format!("fact {}", fact.id);
            check_id(&at, &fact.id, "F-", 4, issues);
            self.check_body(&at, &fact.body(), issues);
            check_date(&at, "collected", &fact.collected, issues);
            for citation in &fact.sources {
                cited.insert(citation.source.as_str());
                if !self.sources.contains_key(&citation.source) {
                    issues.push(issue(
                        &at,
                        format!("source `{}` is not in the pack", citation.source),
                    ));
                }
            }
            for basis in &fact.derived_from {
                if basis == &fact.id || !self.facts.contains_key(basis) {
                    issues.push(issue(
                        &at,
                        format!(
                            "`derived_from` names `{basis}`, which is not another fact in the pack"
                        ),
                    ));
                }
            }
            let sourced = !fact.sources.is_empty();
            let derived = !fact.derived_from.is_empty();
            if fact.grade == Grade::Estimated {
                if !sourced && !derived {
                    issues.push(issue(
                        &at,
                        "an estimated fact names the facts or sources it was worked out from",
                    ));
                }
            } else if !sourced {
                issues.push(issue(
                    &at,
                    "no source; every fact but an estimated one cites one",
                ));
            } else if derived {
                issues.push(issue(&at, "`derived_from` is for estimated facts"));
            }
        }
        for source in self.sources.keys() {
            if !cited.contains(source.as_str()) {
                issues.push(issue(
                    format!("source {source}"),
                    "no fact cites it; the pack keeps only sources in use",
                ));
            }
        }
        for assumption in self.assumptions.values() {
            let at = format!("assumption {}", assumption.id);
            check_id(&at, &assumption.id, "A-", 3, issues);
            self.check_body(&at, &assumption.body(), issues);
            if assumption.where_to_look.trim().is_empty() {
                issues.push(issue(
                    &at,
                    "`where_to_look` is empty; an assumption says where its fact is to be found",
                ));
            }
            check_date(&at, "recorded", &assumption.recorded, issues);
        }
        for record in self.testimony.values() {
            let at = format!("testimony {}", record.id);
            check_id(&at, &record.id, "M-", 2, issues);
            self.check_body(&at, &record.body(), issues);
            check_date(&at, "date", &record.date, issues);
        }
    }

    /// Checks what every record shares: the sentence, the quantity with its
    /// unit, and the conditions.
    fn check_body(&self, at: &str, body: &Body<'_>, issues: &mut Vec<PackIssue>) {
        if body.statement.trim().is_empty() {
            issues.push(issue(at, "`statement` is empty"));
        }
        check_quantity(at, body.value, body.range, body.unit, issues);
        self.check_conditions(at, body.applies_to, issues);
    }

    fn check_conditions(&self, at: &str, applies_to: &AppliesTo, issues: &mut Vec<PackIssue>) {
        let conditioned = !applies_to.industry.is_empty()
            || !applies_to.process_area.is_empty()
            || !applies_to.size_class.is_empty()
            || !applies_to.capability.is_empty()
            || applies_to.robots.is_some();
        match (conditioned, applies_to.universal) {
            (false, false) => issues.push(issue(
                at,
                "`applies_to` names no condition; say `universal = true` if it holds everywhere",
            )),
            (true, true) => issues.push(issue(
                at,
                "`applies_to` is universal and conditioned at once",
            )),
            _ => {}
        }
        for industry in &applies_to.industry {
            if !self.industries.contains_key(industry) {
                issues.push(issue(
                    at,
                    format!("industry `{industry}` is not in the vocabulary"),
                ));
            }
        }
        for id in &applies_to.process_area {
            match self.process_areas.get(id) {
                None => issues.push(issue(
                    at,
                    format!("process area `{id}` is not in the vocabulary"),
                )),
                Some(area)
                    if !applies_to.industry.is_empty()
                        && !applies_to.industry.contains(&area.industry) =>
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
        for id in &applies_to.capability {
            if capability::definition(id).is_none() {
                issues.push(issue(
                    at,
                    format!("capability `{id}` is not in the product catalogue"),
                ));
            }
        }
        if let Some(scale) = applies_to.robots
            && (scale.min == 0 || scale.min > scale.max)
        {
            issues.push(issue(
                at,
                format!(
                    "robots {} – {} is not a fleet size band",
                    scale.min, scale.max
                ),
            ));
        }
    }

    /// The weakest grade among `ids`, or `None` when one of them is not a fact
    /// in the pack.
    #[must_use]
    pub fn weakest_grade<'a>(&self, ids: impl IntoIterator<Item = &'a String>) -> Option<Grade> {
        let mut weakest = Grade::A;
        for id in ids {
            weakest = weakest.max(self.facts.get(id)?.grade);
        }
        Some(weakest)
    }
}

/// Checks a value or a range and its unit; a record may also carry neither
/// (a fact that is a statement only), and then no unit.
pub(crate) fn check_quantity(
    at: &str,
    value: Option<f64>,
    range: Option<Range>,
    unit: Option<&str>,
    issues: &mut Vec<PackIssue>,
) {
    let has_unit = unit.is_some_and(|u| !u.trim().is_empty());
    match (value, range) {
        (Some(_), Some(_)) => issues.push(issue(at, "both `value` and `range`; give one")),
        (Some(v), None) if !v.is_finite() => {
            issues.push(issue(at, "`value` is not a finite number"));
        }
        (None, Some(r)) => {
            let typical_ok = r
                .typical
                .is_none_or(|t| t.is_finite() && r.min <= t && t <= r.max);
            if !(r.min.is_finite() && r.max.is_finite() && r.min <= r.max && typical_ok) {
                issues.push(issue(
                    at,
                    "`range` is not ordered min ≤ typical ≤ max in finite numbers",
                ));
            }
        }
        _ => {}
    }
    let quantified = value.is_some() || range.is_some();
    if quantified && !has_unit {
        issues.push(issue(
            at,
            "a value without a `unit`; dimensionless ones say `ratio` or `count`",
        ));
    }
    if !quantified && unit.is_some() {
        issues.push(issue(at, "a `unit` without a value"));
    }
}

fn check_schema(pack: Option<&str>, issues: &mut Vec<PackIssue>) {
    let Some(pack) = pack else {
        issues.push(issue("pack.toml", "missing; it says the schema edition"));
        return;
    };
    if let Some(file) = parse_file::<PackFile>("pack.toml", pack, issues)
        && file.schema != PACK_SCHEMA
    {
        issues.push(issue(
            "pack.toml",
            format!(
                "schema {} is not the one this build reads ({PACK_SCHEMA})",
                file.schema
            ),
        ));
    }
}

fn parse_file<T: serde::de::DeserializeOwned + Default>(
    name: &str,
    text: &str,
    issues: &mut Vec<PackIssue>,
) -> Option<T> {
    match toml::from_str(text) {
        Ok(file) => Some(file),
        Err(e) => {
            issues.push(issue(name, e.message().to_owned()));
            None
        }
    }
}

fn insert_unique<T>(
    kind: &str,
    id: String,
    record: T,
    into: &mut BTreeMap<String, T>,
    issues: &mut Vec<PackIssue>,
) {
    match into.entry(id) {
        Entry::Occupied(taken) => {
            issues.push(issue(
                format!("{kind} {}", taken.key()),
                "the id is used twice",
            ));
        }
        Entry::Vacant(free) => {
            free.insert(record);
        }
    }
}

/// Ids are a prefix and at least `width` digits (`F-0001`); they never change
/// once given, so a spec's pointer keeps its meaning.
fn check_id(at: &str, id: &str, prefix: &str, width: usize, issues: &mut Vec<PackIssue>) {
    let digits = id.strip_prefix(prefix).unwrap_or("");
    if digits.len() < width || !digits.bytes().all(|b| b.is_ascii_digit()) {
        issues.push(issue(
            at,
            format!("id `{id}` is not `{prefix}` and {width} or more digits"),
        ));
    }
}

/// Vocabulary ids are `snake_case` ASCII, as product ids are; the name is
/// what a person reads.
fn check_word(kind: &str, id: &str, name: &str, issues: &mut Vec<PackIssue>) {
    let at = format!("{kind} {id}");
    if !is_snake_case(id) {
        issues.push(issue(&at, "the id is not snake_case ASCII"));
    }
    if name.trim().is_empty() {
        issues.push(issue(&at, "`name` is empty"));
    }
}

pub(crate) fn is_snake_case(id: &str) -> bool {
    id.bytes().next().is_some_and(|b| b.is_ascii_lowercase())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// A record's date is a TOML local date: a day, with no time or offset.
fn check_date(at: &str, field: &str, date: &Datetime, issues: &mut Vec<PackIssue>) {
    if date.date.is_none() || date.time.is_some() || date.offset.is_some() {
        issues.push(issue(
            at,
            format!("`{field}` is not a local date (YYYY-MM-DD)"),
        ));
    }
}

pub(crate) fn issue(at: impl Into<String>, problem: impl Into<String>) -> PackIssue {
    PackIssue {
        at: at.into(),
        problem: problem.into(),
    }
}
