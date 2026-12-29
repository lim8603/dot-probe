use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::background::draw;
use super::bundle::{ModelRow, bundle, drive_jerk, field_front_margin, stand_decel};
use super::knowledge::KnowledgePack;
use super::layout::{Params, PlacedKind, Site, lay_out};
use super::net::{EdgeKind, dist, xy};
use super::orders::{OrderRule, ScheduleFile, exit_loads, orders, with_transfers};
use super::overlay::{LAYOUT_CHECKS, judge, overlay};
use super::render::{Sheet, sheet_svg};
use super::spec::SiteSpec;
use crate::entities::gate_catalog::CheckStatus;

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn pack() -> KnowledgePack {
    KnowledgePack::load(&repository().join("data/site_knowledge")).unwrap_or_else(|issues| {
        panic!(
            "{}",
            issues
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n")
        )
    })
}

fn battery_50() -> (SiteSpec, Site, KnowledgePack) {
    battery(50)
}

/// The battery spec run by `robots` robots, nothing else changed.
fn battery(robots: u32) -> (SiteSpec, Site, KnowledgePack) {
    let text = std::fs::read_to_string(repository().join("data/reference_seeds/BATT-50.toml"))
        .unwrap()
        .replacen("\nrobots = 50\n", &format!("\nrobots = {robots}\n"), 1);
    site_from(&text)
}

/// The 300-robot spec laid out as three bays of a hundred robots at 450 m2 a
/// robot: the shape the bay tests read. The reference spec itself runs five
/// bays of sixty at 675 m2 ([`the_reference_300_robot_spec_lays_out_five_bays_the_gate_passes`]).
fn battery_bays() -> (SiteSpec, Site, KnowledgePack) {
    site_from(&three_bays_text())
}

/// The text of [`battery_bays`]'s spec.
fn three_bays_text() -> String {
    let text =
        std::fs::read_to_string(repository().join("data/reference_seeds/BATT-300.toml")).unwrap();
    let swap = |text: String, from: &str, to: &str| {
        assert!(text.contains(from), "the reference spec carries `{from}`");
        text.replacen(from, to, 1)
    };
    let text = swap(
        text,
        "area_per_robot = { value = 675, unit = \"m2/robot\", basis = { assumption = \"A-163\" } }",
        "area_per_robot = { value = 450, unit = \"m2/robot\", basis = { assumption = \"A-001\" } }",
    );
    swap(
        text,
        "bay_robots = { value = 67, unit = \"robot\", basis = { assumption = \"A-164\" } }",
        "bay_robots = { value = 100, unit = \"robot\", basis = { assumption = \"A-160\" } }",
    )
}

fn site_from(text: &str) -> (SiteSpec, Site, KnowledgePack) {
    let pack = pack();
    let (spec, _) = SiteSpec::parse(text, &pack).unwrap_or_else(|issues| {
        panic!(
            "{}",
            issues
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n")
        )
    });
    let site = lay_out(&spec, &pack).unwrap_or_else(|issues| {
        panic!(
            "{}",
            issues
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n")
        )
    });
    (spec, site, pack)
}

/// Set `PROBE_SEED_OUT` to a folder to keep the overlay and the drawing.
#[test]
fn the_battery_spec_lays_out_a_site_the_gate_passes() {
    let (spec, site, _) = battery_50();
    let doc = overlay(&site);
    let background = draw(&site, Params::read(&spec).unwrap().frame()).unwrap();
    if let Some(dir) = std::env::var_os("PROBE_SEED_OUT") {
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("overlay.json"),
            serde_json::to_string_pretty(&doc).unwrap(),
        )
        .unwrap();
        std::fs::write(
            dir.join("layout.svg"),
            sheet_svg(&site, "BATT-50", Sheet::Layout, None),
        )
        .unwrap();
        std::fs::write(dir.join("background.dxf"), &background.dxf).unwrap();
        for (name, sheet) in [
            ("background.svg", Sheet::Background),
            ("final.svg", Sheet::Final),
        ] {
            std::fs::write(
                dir.join(name),
                sheet_svg(&site, "BATT-50", sheet, Some(&background)),
            )
            .unwrap();
        }
        std::fs::write(
            dir.join("notes.txt"),
            site.notes
                .iter()
                .chain(&site.warnings)
                .cloned()
                .collect::<Vec<_>>()
                .join("\n"),
        )
        .unwrap();
    }
    let verdict = judge(
        &site,
        &doc,
        0.3,
        Some(&background.walls),
        &spec.payloads,
        field_front_margin(&spec),
    );
    assert!(
        verdict.defects().is_empty(),
        "{}",
        verdict.defects().join("\n")
    );
    // Every layout check judged it: a skipped check would pass unseen.
    assert_eq!(verdict.checks.len(), LAYOUT_CHECKS.len());
    for check in &verdict.checks {
        assert_eq!(
            check.status,
            CheckStatus::Passed,
            "{}: {:?}",
            check.key,
            check.detail
        );
    }
    assert!(background.columns > 0, "no column stands");
    // The outer wall's two faces, four sides each, and four per column. The
    // shipping conveyor opens the east side: each face's east side splits in
    // two, and the opening has a jamb at each edge.
    let exits = site
        .equipment
        .iter()
        .filter(|e| e.kind == PlacedKind::Exit)
        .count();
    assert_eq!(exits, 1);
    assert_eq!(
        background.walls.len(),
        8 + 4 * exits + 4 * background.columns
    );
    assert!(site.warnings.is_empty(), "{}", site.warnings.join("\n"));
    let robots: usize = site.models.iter().map(|m| m.count).sum();
    assert_eq!(robots, 50);
    assert_eq!(site.waits, 50);
    assert_eq!(site.chargers, 15);
}

