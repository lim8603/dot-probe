use std::path::Path;

use super::knowledge::{Grade, KnowledgePack, PackText};
use super::spec::{BasisClass, SiteSpec};

const VOCABULARY: &str = r#"
[[industry]]
id = "secondary_battery"
code = "BATT"
name = "Secondary battery"

[[industry]]
id = "automotive"
code = "AUTO"
name = "Automotive"

[[process_area]]
id = "electrode"
industry = "secondary_battery"
name = "Electrode"

[[process_area]]
id = "body_shop"
industry = "automotive"
name = "Body shop"
"#;

const SOURCES: &str = r#"
[[source]]
id = "S-0001"
title = "Counterbalance truck datasheet"
publisher = "A vendor"
year = 2024
url = "https://example.com/datasheet.pdf"

[[source]]
id = "S-0002"
title = "Industrial truck safety requirements"
publisher = "A standards body"
year = 2020
"#;

const FACTS: &str = r#"
[[fact]]
id = "F-0001"
statement = "A 1.5 t counterbalance truck sweeps a circle about 2.88 m across."
value = 2.88
unit = "m"
applies_to = { size_class = ["forklift"] }
grade = "b"
sources = [{ source = "S-0001", locator = "p. 4" }]
collected = 2026-10-17

[[fact]]
id = "F-0002"
statement = "A travel aisle keeps at least 0.5 m clear beside the widest vehicle."
value = 0.5
unit = "m"
applies_to = { universal = true }
grade = "a"
sources = [{ source = "S-0002" }]
collected = 2026-10-17

[[fact]]
id = "F-0003"
statement = "Two trucks pass in an aisle of 2.78 to 5.2 times the body width."
range = { min = 2.78, typical = 3.5, max = 5.2 }
unit = "ratio"
applies_to = { industry = ["secondary_battery"] }
grade = "estimated"
derived_from = ["F-0001"]
collected = 2026-10-18

[[fact]]
id = "F-0004"
statement = "A body shop runs one tugger per 2,200 m2 of floor."
value = 2200
unit = "m2/robot"
applies_to = { industry = ["automotive"], robots = { min = 50, max = 100 } }
grade = "a"
sources = [{ source = "S-0002" }]
collected = 2026-10-18
"#;

const ASSUMPTIONS: &str = r#"
[[assumption]]
id = "A-001"
statement = "A pair of lanes sits 4 m apart."
value = 4.0
unit = "m"
applies_to = { industry = ["secondary_battery"], process_area = ["electrode"] }
where_to_look = "A plant's own layout drawing, or a vendor's aisle guide."
recorded = 2026-10-18

[[assumption]]
id = "A-005"
statement = "The roll carrier is 1.2 m wide."
value = 1.2
unit = "m"
applies_to = { size_class = ["large"] }
where_to_look = "The carrier's datasheet."
recorded = 2026-10-24

[[assumption]]
id = "A-006"
statement = "A vacuum oven is 3 m wide."
value = 3.0
unit = "m"
applies_to = { industry = ["secondary_battery"] }
where_to_look = "The oven maker's drawing."
recorded = 2026-10-24
"#;

const TESTIMONY: &str = r#"
[[testimony]]
id = "M-01"
statement = "The roll carrier is about 1.8 m by 1.2 m."
value = 1.8
unit = "m"
applies_to = { size_class = ["large"] }
date = 2026-10-24
uncertain = true
"#;

const ROBOTS: &str = r#"
[[robot]]
id = "roll_lift"
code = "RL"
name = "Roll lift carrier"
label = "Roll lift carrier"
size_class = "large"
statement = "A lift carrier that sets a roll on a latch rack and backs out."
industry = ["secondary_battery"]
values.length = { value = 1.8, unit = "m", basis = { testimony = "M-01" } }
values.width = { value = 1.2, unit = "m", basis = { assumption = "A-005" } }
values.payload = { value = 1200, unit = "kg", basis = { fact = ["F-0001"] } }
"#;

const EQUIPMENT: &str = r#"
[[equipment]]
id = "vacuum_oven"
code = "OVN"
name = "Vacuum oven"
label = "Vacuum oven"
statement = "A pass-through oven a roll goes in at the front of and out at the back."
industry = ["secondary_battery"]
process_area = ["electrode"]
values.width = { value = 3.0, unit = "m", basis = { assumption = "A-006" } }
values.depth = { value = 4.0, unit = "m", basis = { assumption = "A-001" } }
"#;

