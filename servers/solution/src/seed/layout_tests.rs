use std::path::{Path, PathBuf};

use super::background::draw;
use super::knowledge::KnowledgePack;
use super::layout::{Params, Site, lay_out};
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
    let verdict = judge(&site, &doc, 0.3, Some(&background.walls));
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
    // The outer wall's two faces, four sides each, and four per column.
    assert_eq!(background.walls.len(), 8 + 4 * background.columns);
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