#[test]
fn the_same_spec_lays_out_the_same_bytes() {
    let (spec, site, pack) = battery_50();
    let again = lay_out(&spec, &pack).unwrap();
    assert_eq!(
        serde_json::to_string(&overlay(&site)).unwrap(),
        serde_json::to_string(&overlay(&again)).unwrap()
    );
    assert_eq!(
        sheet_svg(&site, "a", Sheet::Layout, None),
        sheet_svg(&again, "a", Sheet::Layout, None)
    );
    let frame = Params::read(&spec).unwrap().frame();
    assert_eq!(
        draw(&site, frame).unwrap().dxf,
        draw(&again, frame).unwrap().dxf
    );
}

/// Larger fleets move the aisles of one zone against its neighbour's; where
/// two zones' lanes end on the cross aisle between them, they still stand a
/// stop apart there.
#[test]
fn every_stop_on_a_lane_keeps_the_stop_distance_at_any_fleet_size() {
    for robots in [100, 200, 300] {
        let (_, site, _) = battery(robots);
        let short: Vec<String> = site
            .graph
            .links
            .iter()
            .filter(|(_, e)| matches!(e.kind, EdgeKind::Lane(_)))
            .filter(|((a, b), _)| dist(*a, *b) < site.min_link - 1e-6)
            .map(|((a, b), _)| format!("{:?} – {:?}", xy(*a), xy(*b)))
            .collect();
        assert!(
            short.is_empty(),
            "{robots} robots: lane links under {} m: {short:?}",
            site.min_link
        );
    }
}

/// The same spec run by more robots lays out a site the gate passes too.
#[test]
fn the_battery_spec_passes_the_gate_at_any_fleet_size() {
    for robots in [100, 200, 300] {
        let (spec, site, _) = battery(robots);
        let doc = overlay(&site);
        let background = draw(&site, Params::read(&spec).unwrap().frame()).unwrap();
        let verdict = judge(
            &site,
            &doc,
            0.3,
            Some(&background.walls),
            &spec.payloads,
            field_front_margin(&spec),
        );
        assert!(
            verdict.defects().is_empty(),
            "{robots} robots:\n{}",
            verdict.defects().join("\n")
        );
        assert_eq!(verdict.checks.len(), LAYOUT_CHECKS.len());
        for check in &verdict.checks {
            assert_eq!(
                check.status,
                CheckStatus::Passed,
                "{robots} robots, {}: {:?}",
                check.key,
                check.detail
            );
        }
    }
}