const SITE_TYPES: &str = r#"
[[site_type]]
id = "long_strip"
name = "Long strip"
statement = "Serial steps along a long building, with long runs between store and line."
grounds = ["F-0003"]
test_elements = ["speed_door"]
"#;

const TEST_ELEMENTS: &str = r#"
[[test_element]]
id = "speed_door"
name = "Speed door"
statement = "A door the door protocol opens between two process areas."
standing = "site_fact"
grounds = ["M-01"]

[[test_element]]
id = "narrow_no_passing"
name = "Narrow aisle"
statement = "An aisle too narrow for two robots to pass each other."
standing = "intent"
"#;

fn pack_text() -> PackText {
    PackText {
        pack: Some("schema = 1\n".to_owned()),
        vocabulary: VOCABULARY.to_owned(),
        sources: SOURCES.to_owned(),
        facts: FACTS.to_owned(),
        assumptions: ASSUMPTIONS.to_owned(),
        testimony: TESTIMONY.to_owned(),
        robots: ROBOTS.to_owned(),
        equipment: EQUIPMENT.to_owned(),
        site_types: SITE_TYPES.to_owned(),
        test_elements: TEST_ELEMENTS.to_owned(),
    }
}

fn pack() -> KnowledgePack {
    KnowledgePack::parse(&pack_text()).unwrap()
}

/// The issues of a pack whose `field` text had `from` replaced by `to`.
fn pack_issues(field: fn(&mut PackText) -> &mut String, from: &str, to: &str) -> Vec<String> {
    let mut text = pack_text();
    let slot = field(&mut text);
    assert!(slot.contains(from), "the fixture has no `{from}`");
    *slot = slot.replacen(from, to, 1);
    KnowledgePack::parse(&text)
        .unwrap_err()
        .iter()
        .map(ToString::to_string)
        .collect()
}

fn facts(t: &mut PackText) -> &mut String {
    &mut t.facts
}

fn sources(t: &mut PackText) -> &mut String {
    &mut t.sources
}

fn assumptions(t: &mut PackText) -> &mut String {
    &mut t.assumptions
}

fn testimony(t: &mut PackText) -> &mut String {
    &mut t.testimony
}

fn vocabulary(t: &mut PackText) -> &mut String {
    &mut t.vocabulary
}

fn robots(t: &mut PackText) -> &mut String {
    &mut t.robots
}

fn equipment(t: &mut PackText) -> &mut String {
    &mut t.equipment
}

fn site_types(t: &mut PackText) -> &mut String {
    &mut t.site_types
}

fn test_elements(t: &mut PackText) -> &mut String {
    &mut t.test_elements
}

#[track_caller]
fn assert_one(issues: &[String], needle: &str) {
    assert_eq!(issues.len(), 1, "{issues:#?}");
    assert!(issues[0].contains(needle), "{issues:#?} lacks `{needle}`");
}

#[test]
fn the_fixture_pack_reads_whole() {
    let pack = pack();
    assert_eq!(pack.industries.len(), 2);
    assert_eq!(pack.process_areas.len(), 2);
    assert_eq!(pack.sources.len(), 2);
    assert_eq!(pack.facts.len(), 4);
    assert_eq!(pack.assumptions.len(), 3);
    assert!(pack.testimony["M-01"].uncertain);
    assert_eq!(pack.facts["F-0003"].grade, Grade::Estimated);
}

#[test]
fn the_repository_pack_reads() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/site_knowledge");
    let pack = KnowledgePack::load(&dir).unwrap_or_else(|issues| {
        panic!(
            "{}",
            issues
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n")
        )
    });
    assert!(pack.industries.contains_key("secondary_battery"));
}

#[test]
fn a_pack_says_its_schema() {
    let mut text = pack_text();
    text.pack = None;
    assert_one(
        &KnowledgePack::parse(&text)
            .unwrap_err()
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        "pack.toml: missing",
    );
    text.pack = Some("schema = 2\n".to_owned());
    assert_one(
        &KnowledgePack::parse(&text)
            .unwrap_err()
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        "schema 2",
    );
}

