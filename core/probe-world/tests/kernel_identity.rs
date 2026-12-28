//! Compares the kernel's identity cases with the baseline the native build
//! wrote. The console's WASM build is held to the same file.
//!
//! `PROBE_BLESS_KERNEL_IDENTITY=1` rewrites the baseline from this build.

#![allow(
    clippy::expect_used,
    reason = "a test file: a panic is the failure report"
)]

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::PathBuf;

use probe_world::kernel_identity::kernel_identity_vectors;

fn baseline_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/kernel_identity.json")
}

/// Distance in representable values, `None` when a value is not finite.
fn ulp_distance(a: f64, b: f64) -> Option<u64> {
    if !a.is_finite() || !b.is_finite() {
        return None;
    }
    let key = |x: f64| {
        let bits = x.to_bits();
        if bits >> 63 == 1 {
            -i128::from(bits & !(1 << 63))
        } else {
            i128::from(bits)
        }
    };
    u64::try_from((key(a) - key(b)).abs()).ok()
}

/// One case per line, so a diff of the baseline names what moved.
fn render(cases: &[(String, u64)]) -> String {
    let mut out = String::from("[\n");
    for (i, (name, bits)) in cases.iter().enumerate() {
        let comma = if i + 1 < cases.len() { "," } else { "" };
        let name = serde_json::to_string(name).expect("a name is a string");
        writeln!(
            out,
            "{{ \"name\": {name}, \"bits\": \"{bits:016x}\" }}{comma}"
        )
        .expect("writing to a string");
    }
    out.push_str("]\n");
    out
}

#[test]
fn native_results_match_the_baseline() {
    let now: Vec<(String, u64)> = kernel_identity_vectors()
        .into_iter()
        .map(|case| (case.name, case.value.to_bits()))
        .collect();
    assert!(!now.is_empty(), "no identity cases");
    let mut seen = HashSet::new();
    for (name, _) in &now {
        assert!(seen.insert(name.as_str()), "duplicate case name {name}");
    }

    if std::env::var_os("PROBE_BLESS_KERNEL_IDENTITY").is_some_and(|v| v == "1") {
        std::fs::write(baseline_path(), render(&now)).expect("write the baseline");
        return;
    }

    let text = std::fs::read_to_string(baseline_path()).expect("read the baseline");
    let rows: Vec<serde_json::Value> = serde_json::from_str(&text).expect("baseline is JSON");
    let mut baseline: HashMap<String, u64> = HashMap::new();
    let mut order = Vec::new();
    for row in &rows {
        let name = row["name"].as_str().expect("name").to_owned();
        let bits = u64::from_str_radix(row["bits"].as_str().expect("bits"), 16).expect("hex bits");
        order.push(name.clone());
        baseline.insert(name, bits);
    }

    let mut report = String::new();
    let mut differing = 0_usize;
    for (name, bits) in &now {
        match baseline.get(name) {
            None => {
                differing += 1;
                writeln!(report, "{name}: not in the baseline").expect("writing to a string");
            }
            Some(want) if want != bits => {
                differing += 1;
                let (a, b) = (f64::from_bits(*want), f64::from_bits(*bits));
                let ulps = ulp_distance(a, b).map_or_else(|| "n/a".to_owned(), |d| d.to_string());
                writeln!(
                    report,
                    "{name}: baseline {want:016x} ({a:e}) now {bits:016x} ({b:e}) ulps {ulps}"
                )
                .expect("writing to a string");
            }
            Some(_) => {}
        }
    }
    let known: HashSet<&str> = now.iter().map(|(n, _)| n.as_str()).collect();
    for name in order.iter().filter(|n| !known.contains(n.as_str())) {
        differing += 1;
        writeln!(report, "{name}: in the baseline, no longer produced")
            .expect("writing to a string");
    }
    assert_eq!(
        differing,
        0,
        "{differing} of {} identity cases differ:\n{report}",
        now.len()
    );
}