/// The bundle and the overlay name the same placements, ports and robots.
#[test]
fn the_bundle_puts_in_what_the_overlay_places() {
    let (spec, site, pack) = battery_50();
    let doc = overlay(&site);
    let seed = bundle("battery", &spec, &pack, &site, ("o.json", "b.dxf")).unwrap();
    let placements: BTreeMap<&str, &str> = doc["equipments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["id"].as_str().unwrap(),
                e["equipment_id"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(placements.len(), seed.equipment.len());
    for unit in &seed.equipment {
        assert_eq!(
            placements[unit.placement.as_str()],
            unit.stand_in,
            "{}",
            unit.name
        );
        let ports: Vec<&str> = doc["ports"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["equip_id"] == unit.placement.as_str())
            .map(|p| p["equipment_port_id"].as_str().unwrap())
            .collect();
        let keys: Vec<&str> = unit.ports.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ports, keys, "{}", unit.name);
        assert!(
            seed.equipment_types
                .iter()
                .any(|t| t.name == unit.equipment_type),
            "{}",
            unit.name
        );
    }
    assert_eq!(seed.robots.len(), 50);
    let serials: BTreeSet<&str> = seed.robots.iter().map(|r| r.serial.as_str()).collect();
    assert_eq!(serials.len(), 50, "serials are unique");
    let starts: BTreeSet<&str> = seed.robots.iter().map(|r| r.node.as_str()).collect();
    assert_eq!(starts.len(), 50, "one robot per wait spot");
    for r in &seed.robots {
        assert!(
            seed.robot_models.iter().any(|m| m.name == r.model),
            "{}",
            r.serial
        );
    }
}

/// A seed's chargers list every model of the seed, by the stand-in the loader
/// swaps for the model's id: a list naming fewer would leave robots uncharged.
#[test]
fn every_charger_type_lists_every_model_of_the_seed() {
    let (spec, site, pack) = battery_50();
    let seed = bundle("battery-50", &spec, &pack, &site, ("o.json", "b.dxf")).unwrap();
    let every: Vec<&str> = seed
        .robot_models
        .iter()
        .map(|m| m.stand_in.as_str())
        .collect();
    let chargers: Vec<_> = seed
        .equipment_types
        .iter()
        .filter(|t| t.body["kind"] == "Charger")
        .collect();
    assert!(!chargers.is_empty());
    for t in chargers {
        assert_eq!(
            t.body["spec"]["charge_models"],
            serde_json::json!(every),
            "{}",
            t.name
        );
    }
}

/// Seeds share the site's robots, models and payloads: a robot's serial is its
/// model's code and its number in the model, the same in every seed, so a
/// larger seed runs a smaller one's robots and more; no name carries the seed.
#[test]
fn seeds_share_their_robots_models_and_payloads() {
    let (spec, site, pack) = battery_50();
    let small = bundle("battery-50", &spec, &pack, &site, ("o.json", "b.dxf")).unwrap();
    let (spec, site, pack) = battery(100);
    let large = bundle("battery-100", &spec, &pack, &site, ("o.json", "b.dxf")).unwrap();
    let robots = |b: &super::bundle::Bundle| -> BTreeSet<(String, String)> {
        b.robots
            .iter()
            .map(|r| (r.serial.clone(), r.model.clone()))
            .collect()
    };
    assert!(robots(&small).is_subset(&robots(&large)));
    assert!(robots(&small).contains(&("RL-001".to_owned(), "roll_lift".to_owned())));
    for r in &large.robots {
        let code = &pack.robots[&r.model].code;
        assert!(r.serial.starts_with(&format!("{code}-")), "{}", r.serial);
    }
    let names = |b: &super::bundle::Bundle| -> BTreeSet<String> {
        b.robot_models
            .iter()
            .map(|m| m.name.clone())
            .chain(b.payloads.iter().map(|p| p.name.clone()))
            .collect()
    };
    assert_eq!(names(&small), names(&large));
    assert!(
        names(&small).iter().all(|n| !n.contains("battery")),
        "{:?}",
        names(&small)
    );
}

/// Every wait spot lists the models that work its zone by their stand-ins, and
/// every robot starts on a spot that lists its model, so no robot is sent to
/// another wait node as the seed starts. See ADR-104.
#[test]
fn every_wait_spot_lists_the_models_of_its_zone() {
    let (spec, site, pack) = battery_50();
    let seed = bundle("battery", &spec, &pack, &site, ("o.json", "b.dxf")).unwrap();
    let doc = overlay(&site);
    let lists: BTreeMap<&str, Vec<&str>> = doc["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["service_point"] == true)
        .map(|n| {
            let models = n["wait_models"]
                .as_array()
                .map(|ids| ids.iter().filter_map(|id| id.as_str()).collect())
                .unwrap_or_default();
            (n["id"].as_str().unwrap(), models)
        })
        .collect();
    assert_eq!(lists.len(), 50);
    let stand_ins: BTreeSet<&str> = seed
        .robot_models
        .iter()
        .map(|m| m.stand_in.as_str())
        .collect();
    for (spot, models) in &lists {
        assert!(!models.is_empty(), "{spot} lists no model");
        assert!(
            models.iter().all(|m| stand_ins.contains(m)),
            "{spot}: {models:?}"
        );
    }
    for r in &seed.robots {
        let model = seed
            .robot_models
            .iter()
            .find(|m| m.name == r.model)
            .unwrap();
        assert!(
            lists[r.node.as_str()].contains(&model.stand_in.as_str()),
            "{} starts on {}, which does not list its model",
            r.serial,
            r.node
        );
    }
}

/// Every payload the seed declares has a weight and a model whose slot takes it and
/// which bears it, and every model's slot names only declared payloads: the fleet
/// gives a payload's work only to such a robot.
#[test]
fn every_payload_has_a_model_that_takes_it() {
    let (spec, site, pack) = battery_50();
    let seed = bundle("battery", &spec, &pack, &site, ("o.json", "b.dxf")).unwrap();
    assert!(!seed.payloads.is_empty());
    let declared: BTreeSet<&str> = seed.payloads.iter().map(|p| p.name.as_str()).collect();
    for p in &seed.payloads {
        let weight = p.body["weight_kg"].as_f64().unwrap();
        assert!(weight > 0.0, "{}", p.name);
        let bears = |m: &ModelRow| m.body["max_payload_kg"].as_f64().unwrap() >= weight;
        assert!(
            seed.robot_models
                .iter()
                .any(|m| m.payloads.contains(&p.name) && bears(m)),
            "{} has no model",
            p.name
        );
    }
    for m in &seed.robot_models {
        assert!(!m.payloads.is_empty(), "{} takes nothing", m.name);
        for name in &m.payloads {
            assert!(declared.contains(name.as_str()), "{}: {name}", m.name);
        }
    }
}

/// Every robot names a drive simulator model that is there, so the roster the
/// loader writes runs the whole fleet.
#[test]
fn every_robot_runs_a_simulator_model_that_exists() {
    let (spec, site, pack) = battery_50();
    let seed = bundle("battery", &spec, &pack, &site, ("o.json", "b.dxf")).unwrap();
    for r in &seed.robots {
        let file = r
            .sim_model
            .as_deref()
            .unwrap_or_else(|| panic!("{}", r.serial));
        assert!(
            repository().join("deploy/robot-sim").join(file).is_file(),
            "{}: no deploy/robot-sim/{file}",
            r.serial
        );
    }
}

/// Every model declares the conduit channel, so the fleet connects the seed's
/// robots from the roster Solution hands it rather than from a dev override.
#[test]
fn every_model_declares_the_conduit_channel() {
    let (spec, site, pack) = battery_50();
    let seed = bundle("battery", &spec, &pack, &site, ("o.json", "b.dxf")).unwrap();
    for m in &seed.robot_models {
        let caps = m.body["capabilities"].as_array().unwrap();
        assert!(caps.iter().any(|c| c == "conduit"), "{}: {caps:?}", m.name);
    }
}

/// No two zones lie on one square: a robot standing there would hold both and
/// wait for both.
#[test]
fn no_two_zones_lie_on_one_square() {
    let (_, site, _) = battery_50();
    for (i, a) in site.zones.iter().enumerate() {
        for b in &site.zones[i + 1..] {
            let same = a
                .rect
                .iter()
                .zip(&b.rect)
                .all(|(x, y)| (x - y).abs() < 1e-6);
            assert!(!same, "{} and {} lie on one square", a.id, b.id);
        }
    }
}

/// Every model carries the stance its tipping limit is worked out from, so the
/// gate's `model_tipping_computable` passes and a loaded robot drives by it.
#[test]
fn every_model_carries_its_stance() {
    let (spec, site, pack) = battery_50();
    let seed = bundle("battery", &spec, &pack, &site, ("o.json", "b.dxf")).unwrap();
    for m in &seed.robot_models {
        let mm = |key: &str| m.body[key].as_i64().unwrap_or(0);
        assert!(mm("support_width_mm") > 0, "{}", m.name);
        assert!(
            mm("support_width_mm") < mm("width_mm"),
            "{}: the track stands inside the body",
            m.name
        );
        assert!(mm("deck_height_mm") > 0, "{}", m.name);
        assert!(mm("body_cog_height_mm") > 0, "{}", m.name);
    }
}

/// Every model carries the stopping deceleration and the jerk the spec tunes it to,
/// and only those axes: the fleet hands them to the robot, the deceleration keeping
/// how far its fields reach ahead while it slows to stand within the spec's front
/// margin, the jerk its empty starts and stops an S-curve.
#[test]
fn every_model_is_tuned_to_the_specs_stopping_deceleration_and_jerk() {
    let (spec, site, pack) = battery_50();
    let decel = stand_decel(&spec).expect("the spec tunes the stopping deceleration");
    let jerk = drive_jerk(&spec).expect("the spec tunes the jerk");
    assert!(decel > 0.0 && jerk > 0.0);
    let seed = bundle("battery", &spec, &pack, &site, ("o.json", "b.dxf")).unwrap();
    for m in &seed.robot_models {
        assert_eq!(
            m.body["drive_profile"],
            serde_json::json!({ "decel_mps2": decel, "jerk_mps3": jerk }),
            "{}",
            m.name
        );
    }
}

/// Every rule picks up and sets down at a port the overlay places, names a
/// payload the solution declares that a model takes, and fires about every
/// period; the two flow steps no model carries at both ends are left out.
#[test]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "periods of minutes"
)]
fn the_orders_run_between_ports_the_overlay_places() {
    let (spec, site, pack) = battery_50();
    let doc = overlay(&site);
    let seed = bundle("battery", &spec, &pack, &site, ("o.json", "b.dxf")).unwrap();
    let found = orders(&spec, &site).unwrap();
    let ports: BTreeSet<&str> = doc["ports"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    assert_eq!(found.rules.len(), 32);
    let names: BTreeSet<&str> = found.rules.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names.len(), found.rules.len(), "one rule per pair of units");
    for rule in &found.rules {
        assert!(ports.contains(rule.origin.as_str()), "{}", rule.name);
        assert!(ports.contains(rule.destination.as_str()), "{}", rule.name);
        assert_ne!(rule.origin, rule.destination, "{}", rule.name);
        assert!(
            seed.robot_models
                .iter()
                .any(|m| m.payloads.contains(&rule.payload_type)),
            "{}: no model takes {}",
            rule.name,
            rule.payload_type
        );
        assert!(rule.period_secs > 0, "{}", rule.name);
        assert_eq!(
            rule.jitter_secs,
            (rule.period_secs as f64 * 0.2).round() as u64,
            "{}",
            rule.name
        );
    }
    assert_eq!(found.left_out.len(), 2, "{}", found.left_out.join("\n"));
    for step in [
        "vacuum_oven -> magazine_buffer_rack",
        "ocv_tester -> module_assembly_line",
    ] {
        assert!(
            found.left_out.iter().any(|l| l.contains(step)),
            "{step} is not left out"
        );
    }
}