#[test]
fn a_misspelt_key_is_refused_rather_than_dropped() {
    let issues = pack_issues(facts, "value = 0.5", "valeu = 0.5");
    assert!(
        issues
            .iter()
            .any(|i| i.starts_with("facts.toml") && i.contains("valeu")),
        "{issues:#?}"
    );
}

#[test]
fn an_id_is_given_once() {
    assert_one(
        &pack_issues(facts, "id = \"F-0002\"", "id = \"F-0001\""),
        "fact F-0001: the id is used twice",
    );
}

#[test]
fn an_id_is_its_prefix_and_enough_digits() {
    // F-0004 is cited by no other record, so only its own id is at fault.
    let issues = pack_issues(facts, "id = \"F-0004\"", "id = \"F-4\"");
    assert_one(&issues, "is not `F-` and 4 or more digits");
}

#[test]
fn a_fact_cites_a_source_the_pack_holds() {
    let issues = pack_issues(
        facts,
        "{ source = \"S-0001\", locator",
        "{ source = \"S-0009\", locator",
    );
    // S-0001 is then cited by nothing, which is a defect of its own.
    assert_eq!(issues.len(), 2, "{issues:#?}");
    assert!(
        issues
            .iter()
            .any(|i| i.contains("source `S-0009` is not in the pack"))
    );
    assert!(
        issues
            .iter()
            .any(|i| i.contains("source S-0001: no fact cites it"))
    );
}

#[test]
fn the_pack_keeps_only_sources_in_use() {
    let issues = pack_issues(
        sources,
        "[[source]]\nid = \"S-0002\"",
        "[[source]]\nid = \"S-0003\"\ntitle = \"x\"\npublisher = \"y\"\nyear = 2021\n\n[[source]]\nid = \"S-0002\"",
    );
    assert_one(&issues, "source S-0003: no fact cites it");
}

#[test]
fn a_source_names_its_title_and_publisher() {
    assert_one(
        &pack_issues(sources, "publisher = \"A vendor\"", "publisher = \" \""),
        "`publisher` is empty",
    );
}

#[test]
fn a_fact_that_is_not_estimated_cites_a_source() {
    let issues = pack_issues(
        facts,
        "sources = [{ source = \"S-0001\", locator = \"p. 4\" }]\n",
        "\n",
    );
    // S-0001 is then cited by nothing as well.
    assert_eq!(issues.len(), 2, "{issues:#?}");
    assert!(
        issues.iter().any(|i| i.contains("fact F-0001: no source")),
        "{issues:#?}"
    );
}

#[test]
fn an_estimated_fact_names_what_it_was_worked_out_from() {
    assert_one(
        &pack_issues(facts, "derived_from = [\"F-0001\"]\n", "\n"),
        "an estimated fact names",
    );
}

#[test]
fn derived_from_names_another_fact_in_the_pack() {
    assert_one(
        &pack_issues(
            facts,
            "derived_from = [\"F-0001\"]",
            "derived_from = [\"F-0007\"]",
        ),
        "`F-0007`, which is not another fact",
    );
    assert_one(
        &pack_issues(
            facts,
            "derived_from = [\"F-0001\"]",
            "derived_from = [\"F-0003\"]",
        ),
        "`F-0003`, which is not another fact",
    );
}

#[test]
fn derived_from_is_for_estimated_facts() {
    let issues = pack_issues(
        facts,
        "sources = [{ source = \"S-0002\" }]\ncollected = 2026-10-17",
        "sources = [{ source = \"S-0002\" }]\nderived_from = [\"F-0001\"]\ncollected = 2026-10-17",
    );
    assert_one(&issues, "`derived_from` is for estimated facts");
}

#[test]
fn a_record_gives_a_value_or_a_range_not_both() {
    assert_one(
        &pack_issues(
            facts,
            "value = 2.88",
            "value = 2.88\nrange = { min = 2.8, max = 3.0 }",
        ),
        "both `value` and `range`",
    );
}

#[test]
fn a_range_runs_min_typical_max() {
    assert_one(
        &pack_issues(
            facts,
            "min = 2.78, typical = 3.5",
            "min = 2.78, typical = 6.0",
        ),
        "`range` is not ordered",
    );
    assert_one(
        &pack_issues(
            facts,
            "min = 2.78, typical = 3.5, max = 5.2",
            "min = 5.3, max = 5.2",
        ),
        "`range` is not ordered",
    );
}

