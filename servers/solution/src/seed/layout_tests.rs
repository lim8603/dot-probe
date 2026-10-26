use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::background::draw;
use super::bundle::bundle;
use super::knowledge::KnowledgePack;
use super::layout::{Params, PlacedKind, Site, lay_out};
use super::overlay::{LAYOUT_CHECKS, judge, overlay};
use super::render::{Sheet, layout_svg, sheet_svg};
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
    let pack = pack();
    let text = std::fs::read_to_string(
        repository().join("data/reference_seeds/secondary_battery_050.toml"),
    )
    .unwrap();
    let (spec, _) = SiteSpec::parse(&text, &pack).unwrap_or_else(|issues| {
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
            layout_svg(&site, "secondary_battery_050"),
        )
        .unwrap();
        std::fs::write(dir.join("background.dxf"), &background.dxf).unwrap();
        for (name, sheet) in [
            ("background.svg", Sheet::Background),
            ("final.svg", Sheet::Final),
        ] {
            std::fs::write(
                dir.join(name),
                sheet_svg(&site, "secondary_battery_050", sheet, Some(&background)),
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
    let verdict = judge(&site, &doc, 0.3, Some(&background.walls), &spec.payloads);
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
    assert_eq!(layout_svg(&site, "a"), layout_svg(&again, "a"));
    let frame = Params::read(&spec).unwrap().frame();
    assert_eq!(
        draw(&site, frame).unwrap().dxf,
        draw(&again, frame).unwrap().dxf
    );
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

/// Every payload the seed declares has a weight and a model whose slot takes
/// it, and every model's slot names only declared payloads: the fleet gives a
/// payload's work only to a robot whose slot takes it.
#[test]
fn every_payload_has_a_model_that_takes_it() {
    let (spec, site, pack) = battery_50();
    let seed = bundle("battery", &spec, &pack, &site, ("o.json", "b.dxf")).unwrap();
    assert!(!seed.payloads.is_empty());
    let declared: BTreeSet<&str> = seed.payloads.iter().map(|p| p.name.as_str()).collect();
    for p in &seed.payloads {
        assert!(p.body["weight_kg"].as_f64().unwrap() > 0.0, "{}", p.name);
        assert!(
            seed.robot_models
                .iter()
                .any(|m| m.payloads.contains(&p.name)),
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