/// A model's rules fire often enough to keep its share of robots busy, each
/// order taking the assumed time: `period = rules · duration / (robots · utilization)`.
#[test]
#[allow(
    clippy::cast_precision_loss,
    reason = "periods of minutes and fleets of a few hundred robots"
)]
fn a_models_rules_keep_its_share_of_robots_busy() {
    let (spec, site, _) = battery_50();
    let found = orders(&spec, &site).unwrap();
    assert_eq!(found.loads.len(), site.models.len(), "every model has work");
    let mut rules = 0;
    for load in &found.loads {
        let expected = load.rules as f64 * 300.0 / (load.robots as f64 * 0.7);
        assert!(
            (load.period_secs as f64 - expected).abs() <= 0.5,
            "{}: {} s against {expected:.1} s",
            load.robot,
            load.period_secs
        );
        rules += load.rules;
    }
    assert_eq!(rules, found.rules.len());
}

/// The rules serialise with the fields the order simulator's schedule file
/// reads, and nothing it would refuse.
#[test]
fn the_orders_read_as_the_order_simulators_schedule() {
    let (spec, site, _) = battery_50();
    let found = orders(&spec, &site).unwrap();
    let file = serde_json::to_value(ScheduleFile {
        orders: found.rules,
    })
    .unwrap();
    for rule in file["orders"].as_array().unwrap() {
        let keys: BTreeSet<&str> = rule
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            BTreeSet::from([
                "name",
                "origin",
                "destination",
                "payload_type",
                "period_secs",
                "jitter_secs"
            ])
        );
    }
}

/// The transfer schedule is the same rules in the same order at the same pace,
/// each picking up at its origin and setting down at its destination.
#[test]
fn the_transfer_orders_pick_at_the_origin_and_drop_at_the_destination() {
    let (spec, site, _) = battery_50();
    let found = orders(&spec, &site).unwrap();
    let transfers = with_transfers(&found.rules);
    assert_eq!(transfers.len(), found.rules.len());
    for (moves, transfer) in found.rules.iter().zip(&transfers) {
        assert!(moves.steps.is_empty());
        assert_eq!(
            OrderRule {
                steps: Vec::new(),
                ..transfer.clone()
            },
            *moves
        );
        let steps = serde_json::to_value(&transfer.steps).unwrap();
        assert_eq!(
            steps,
            serde_json::json!([
                {"kind": "pick", "target": moves.origin},
                {"kind": "drop", "target": moves.destination},
            ])
        );
    }
}

/// A flow step names equipment placed on the site and a payload of the spec.
#[test]
fn a_flow_names_placed_equipment_and_a_spec_payload() {
    let pack = pack();
    let text =
        std::fs::read_to_string(repository().join("data/reference_seeds/BATT-50.toml")).unwrap();
    let issues = |from: &str, to: &str| -> Vec<String> {
        assert!(text.contains(from), "the spec has no `{from}`");
        SiteSpec::parse(&text.replacen(from, to, 1), &pack)
            .unwrap_err()
            .iter()
            .map(ToString::to_string)
            .collect()
    };
    let unplaced = issues("to = \"roll_stocker\"", "to = \"floor_storage_block\"");
    assert!(
        unplaced
            .iter()
            .any(|i| i.contains("`floor_storage_block` is not placed on this site")),
        "{unplaced:?}"
    );
    let unknown = issues("payload = \"kit_cart\"\nbasis", "payload = \"drum\"\nbasis");
    assert!(
        unknown
            .iter()
            .any(|i| i.contains("payload `drum` is not in the spec")),
        "{unknown:?}"
    );
}