#[test]
fn a_value_is_a_finite_number() {
    assert_one(
        &pack_issues(facts, "value = 2.88", "value = nan"),
        "`value` is not a finite number",
    );
}

#[test]
fn a_value_carries_its_unit_and_a_unit_its_value() {
    assert_one(
        &pack_issues(assumptions, "unit = \"m\"\n", "\n"),
        "a value without a `unit`",
    );
    assert_one(
        &pack_issues(testimony, "value = 1.8\n", "\n"),
        "a `unit` without a value",
    );
}

#[test]
fn a_record_says_something() {
    assert_one(
        &pack_issues(
            testimony,
            "statement = \"The roll carrier is about 1.8 m by 1.2 m.\"",
            "statement = \"\"",
        ),
        "`statement` is empty",
    );
}

#[test]
fn a_record_says_where_it_holds() {
    assert_one(
        &pack_issues(
            facts,
            "applies_to = { universal = true }",
            "applies_to = {}",
        ),
        "names no condition",
    );
    assert_one(
        &pack_issues(
            facts,
            "applies_to = { universal = true }",
            "applies_to = { universal = true, size_class = [\"small\"] }",
        ),
        "universal and conditioned at once",
    );
}

#[test]
fn conditions_are_words_of_the_vocabulary() {
    assert_one(
        &pack_issues(
            facts,
            "industry = [\"secondary_battery\"] }\ngrade = \"estimated\"",
            "industry = [\"glass\"] }\ngrade = \"estimated\"",
        ),
        "industry `glass` is not in the vocabulary",
    );
    assert_one(
        &pack_issues(
            assumptions,
            "process_area = [\"electrode\"]",
            "process_area = [\"coating\"]",
        ),
        "process area `coating` is not in the vocabulary",
    );
    assert_one(
        &pack_issues(
            assumptions,
            "process_area = [\"electrode\"]",
            "process_area = [\"body_shop\"]",
        ),
        "belongs to `automotive`",
    );
}

#[test]
fn a_capability_condition_is_a_catalogued_capability() {
    let issues = pack_issues(
        testimony,
        "size_class = [\"large\"]",
        "size_class = [\"large\"], capability = [\"teleport\"]",
    );
    assert_one(
        &issues,
        "capability `teleport` is not in the product catalogue",
    );
    let mut text = pack_text();
    text.testimony = text.testimony.replacen(
        "size_class = [\"large\"]",
        "capability = [\"navigation\"]",
        1,
    );
    assert!(KnowledgePack::parse(&text).is_ok());
}

#[test]
fn a_fleet_size_band_is_ordered_and_above_zero() {
    assert_one(
        &pack_issues(
            facts,
            "robots = { min = 50, max = 100 }",
            "robots = { min = 100, max = 50 }",
        ),
        "is not a fleet size band",
    );
    assert_one(
        &pack_issues(
            facts,
            "robots = { min = 50, max = 100 }",
            "robots = { min = 0, max = 100 }",
        ),
        "is not a fleet size band",
    );
}

#[test]
fn an_assumption_says_where_its_fact_is_to_be_found() {
    assert_one(
        &pack_issues(
            assumptions,
            "where_to_look = \"A plant's own layout drawing, or a vendor's aisle guide.\"",
            "where_to_look = \"\"",
        ),
        "`where_to_look` is empty",
    );
}

#[test]
fn a_record_date_is_a_day() {
    assert_one(
        &pack_issues(testimony, "date = 2026-10-24", "date = 2026-10-24T09:00:00"),
        "`date` is not a local date",
    );
}

#[test]
fn vocabulary_ids_are_snake_case_and_areas_belong_to_an_industry() {
    // Records that name `automotive` then miss it too; the id's own defect is the one asked about.
    let issues = pack_issues(
        vocabulary,
        "id = \"automotive\"\ncode",
        "id = \"Automotive\"\ncode",
    );
    assert!(
        issues
            .iter()
            .any(|i| i == "industry Automotive: the id is not snake_case ASCII"),
        "{issues:#?}"
    );
    let issues = pack_issues(
        vocabulary,
        "industry = \"automotive\"\nname = \"Body shop\"",
        "industry = \"aerospace\"\nname = \"Body shop\"",
    );
    assert_one(
        &issues,
        "process area body_shop: industry `aerospace` is not in the vocabulary",
    );
}

