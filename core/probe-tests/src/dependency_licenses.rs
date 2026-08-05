//! Fail-closed guard on third-party dependency licenses (ADR-045, 이월 B41).
//!
//! Probe is dual-licensed: AGPL-3.0-or-later for everyone, and a commercial
//! license that waives the source-disclosure obligation. **The commercial half
//! only exists as long as the copyright holder can relicense the whole tree.**
//! A single strong-copyleft dependency ends that — it cannot be sublicensed
//! under commercial terms, so the product can no longer be sold that way.
//!
//! ADR-045 wrote this down as *"새 의존성을 넣을 때 확인한다"*. That sentence is a
//! declaration, not an effect — nothing was checking. This test is the check.
//! It is deliberately placed next to [`super::plugin_inventory`], the other
//! tripwire that guards a rule no document opens on its own.
//!
//! ## When this test fails
//!
//! A dependency arrived carrying GPL / AGPL / LGPL / SSPL / OSL / EUPL / CDDL.
//! Do **not** silence it by widening the allowlist. The options are:
//!
//! 1. Drop the dependency, or replace it with a permissively licensed one.
//! 2. Confirm it is dual-licensed with a permissive alternative (`MIT OR
//!    Apache-2.0 OR LGPL-2.1-or-later` is fine — we take the permissive branch;
//!    such disjunctions already pass and need no change).
//! 3. If it genuinely must stay, that is a **licensing decision, not a test
//!    fix** — it retires the commercial half of ADR-045 and needs a new ADR.
//!
//! ## Scope
//!
//! Only third-party crates are examined. Probe's own crates are AGPL by design
//! (that is the point) and are identified by being workspace members.

use std::collections::BTreeSet;
use std::process::Command;

/// License identifiers that would block commercial relicensing.
///
/// Weak/file-level copyleft (MPL-2.0) is **not** here: its obligations attach to
/// modified files of that component, which does not reach our source. See NOTICE.
const BLOCKING: &[&str] = &[
    "GPL-2", "GPL-3", "AGPL-1", "AGPL-3", "LGPL-2", "LGPL-3", "SSPL", "OSL-", "EUPL", "CDDL",
];

/// A license expression is acceptable if **any** top-level `OR` branch is clean.
///
/// SPDX disjunction means the licensee chooses. `MIT OR Apache-2.0 OR
/// LGPL-2.1-or-later` (r-efi) is fine — we take MIT. A conjunction (`AND`) is
/// not a choice, so every part must be clean.
fn is_acceptable(expr: &str) -> bool {
    expr.split(" OR ")
        .map(|branch| branch.trim_matches(|c| c == '(' || c == ')' || c == ' '))
        .any(|branch| {
            !branch
                .split(" AND ")
                .any(|part| BLOCKING.iter().any(|b| part.contains(b)))
        })
}

#[test]
fn no_third_party_dependency_blocks_commercial_relicensing() {
    let out = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1", "--all-features"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("run cargo metadata");
    assert!(
        out.status.success(),
        "cargo metadata failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let meta: serde_json::Value =
        serde_json::from_slice(&out.stdout).expect("parse cargo metadata json");

    // Workspace members are ours; everything else is third party.
    let ours: BTreeSet<&str> = meta["workspace_members"]
        .as_array()
        .expect("workspace_members")
        .iter()
        .filter_map(|id| id.as_str())
        .collect();

    let mut offenders = Vec::new();
    let mut unlicensed = Vec::new();

    for pkg in meta["packages"].as_array().expect("packages") {
        let id = pkg["id"].as_str().unwrap_or_default();
        if ours.contains(id) {
            continue;
        }
        let name = pkg["name"].as_str().unwrap_or("?");
        let version = pkg["version"].as_str().unwrap_or("?");
        match pkg["license"].as_str() {
            Some(expr) if !is_acceptable(expr) => {
                offenders.push(format!("{name} {version} = {expr}"));
            }
            // No SPDX field. Not automatically a problem (some crates ship
            // `license-file` instead), but it cannot be cleared automatically.
            None if pkg["license_file"].is_null() => {
                unlicensed.push(format!("{name} {version}"));
            }
            _ => {}
        }
    }

    assert!(
        offenders.is_empty(),
        "strong-copyleft dependency would end the commercial half of ADR-045:\n  {}\n\n\
         Drop it, replace it, or confirm a permissive OR-branch. Widening the \
         allowlist is not the fix — see this module's docs.",
        offenders.join("\n  ")
    );

    assert!(
        unlicensed.is_empty(),
        "dependency with neither `license` nor `license-file` — its terms cannot be \
         verified, so it cannot be cleared for the dual license:\n  {}",
        unlicensed.join("\n  ")
    );
}

#[test]
fn probe_crates_declare_the_agpl() {
    // The workspace `[workspace.package] license` is what puts AGPL on all 40+
    // in-tree crates. If a crate opts out (its own `license = ...`), the
    // published metadata stops matching LICENSE and NOTICE.
    let out = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("run cargo metadata");
    let meta: serde_json::Value =
        serde_json::from_slice(&out.stdout).expect("parse cargo metadata json");

    let wrong: Vec<String> = meta["packages"]
        .as_array()
        .expect("packages")
        .iter()
        .filter(|p| p["license"].as_str() != Some("AGPL-3.0-or-later"))
        .map(|p| {
            format!(
                "{} = {:?}",
                p["name"].as_str().unwrap_or("?"),
                p["license"].as_str()
            )
        })
        .collect();

    assert!(
        wrong.is_empty(),
        "in-tree crate does not declare AGPL-3.0-or-later (ADR-045):\n  {}",
        wrong.join("\n  ")
    );
}

#[cfg(test)]
mod expression_rules {
    use super::is_acceptable;

    #[test]
    fn permissive_passes() {
        assert!(is_acceptable("MIT"));
        assert!(is_acceptable("MIT OR Apache-2.0"));
        assert!(is_acceptable("Apache-2.0 WITH LLVM-exception"));
    }

    #[test]
    fn a_permissive_or_branch_rescues_a_copyleft_one() {
        // r-efi, actually in the tree.
        assert!(is_acceptable("MIT OR Apache-2.0 OR LGPL-2.1-or-later"));
    }

    #[test]
    fn plain_copyleft_is_blocked() {
        assert!(!is_acceptable("GPL-3.0-or-later"));
        assert!(!is_acceptable("AGPL-3.0-only"));
        assert!(!is_acceptable("SSPL-1.0"));
    }

    #[test]
    fn and_is_not_a_choice() {
        // Conjunction: every part binds, so one copyleft part poisons the branch.
        assert!(!is_acceptable("MIT AND GPL-3.0-only"));
    }

    #[test]
    fn weak_file_level_copyleft_passes() {
        // MPL-2.0 attaches to modified files of that component (NOTICE).
        assert!(is_acceptable("MPL-2.0"));
    }
}
