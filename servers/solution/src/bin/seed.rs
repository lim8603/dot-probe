//! `solution-seed` — lays a reference seed out from its spec.
//!
//! Reads the spec against the site knowledge pack, lays the site out, draws
//! its background, judges the layout with the editor's save and the
//! promotion gate's layout checks in this process, and writes what goes into
//! Solution beside the order simulator's schedule files (`orders.json` with
//! moves only, `orders-transfer.json` with the transfers dictated), a report
//! and three drawings. The same spec writes the same bytes. Putting the seed in is `deploy/seed_reference.py`; the server's own
//! promotion is the verdict, this process's checks the quick one. See ADR-100.
//!
//! ```text
//! solution-seed data/reference_seeds/BATT-50.toml --out storages/seeds/BATT-50
//! ```

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, bail};
use probe_solution_server::entities::gate_catalog::CheckStatus;
use probe_solution_server::seed::background::draw;
use probe_solution_server::seed::bundle::{bundle, field_front_margin, report};
use probe_solution_server::seed::knowledge::{KnowledgePack, PackIssue};
use probe_solution_server::seed::layout::{Params, lay_out};
use probe_solution_server::seed::orders::{ScheduleFile, orders, with_transfers};
use probe_solution_server::seed::overlay::{judge, overlay};
use probe_solution_server::seed::render::{Sheet, sheet_svg};
use probe_solution_server::seed::spec::{BasisClass, SiteSpec};

const USAGE: &str = "\
solution-seed — lay a reference seed out from its spec