#[test]
fn an_industry_code_is_four_capitals_or_digits_and_its_own() {
    for bad in ["AUT", "AUTOS", "Auto", "1UTO"] {
        let issues = pack_issues(vocabulary, "code = \"AUTO\"", &format!("code = \"{bad}\""));
        assert_one(
            &issues,
            "industry automotive: `code` is not four capitals or digits",
        );
    }
    let issues = pack_issues(vocabulary, "code = \"AUTO\"", "code = \"BATT\"");
    assert_one(
        &issues,
        "industry automotive: code `BATT` is `secondary_battery`'s too",
    );
}

#[test]
fn the_weakest_grade_stands_for_several_facts() {
    let pack = pack();
    let ids = ["F-0002".to_owned(), "F-0001".to_owned()];
    assert_eq!(pack.weakest_grade(&ids), Some(Grade::B));
    assert_eq!(pack.weakest_grade(&["F-0009".to_owned()]), None);
}

const SPEC: &str = r#"
schema = 1
industry = "secondary_battery"
robots = 50
seed = 7

[geometry.aisle_clearance]
value = 0.5
unit = "m"
basis = { fact = ["F-0002"] }

[geometry.roll_carrier_length]
value = 1.8
unit = "m"
basis = { testimony = "M-01" }

[geometry.lane_pair_spacing]
value = 4.0
unit = "m"
basis = { assumption = "A-001" }

[values.passing_factor]
range = { min = 2.78, max = 5.2 }
unit = "ratio"
basis = { fact = ["F-0003", "F-0002"] }

[values.forklift_sweep]
value = 2.88
unit = "m"
basis = { fact = ["F-0001"] }

[[test_element]]
element = "speed_door"
purpose = "One robot at a time on either side of a door the door protocol opens."
values = { opening_width = { value = 2.4, unit = "m" } }
"#;

/// The issues of the fixture spec with `from` replaced by `to`.
fn spec_issues(from: &str, to: &str) -> Vec<String> {
    assert!(SPEC.contains(from), "the spec fixture has no `{from}`");
    SiteSpec::parse(&SPEC.replacen(from, to, 1), &pack())
        .unwrap_err()
        .iter()
        .map(ToString::to_string)
        .collect()
}

#[test]
fn a_spec_reads_and_counts_what_it_rests_on() {
    let (spec, report) = SiteSpec::parse(SPEC, &pack()).unwrap();
    assert_eq!(spec.robots, 50);
    assert_eq!(report.site_values(), 5);
    assert_eq!(report.by_basis[&BasisClass::Fact(Grade::A)], 1);
    assert_eq!(report.by_basis[&BasisClass::Fact(Grade::B)], 1);
    // The passing factor rests on an estimated fact and a grade A one: the weaker counts.
    assert_eq!(report.by_basis[&BasisClass::Fact(Grade::Estimated)], 1);
    assert_eq!(report.by_basis[&BasisClass::Testimony], 1);
    assert_eq!(report.by_basis[&BasisClass::Assumption], 1);
    assert_eq!(report.test_elements, 1);
    assert!((report.assumed_share() - 0.2).abs() < 1e-12);
}

#[test]
fn a_spec_value_without_a_basis_does_not_parse() {
    assert_one(
        &spec_issues("basis = { fact = [\"F-0001\"] }\n", "\n"),
        "missing field `basis`",
    );
}

#[test]
fn a_fact_basis_lists_a_fact() {
    assert_one(
        &spec_issues("basis = { fact = [\"F-0001\"] }", "basis = { fact = [] }"),
        "`basis.fact` lists no fact",
    );
}

#[test]
fn a_basis_names_a_record_the_pack_holds() {
    assert_one(
        &spec_issues("fact = [\"F-0001\"]", "fact = [\"F-0099\"]"),
        "fact `F-0099` is not in the pack",
    );
    assert_one(
        &spec_issues("testimony = \"M-01\"", "testimony = \"M-02\""),
        "testimony `M-02` is not in the pack",
    );
    assert_one(
        &spec_issues("assumption = \"A-001\"", "assumption = \"A-002\""),
        "assumption `A-002` is not in the pack",
    );
}