/// How large the drive shadow's link stretch table is on the 50-robot site
/// and how long it takes, beside the node pair table it is worked out with.
/// Run with `--ignored --nocapture`.
#[test]
#[ignore = "measurement, prints the table's size and time"]
fn the_link_stretch_table_on_the_battery_site() {
    use crate::entities::gate_checks::Layout;
    use probe_world::{
        ModelOutline, SiteLink, SiteNode, interfering_link_spans, interfering_pairs,
    };

    let (spec, site, _) = battery_50();
    let doc = overlay(&site);
    let layout = Layout::read(doc.as_object().unwrap());
    let side_m = 0.3;
    let front = field_front_margin(&spec).unwrap_or(side_m);
    let models: Vec<ModelOutline> = site
        .models
        .iter()
        .map(|m| ModelOutline {
            id: m.name.clone(),
            length_m: m.length,
            width_m: m.width,
            side_margin_m: side_m,
            front_margin_m: front,
            turns_on_spot: true,
        })
        .collect();
    let nodes: Vec<SiteNode<'_>> = layout
        .nodes
        .iter()
        .filter_map(|(&id, pos)| {
            let [x, y] = (*pos)?;
            Some(SiteNode {
                id,
                x,
                y,
                stands: true,
                turns: true,
            })
        })
        .collect();
    let links: Vec<SiteLink<'_>> = layout
        .links
        .iter()
        .map(|l| SiteLink {
            from: l.from,
            to: l.to,
            curve: l.curve.as_ref(),
            drive: l.drive.unwrap_or_default(),
        })
        .collect();
    let started = std::time::Instant::now();
    let pairs = interfering_pairs(&nodes, &links, &models, |_, _| true);
    let pairs_ms = started.elapsed().as_secs_f64() * 1000.0;
    let started = std::time::Instant::now();
    let spans = interfering_link_spans(&nodes, &links, &models, |_, _| true);
    let spans_ms = started.elapsed().as_secs_f64() * 1000.0;
    let linked: BTreeSet<(&str, &str)> = spans
        .iter()
        .map(|s| (s.a.0.as_str(), s.a.1.as_str()))
        .chain(spans.iter().map(|s| (s.b.0.as_str(), s.b.1.as_str())))
        .collect();
    println!(
        "models {} · nodes {} · links {} · node pairs {} in {pairs_ms:.1} ms · link stretches {} \
         over {} links in {spans_ms:.1} ms",
        models.len(),
        nodes.len(),
        links.len(),
        pairs.len(),
        spans.len(),
        linked.len()
    );
    assert!(!spans.is_empty());
}

/// Which nodes each charger's contact interferes with on the battery site run
/// by 200 robots. A pair with a path node means a robot charging there holds
/// that aisle node from traffic for as long as it charges. Run with
/// `--ignored --nocapture`.
#[test]
#[ignore = "measurement, prints the chargers' interfering pairs"]
fn the_chargers_interfering_pairs_on_the_200_robot_battery_site() {
    use crate::entities::gate_checks::Layout;
    use probe_world::{ModelOutline, SiteLink, SiteNode, interfering_pairs};

    let (spec, site, _) = battery(200);
    let doc = overlay(&site);
    let layout = Layout::read(doc.as_object().unwrap());
    let side_m = 0.3;
    let front = field_front_margin(&spec).unwrap_or(side_m);
    let models: Vec<ModelOutline> = site
        .models
        .iter()
        .map(|m| ModelOutline {
            id: m.name.clone(),
            length_m: m.length,
            width_m: m.width,
            side_margin_m: side_m,
            front_margin_m: front,
            turns_on_spot: true,
        })
        .collect();
    let nodes: Vec<SiteNode<'_>> = layout
        .nodes
        .iter()
        .filter_map(|(&id, pos)| {
            let [x, y] = (*pos)?;
            Some(SiteNode {
                id,
                x,
                y,
                stands: true,
                turns: true,
            })
        })
        .collect();
    let links: Vec<SiteLink<'_>> = layout
        .links
        .iter()
        .map(|l| SiteLink {
            from: l.from,
            to: l.to,
            curve: l.curve.as_ref(),
            drive: l.drive.unwrap_or_default(),
        })
        .collect();
    let pairs = interfering_pairs(&nodes, &links, &models, |_, _| true);
    let charger = |id: &str| id.contains("-CHG-");
    let mut with_path: BTreeMap<String, Vec<(String, f64)>> = BTreeMap::new();
    let mut with_charger = 0;
    for p in &pairs {
        match (charger(&p.a), charger(&p.b)) {
            (true, true) => with_charger += 1,
            (true, false) => with_path
                .entry(p.a.clone())
                .or_default()
                .push((p.b.clone(), p.distance_m)),
            (false, true) => with_path
                .entry(p.b.clone())
                .or_default()
                .push((p.a.clone(), p.distance_m)),
            (false, false) => {}
        }
    }
    let contacts = nodes.iter().filter(|n| charger(n.id)).count();
    println!(
        "charger contacts {contacts} · paired with a path node {} · charger-charger pairs \
         {with_charger} · all pairs {}",
        with_path.len(),
        pairs.len()
    );
    for (contact, partners) in with_path.iter().take(12) {
        println!("  {contact}: {partners:?}");
    }
    // A robot driving an aisle link past a charger can reach a robot charging
    // there though the two nodes stand far enough apart.
    let spans = probe_world::interfering_link_nodes(&nodes, &links, &models, |_, _| true);
    let mut past: BTreeMap<&str, Vec<(&str, &str)>> = BTreeMap::new();
    for p in spans.iter().filter(|p| charger(&p.node)) {
        past.entry(p.node.as_str())
            .or_default()
            .push((p.from.as_str(), p.to.as_str()));
    }
    println!(
        "link-node pairs {} · charger contacts a link passes {} of {contacts}",
        spans.len(),
        past.len()
    );
    for (contact, links) in past.iter().take(12) {
        println!("  {contact}: {links:?}");
    }
}