USAGE:
    solution-seed <SPEC> --out <DIR> [--pack <DIR>]

    <SPEC>        a seed spec (data/reference_seeds/*.toml)
    --out <DIR>   where the bundle, overlay, background, drawings and report go
    --pack <DIR>  the site knowledge pack (default data/site_knowledge)

Exits 1 when the spec does not read or the layout fails a check.
";

const OVERLAY: &str = "overlay.json";
const BACKGROUND: &str = "background.dxf";

#[allow(
    clippy::too_many_lines,
    reason = "read, lay out, judge, write: one pass a person reads top to bottom"
)]
fn main() -> anyhow::Result<()> {
    let given: Vec<String> = std::env::args().skip(1).collect();
    let mut spec_path: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut pack_dir = PathBuf::from("data/site_knowledge");
    let mut args = given.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--out" => out = args.next().map(PathBuf::from),
            "--pack" => {
                pack_dir = args
                    .next()
                    .map(PathBuf::from)
                    .context("--pack needs a folder")?;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return Ok(());
            }
            other => spec_path = Some(PathBuf::from(other)),
        }
    }
    let (Some(spec_path), Some(out)) = (spec_path, out) else {
        print!("{USAGE}");
        bail!("a spec and --out are needed");
    };
    let pack = KnowledgePack::load(&pack_dir).map_err(|i| issues("the pack", &i))?;
    let text = std::fs::read_to_string(&spec_path)
        .with_context(|| format!("reading {}", spec_path.display()))?;
    let (spec, spec_report) = SiteSpec::parse(&text, &pack).map_err(|i| issues("the spec", &i))?;
    let name = spec
        .name(&pack)
        .context("the spec's industry is not in the pack")?;
    // A spec filed under another name would put a seed in under a name nobody
    // looks for, or two specs under one.
    let stem = spec_path.file_stem().and_then(|s| s.to_str());
    if stem != Some(name.as_str()) {
        bail!(
            "the spec is named `{}.toml` by its industry, fleet size and variant; rename {}",
            name,
            spec_path.display()
        );
    }
    let params = Params::read(&spec).map_err(|i| issues("the spec", &i))?;
    let site = lay_out(&spec, &pack).map_err(|i| issues("the layout", &i))?;
    let doc = overlay(&site);
    let background = draw(&site, params.frame()).map_err(anyhow::Error::msg)?;
    let verdict = judge(
        &site,
        &doc,
        params.charger_ratio,
        Some(&background.walls),
        &spec.payloads,
        field_front_margin(&spec),
    );
    let seed = bundle(&name, &spec, &pack, &site, (OVERLAY, BACKGROUND))
        .map_err(|i| issues("the bundle", &i))?;
    let orders = orders(&spec, &site).map_err(|i| issues("the orders", &i))?;

    let mut by_basis = String::new();
    for (class, n) in &spec_report.by_basis {
        let word = match class {
            BasisClass::Fact(grade) => format!("fact, grade {grade:?}"),
            BasisClass::Testimony => "testimony".to_owned(),
            BasisClass::Assumption => "assumption".to_owned(),
        };
        let _ = writeln!(by_basis, "- {word}: {n}");
    }
    let _ = write!(
        by_basis,
        "- assumed share: {:.0} %\n- test elements: {}\n",
        spec_report.assumed_share() * 100.0,
        spec_report.test_elements
    );
    let mut checks: Vec<(String, String)> = verdict
        .checks
        .iter()
        .map(|c| {
            let status = match c.status {
                CheckStatus::Passed => "passed".to_owned(),
                other => format!("{other:?} — {}", c.detail.as_deref().unwrap_or("")),
            };
            (c.key.clone(), status)
        })
        .collect();
    checks.insert(
        0,
        (
            "save".to_owned(),
            verdict
                .saved
                .clone()
                .err()
                .unwrap_or_else(|| "passed".to_owned()),
        ),
    );
    checks.insert(
        1,
        (
            "route_connected".to_owned(),
            verdict.route.clone().unwrap_or_else(|| "passed".to_owned()),
        ),
    );

    std::fs::create_dir_all(&out).with_context(|| format!("creating {}", out.display()))?;
    write(
        &out,
        "bundle.json",
        serde_json::to_string_pretty(&seed)?.as_bytes(),
    )?;
    write(
        &out,
        OVERLAY,
        serde_json::to_string_pretty(&doc)?.as_bytes(),
    )?;
    write(&out, BACKGROUND, &background.dxf)?;
    let schedule = ScheduleFile {
        orders: orders.rules.clone(),
    };
    write(
        &out,
        "orders.json",
        serde_json::to_string_pretty(&schedule)?.as_bytes(),
    )?;
    let transfers = ScheduleFile {
        orders: with_transfers(&orders.rules),
    };
    write(
        &out,
        "orders-transfer.json",
        serde_json::to_string_pretty(&transfers)?.as_bytes(),
    )?;
    for (file, sheet) in [
        ("background.svg", Sheet::Background),
        ("layout.svg", Sheet::Layout),
        ("final.svg", Sheet::Final),
    ] {
        write(
            &out,
            file,
            sheet_svg(&site, &name, sheet, Some(&background)).as_bytes(),
        )?;
    }
    write(
        &out,
        "report.md",
        report(&name, &by_basis, &site, &background, &checks, &orders).as_bytes(),
    )?;

    let defects = verdict.defects();
    if !defects.is_empty() {
        for d in &defects {
            eprintln!("{d}");
        }
        bail!("the layout fails {} check(s); see report.md", defects.len());
    }
    println!(
        "{name}: {} robots, {} units, {} links — written to {}",
        site.models.iter().map(|m| m.count).sum::<usize>(),
        seed.equipment.len(),
        site.graph.links.len(),
        out.display()
    );
    Ok(())
}

fn write(dir: &Path, file: &str, bytes: &[u8]) -> anyhow::Result<()> {
    let path = dir.join(file);
    std::fs::write(&path, bytes).with_context(|| format!("writing {}", path.display()))
}

fn issues(what: &str, list: &[PackIssue]) -> anyhow::Error {
    let lines: Vec<String> = list.iter().map(ToString::to_string).collect();
    anyhow::anyhow!("{what} does not read:\n{}", lines.join("\n"))
}