#[test]
fn geometry_rests_on_grade_a_testimony_or_an_assumption() {
    let issues = spec_issues("[values.forklift_sweep]", "[geometry.forklift_sweep]");
    assert_one(&issues, "geometry rests on a grade B fact");
    let issues = spec_issues("[values.passing_factor]", "[geometry.passing_factor]");
    assert_one(&issues, "geometry rests on a grade Estimated fact");
}

#[test]
fn a_record_for_another_site_is_refused() {
    assert_one(
        &spec_issues("fact = [\"F-0001\"]", "fact = [\"F-0004\"]"),
        "`F-0004` holds for [\"automotive\"], not `secondary_battery`",
    );
    let text = SPEC.replacen("industry = \"secondary_battery\"", "industry = \"automotive\"", 1)
        .replacen("[geometry.lane_pair_spacing]\nvalue = 4.0\nunit = \"m\"\nbasis = { assumption = \"A-001\" }\n", "", 1)
        .replacen("basis = { fact = [\"F-0003\", \"F-0002\"] }", "basis = { fact = [\"F-0002\"] }", 1)
        .replacen("robots = 50", "robots = 120", 1)
        .replacen("fact = [\"F-0001\"]", "fact = [\"F-0004\"]", 1);
    let issues: Vec<String> = SiteSpec::parse(&text, &pack())
        .unwrap_err()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_one(&issues, "`F-0004` holds for 50 – 100 robots, not 120");
}

#[test]
fn a_spec_names_its_schema_industry_and_fleet() {
    assert_one(&spec_issues("schema = 1", "schema = 3"), "schema 3");
    assert_one(&spec_issues("robots = 50", "robots = 0"), "`robots` is 0");
    let issues = spec_issues("industry = \"secondary_battery\"", "industry = \"glass\"");
    assert!(
        issues
            .iter()
            .any(|i| i.contains("industry `glass` is not in the vocabulary")),
        "{issues:#?}"
    );
}

#[test]
fn a_name_is_snake_case_and_in_one_section() {
    assert_one(
        &spec_issues("[values.forklift_sweep]", "[values.ForkliftSweep]"),
        "values.ForkliftSweep: the name is not snake_case",
    );
    assert_one(
        &spec_issues(
            "[values.forklift_sweep]\nvalue = 2.88",
            "[values.aisle_clearance]\nvalue = 2.88",
        ),
        "both geometry and a value",
    );
}

#[test]
fn a_spec_value_has_a_number_and_a_unit() {
    assert_one(
        &spec_issues(
            "[values.forklift_sweep]\nvalue = 2.88\n",
            "[values.forklift_sweep]\n",
        ),
        "no `value` or `range`",
    );
    assert_one(
        &spec_issues("value = 2.88\nunit = \"m\"", "value = 2.88\nunit = \"\""),
        "a value without a `unit`",
    );
}

#[test]
fn a_test_element_says_what_it_exercises() {
    assert_one(
        &spec_issues(
            "purpose = \"One robot at a time on either side of a door the door protocol opens.\"",
            "purpose = \" \"",
        ),
        "`purpose` is empty",
    );
    assert_one(
        &spec_issues(
            "opening_width = { value = 2.4, unit = \"m\" }",
            "opening_width = { unit = \"m\" }",
        ),
        "test_element[0].values.opening_width: no `value` or `range`",
    );
}

#[test]
fn the_fixture_catalogue_reads_whole() {
    let pack = pack();
    assert_eq!(pack.robots["roll_lift"].values.len(), 3);
    assert_eq!(pack.equipment.len(), 1);
    assert_eq!(pack.site_types.len(), 1);
    assert_eq!(pack.test_elements.len(), 2);
}

#[test]
fn an_archetype_carries_its_outline() {
    let issues = pack_issues(
        robots,
        "values.width = { value = 1.2, unit = \"m\", basis = { assumption = \"A-005\" } }
",
        "",
    );
    assert_one(&issues, "robot roll_lift: no `width` value");
    let issues = pack_issues(
        equipment,
        "values.depth = { value = 4.0, unit = \"m\", basis = { assumption = \"A-001\" } }
",
        "",
    );
    assert_one(&issues, "equipment vacuum_oven: no `depth` value");
}