/// A spec that names how many robots a bay holds lays out a process line per
/// that many robots, side by side, and the gate passes the whole site.
#[test]
fn a_spec_of_bays_lays_out_a_site_the_gate_passes() {
    let (spec, site, _) = battery_bays();
    assert_eq!(site.bays, 3);
    assert_gate_passes(&spec, &site);
}

/// The reference 300-robot spec lays out the 200-robot plant's lines, five of
/// them with sixty robots each, and the gate passes the whole site.
#[test]
fn the_reference_300_robot_spec_lays_out_five_bays_the_gate_passes() {
    let text =
        std::fs::read_to_string(repository().join("data/reference_seeds/BATT-300.toml")).unwrap();
    let (spec, site, _) = site_from(&text);
    assert_eq!(site.bays, 5);
    assert_gate_passes(&spec, &site);
}

/// The whole site `spec` laid out passes every layout check, with no defect
/// and no warning.
fn assert_gate_passes(spec: &SiteSpec, site: &Site) {
    let doc = overlay(site);
    let background = draw(site, Params::read(spec).unwrap().frame()).unwrap();
    let verdict = judge(
        site,
        &doc,
        0.3,
        Some(&background.walls),
        &spec.payloads,
        field_front_margin(spec),
    );
    assert!(
        verdict.defects().is_empty(),
        "{}",
        verdict.defects().join("\n")
    );
    assert_eq!(verdict.checks.len(), LAYOUT_CHECKS.len());
    for check in &verdict.checks {
        assert_eq!(
            check.status,
            CheckStatus::Passed,
            "{}: {:?}",
            check.key,
            check.detail
        );
    }
    assert!(site.warnings.is_empty(), "{}", site.warnings.join("\n"));
}

/// Every bay runs an even share of the fleet, each model in its proportion,
/// with the same equipment, chargers and wait spots, and every robot starts on
/// a wait spot of its own bay.
#[test]
fn the_fleet_splits_evenly_over_the_bays() {
    let (spec, site, pack) = battery_bays();
    assert_eq!(site.bays, 3);
    for bay in 0..site.bays {
        let robots: usize = site.models.iter().map(|m| m.bays[bay]).sum();
        assert_eq!(robots, 100, "bay {bay}");
    }
    for m in &site.models {
        assert_eq!(m.bays.iter().sum::<usize>(), m.count, "{}", m.robot);
        assert!(
            m.bays.iter().all(|&c| c == m.bays[0]),
            "{}: {:?}",
            m.robot,
            m.bays
        );
    }
    let in_bay = |bay: usize, charger: bool| {
        site.equipment
            .iter()
            .filter(|e| e.bay == bay && (e.kind == PlacedKind::Charger) == charger)
            .count()
    };
    for bay in 0..site.bays {
        assert!(in_bay(bay, false) > 0, "bay {bay} has no equipment");
        assert_eq!(
            in_bay(bay, false),
            in_bay(0, false),
            "bay {bay}'s equipment"
        );
        assert_eq!(in_bay(bay, true), 30, "bay {bay}'s chargers");
        let waits = site.wait_bays.values().filter(|&&b| b == bay).count();
        assert_eq!(waits, 100, "bay {bay}'s wait spots");
    }
    let seed = bundle("battery", &spec, &pack, &site, ("o.json", "b.dxf")).unwrap();
    for m in &site.models {
        let mut starts = vec![0; site.bays];
        for r in seed.robots.iter().filter(|r| r.model == m.robot) {
            starts[site.wait_bays[&r.node]] += 1;
        }
        assert_eq!(starts, m.bays, "{} starts by bay", m.robot);
    }
}

/// A bay is one process line: every order rule runs between two units of one
/// bay, and every bay has the same rules.
#[test]
fn every_order_rule_runs_within_one_bay() {
    let (spec, site, _) = battery_bays();
    let found = orders(&spec, &site).unwrap();
    let bay_of_port: BTreeMap<&str, usize> = site
        .equipment
        .iter()
        .flat_map(|e| e.ports.iter().map(move |p| (p.id.as_str(), e.bay)))
        .collect();
    let mut per_bay = vec![0; site.bays];
    for rule in &found.rules {
        let (from, to) = (
            bay_of_port[rule.origin.as_str()],
            bay_of_port[rule.destination.as_str()],
        );
        assert_eq!(from, to, "{} runs from bay {from} to bay {to}", rule.name);
        per_bay[from] += 1;
    }
    assert!(
        per_bay.iter().all(|&n| n > 0 && n == per_bay[0]),
        "rules by bay: {per_bay:?}"
    );
}

/// The bays share one network: cross aisles run on from each bay into the
/// next, both ways, and every node reaches every other.
#[test]
fn the_bays_share_one_network() {
    let (_, site, _) = battery_bays();
    let graph = &site.graph;
    let reach = |forward: bool| {
        let mut next: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for &(a, b) in graph.links.keys() {
            let (from, to) = if forward { (a, b) } else { (b, a) };
            next.entry(from).or_default().push(to);
        }
        let start = *graph.nodes.keys().next().unwrap();
        let mut seen = BTreeSet::from([start]);
        let mut stack = vec![start];
        while let Some(p) = stack.pop() {
            for &q in next.get(&p).into_iter().flatten() {
                if seen.insert(q) {
                    stack.push(q);
                }
            }
        }
        seen.len()
    };
    assert_eq!(reach(true), graph.nodes.len(), "not every node is reached");
    assert_eq!(
        reach(false),
        graph.nodes.len(),
        "not every node reaches back"
    );
    for bay in 1..site.bays {
        #[allow(clippy::cast_precision_loss, reason = "a handful of bays")]
        let edge = site.pitch * bay as f64;
        let across = |north: bool| {
            graph
                .links
                .iter()
                .filter(|(_, e)| matches!(e.kind, EdgeKind::Lane(_)))
                .filter(|((a, b), _)| {
                    let (a, b) = (xy(*a)[1], xy(*b)[1]);
                    a.min(b) < edge && edge < a.max(b) && (b > a) == north
                })
                .count()
        };
        assert!(across(true) > 0, "no lane runs north into bay {bay}");
        assert_eq!(
            across(true),
            across(false),
            "the aisles into bay {bay} are not pairs"
        );
    }
}

/// The first bay is the site its share of the fleet lays out alone: the same
/// equipment in the same places, with the same ports at the same nodes.
#[test]
fn the_first_bay_is_the_site_its_share_lays_out_alone() {
    let (_, bays, _) = battery_bays();
    let (_, alone, _) = battery(100);
    let units = |site: &Site| -> Vec<String> {
        site.equipment
            .iter()
            .filter(|e| e.bay == 0 && e.kind != PlacedKind::Charger)
            .map(|e| {
                let ports: Vec<_> = e.ports.iter().map(|p| (&p.id, xy(p.node))).collect();
                format!("{} {:?} {ports:?}", e.id, e.rect)
            })
            .collect()
    };
    assert_eq!(units(&bays), units(&alone));
}

/// A spec that names no bay lays the site out as one bay, as it always has.
#[test]
fn a_spec_without_bays_lays_out_one_bay() {
    let (_, site, _) = battery(300);
    assert_eq!(site.bays, 1);
    assert!(site.equipment.iter().all(|e| e.bay == 0));
    assert!(site.wait_bays.values().all(|&b| b == 0));
    assert_eq!(site.wait_bays.len(), 300);
    for m in &site.models {
        assert_eq!(m.bays, vec![m.count], "{}", m.robot);
    }
}

/// Junction zones closer than this on one lane are in a row (m).
const IN_A_ROW_M: f64 = 8.0;

/// Where a lane runs from one junction zone into the next, with no node
/// outside both between them, and pairs of zones in a row on a lane closer than
/// the shortest link or with no node half a link clear of both between them.
/// The fleet holds a robot bound for a zone on the node
/// that starts the link meeting it; where that node lies inside the zone before,
/// it asks for both zones at once, and zones in a row become one long junction.
fn junctions_without_a_node_between(site: &Site) -> Vec<String> {
    let zones: Vec<(&str, [f64; 4])> = site
        .zones
        .iter()
        .filter(|z| z.taxonomy == "route")
        .map(|z| (z.id.as_str(), z.rect))
        .collect();
    let inside = |p: [f64; 2], r: &[f64; 4]| {
        p[0] >= r[0] - 1e-6 && p[0] <= r[2] + 1e-6 && p[1] >= r[1] - 1e-6 && p[1] <= r[3] + 1e-6
    };
    // A lane link runs along an axis: it meets a rectangle where both spans overlap.
    let meets = |a: [f64; 2], b: [f64; 2], r: &[f64; 4]| {
        a[0].min(b[0]) <= r[2] + 1e-6
            && a[0].max(b[0]) >= r[0] - 1e-6
            && a[1].min(b[1]) <= r[3] + 1e-6
            && a[1].max(b[1]) >= r[1] - 1e-6
    };
    let lanes: Vec<([f64; 2], [f64; 2])> = site
        .graph
        .links
        .iter()
        .filter(|(_, e)| matches!(e.kind, EdgeKind::Lane(_)))
        .map(|((a, b), _)| (xy(*a), xy(*b)))
        .collect();
    let mut found = Vec::new();
    for &(a, b) in &lanes {
        for (from, r1) in zones.iter().filter(|(_, r)| inside(a, r)) {
            for (to, _) in zones
                .iter()
                .filter(|(id, r)| id != from && !inside(a, r) && meets(a, b, r))
            {
                found.push(format!(
                    "{from} -> {to}: {a:?} -> {b:?} starts inside {r1:?}"
                ));
            }
        }
    }
    for (i, (ia, a)) in zones.iter().enumerate() {
        for (ib, b) in &zones[i + 1..] {
            // `axis` 0: side by side along x, the lane horizontal; 1: along y.
            for axis in [0, 1] {
                let other = 1 - axis;
                let aligned = (a[other] - b[other]).abs() < 1e-6
                    && (a[other + 2] - b[other + 2]).abs() < 1e-6;
                if !aligned {
                    continue;
                }
                let (lo, hi) = if a[axis] < b[axis] {
                    (a[axis + 2], b[axis])
                } else {
                    (b[axis + 2], a[axis])
                };
                let gap = hi - lo;
                if !(0.0..IN_A_ROW_M).contains(&gap) {
                    continue;
                }
                let mut centres: Vec<f64> = lanes
                    .iter()
                    .filter(|(p, q)| {
                        (p[other] - q[other]).abs() < 1e-6
                            && p[other] > a[other]
                            && p[other] < a[other + 2]
                            && p[axis].min(q[axis]) <= hi + 1e-6
                            && p[axis].max(q[axis]) >= lo - 1e-6
                    })
                    .map(|(p, _)| p[other])
                    .collect();
                centres.sort_by(f64::total_cmp);
                centres.dedup_by(|p, q| (*p - *q).abs() < 1e-6);
                if centres.is_empty() {
                    continue;
                }
                if gap < site.min_link - 1e-6 {
                    found.push(format!("{ia} and {ib} stand {gap:.1} m apart on one lane"));
                }
                // A robot turning on the node keeps its body and side margin
                // out of both zones.
                let keep = site.min_link / 2.0;
                for line in centres {
                    let held = site.graph.nodes.keys().map(|&n| xy(n)).any(|n| {
                        (n[other] - line).abs() < 1e-6
                            && n[axis] >= lo + keep - 1e-6
                            && n[axis] <= hi - keep + 1e-6
                    });
                    if !held {
                        found.push(format!(
                            "{ia} and {ib}: no node on the lane at {line} keeps {keep:.2} m from both"
                        ));
                    }
                }
            }
        }
    }
    found
}