/// The outline feeds the promotion gate's geometry; a payload does not.
#[test]
fn an_archetype_outline_takes_the_geometry_rule() {
    let issues = pack_issues(
        robots,
        "values.width = { value = 1.2, unit = \"m\", basis = { assumption = \"A-005\" } }",
        "values.width = { value = 2.88, unit = \"m\", basis = { fact = [\"F-0001\"] } }",
    );
    assert_one(
        &issues,
        "robot roll_lift.values.width: geometry rests on a grade B fact",
    );
}

#[test]
fn an_archetype_value_rests_on_a_record_the_pack_holds() {
    assert_one(
        &pack_issues(robots, "fact = [\"F-0001\"]", "fact = [\"F-0099\"]"),
        "robot roll_lift.values.payload: fact `F-0099` is not in the pack",
    );
}

#[test]
fn equipment_belongs_to_an_industry_and_its_process_areas() {
    assert_one(
        &pack_issues(
            equipment,
            "industry = [\"secondary_battery\"]
process_area",
            "industry = []
process_area",
        ),
        "`industry` names none",
    );
    assert_one(
        &pack_issues(
            equipment,
            "process_area = [\"electrode\"]",
            "process_area = [\"body_shop\"]",
        ),
        "belongs to `automotive`",
    );
}

#[test]
fn a_catalogue_id_is_snake_case() {
    assert_one(
        &pack_issues(robots, "id = \"roll_lift\"", "id = \"RollLift\""),
        "robot RollLift: the id is not snake_case ASCII",
    );
}

/// What a seed names in the product is English; the pack's own word stays
/// in `name`.
#[test]
fn an_archetype_label_is_printable_ascii() {
    assert_one(
        &pack_issues(
            robots,
            "label = \"Roll lift carrier\"",
            "label = \"롤 운반 리프트\"",
        ),
        "robot roll_lift: `label` is not printable ASCII",
    );
    assert_one(
        &pack_issues(equipment, "label = \"Vacuum oven\"", "label = \" \""),
        "equipment vacuum_oven: `label` is empty",
    );
}

#[test]
fn a_site_type_names_test_elements_and_grounds_the_pack_holds() {
    assert_one(
        &pack_issues(
            site_types,
            "test_elements = [\"speed_door\"]",
            "test_elements = [\"moat\"]",
        ),
        "test element `moat` is not in the catalogue",
    );
    assert_one(
        &pack_issues(
            site_types,
            "grounds = [\"F-0003\"]",
            "grounds = [\"F-0099\"]",
        ),
        "ground `F-0099` is not a record of the pack",
    );
}

#[test]
fn a_test_element_sites_show_names_its_grounds() {
    assert_one(
        &pack_issues(
            test_elements,
            "grounds = [\"M-01\"]
",
            "",
        ),
        "a site fact names the records that show it",
    );
}

#[test]
fn a_spec_places_only_catalogued_test_elements() {
    assert_one(
        &spec_issues("element = \"speed_door\"", "element = \"moat\""),
        "`moat` is not a test element of the catalogue",
    );
}

#[test]
fn a_value_lies_within_the_records_it_cites() {
    assert_one(
        &spec_issues(
            "[geometry.lane_pair_spacing]\nvalue = 4.0",
            "[geometry.lane_pair_spacing]\nvalue = 4.5",
        ),
        "geometry.lane_pair_spacing: 4.5 – 4.5 m lies outside 4 – 4",
    );
    // A record in another unit is something the value was worked out from.
    let (_, report) = SiteSpec::parse(SPEC, &pack()).unwrap();
    assert_eq!(report.by_basis[&BasisClass::Fact(Grade::Estimated)], 1);
}

#[test]
fn an_equipment_code_is_three_capitals_or_digits() {
    assert_one(
        &pack_issues(equipment, "code = \"OVN\"", "code = \"ovn\""),
        "equipment vacuum_oven: `code` is not three capitals or digits",
    );
    assert_one(
        &pack_issues(equipment, "code = \"OVN\"", "code = \"OV\""),
        "`code` is not three capitals or digits",
    );
}

#[test]
fn a_robot_code_is_two_capitals_or_digits() {
    assert_one(
        &pack_issues(robots, "code = \"RL\"", "code = \"rl\""),
        "robot roll_lift: `code` is not two capitals or digits",
    );
    assert_one(
        &pack_issues(robots, "code = \"RL\"", "code = \"RLT\""),
        "`code` is not two capitals or digits",
    );
}