/// Two junction zones in a row on one lane leave a node outside both between
/// them, so a robot crossing one waits outside the next rather than inside the
/// first, at any fleet size and with bays.
#[test]
fn junctions_in_a_row_leave_a_node_between_them() {
    let mut sites: Vec<(String, Site)> = [50, 100, 200, 300]
        .into_iter()
        .map(|robots| (format!("{robots} robots"), battery(robots).1))
        .collect();
    sites.push(("three bays".to_owned(), battery_bays().1));
    let found: Vec<String> = sites
        .iter()
        .flat_map(|(name, site)| {
            junctions_without_a_node_between(site)
                .into_iter()
                .map(move |f| format!("{name}: {f}"))
        })
        .collect();
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// [`battery_bays`]'s spec with `edit` made to its text, parsed and laid out.
fn battery_bays_edited(edit: impl Fn(&str) -> String) -> Result<Site, Vec<String>> {
    let pack = pack();
    let (spec, _) = SiteSpec::parse(&edit(&three_bays_text()), &pack)
        .map_err(|issues| issues.iter().map(ToString::to_string).collect::<Vec<_>>())?;
    lay_out(&spec, &pack).map_err(|issues| issues.iter().map(ToString::to_string).collect())
}

const EXIT_TIME_LINE: &str =
    "exit_port_time = { value = 45, unit = \"s\", basis = { assumption = \"A-161\" } }\n";
const EXIT_SHARE_LINE: &str = "exit_port_utilization = { value = 0.6, unit = \"ratio\", basis = { assumption = \"A-162\" } }\n";

/// The exits grow with the flow they take: one carries the 50-robot site, and
/// each bay of a hundred robots needs two to keep every exit port within the
/// share of the time the spec allows.
#[test]
fn the_exits_follow_the_flow() {
    for (name, (spec, site, _), each) in [
        ("50 robots", battery_50(), 1),
        ("three bays", battery_bays(), 2),
    ] {
        let port = site.exit_port.expect("the spec sizes its exits");
        assert_eq!(site.exits.len(), site.bays * spec.exits.len(), "{name}");
        for group in &site.exits {
            assert_eq!(group.wanted, each, "{name}, bay {}", group.bay);
            assert_eq!(group.units.len(), each, "{name}, bay {}", group.bay);
        }
        let found = orders(&spec, &site).unwrap();
        let loads = exit_loads(&site, &found.rules, port.time);
        assert_eq!(loads.len(), site.bays * each, "{name}");
        for load in &loads {
            assert!(load.per_hour > 0.0, "{name}: {} takes nothing", load.exit);
            assert!(
                load.utilization <= port.utilization + 1e-9,
                "{name}: {} is held {:.2} of the time against {:.2}",
                load.exit,
                load.utilization,
                port.utilization
            );
        }
        assert!(
            site.warnings.is_empty(),
            "{name}: {}",
            site.warnings.join("\n")
        );
    }
}

/// A spec that does not size its exits sets one per entry in each bay.
#[test]
fn a_spec_without_exit_values_sets_one_exit_per_entry() {
    let site = battery_bays_edited(|text| {
        assert!(text.contains(EXIT_TIME_LINE) && text.contains(EXIT_SHARE_LINE));
        text.replacen(EXIT_TIME_LINE, "", 1)
            .replacen(EXIT_SHARE_LINE, "", 1)
    })
    .unwrap();
    assert!(site.exit_port.is_none());
    assert_eq!(site.exits.len(), 3);
    for group in &site.exits {
        assert_eq!(group.units.len(), 1, "bay {}", group.bay);
    }
}

/// The two exit values size the exits together: one alone is refused.
#[test]
fn the_exit_values_come_together() {
    let issues = battery_bays_edited(|text| text.replacen(EXIT_SHARE_LINE, "", 1)).unwrap_err();
    assert!(
        issues
            .iter()
            .any(|i| i.contains("values.exit_port_utilization")
                && i.contains("give both or neither")),
        "{issues:?}"
    );
}

#[test]
fn every_reference_spec_is_filed_under_the_name_it_gives_its_seed() {
    let pack = pack();
    let dir = repository().join("data/reference_seeds");
    let mut seen = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("toml") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let (spec, _) = SiteSpec::parse(&text, &pack)
            .unwrap_or_else(|issues| panic!("{}: {issues:?}", path.display()));
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap();
        assert_eq!(
            spec.name(&pack).as_deref(),
            Some(stem),
            "{}",
            path.display()
        );
        seen += 1;
    }
    assert!(seen >= 4, "the four battery seeds at least, found {seen}");
}

#[test]
fn a_variant_ends_the_seed_name_and_must_be_hyphenated_lowercase_words() {
    let pack = pack();
    let text = std::fs::read_to_string(repository().join("data/reference_seeds/BATT-300.toml"))
        .unwrap()
        .replacen("\nseed = ", "\nvariant = \"single-line\"\nseed = ", 1);
    let (spec, _) = SiteSpec::parse(&text, &pack).unwrap();
    assert_eq!(spec.name(&pack).as_deref(), Some("BATT-300-single-line"));

    for bad in ["Single-Line", "single--line", "-single", "single_line", ""] {
        let text = text.replacen("\"single-line\"", &format!("\"{bad}\""), 1);
        let Err(issues) = SiteSpec::parse(&text, &pack) else {
            panic!("variant `{bad}` was taken");
        };
        assert!(
            issues.iter().any(|i| i.to_string().contains("variant")),
            "`{bad}`: {issues:?}"
        );
    }
}
