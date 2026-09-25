//! Fail-closed guard on third-party dependency licenses (ADR-045).
//!
//! Probe is dual-licensed: AGPL-3.0-or-later for everyone, and a commercial
//! license that waives the source-disclosure obligation. **The commercial half
//! only exists as long as the copyright holder can relicense the whole tree.**
//! A single strong-copyleft dependency ends that: it cannot be sublicensed
//! under commercial terms, so the product can no longer be sold that way.
//!
//! ADR-045 requires checking every new dependency; this test is the check.
//! It sits next to [`super::plugin_inventory`], the other tripwire for a
//! rule nothing else enforces.
//!
//! ## When this test fails
//!
//! A dependency arrived carrying GPL / AGPL / LGPL / SSPL / OSL / EUPL / CDDL.
//! Do **not** silence it by widening the allowlist. The options are:
//!
//! 1. Drop the dependency, or replace it with a permissively licensed one.
//! 2. Confirm it is dual-licensed with a permissive alternative (`MIT OR
//!    Apache-2.0 OR LGPL-2.1-or-later` is fine: we take the permissive branch;
//!    such disjunctions already pass and need no change).
//! 3. If it genuinely must stay, that is a **licensing decision, not a test
//!    fix**: it retires the commercial half of ADR-045 and needs a new ADR.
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

/// Whether an SPDX license expression leaves at least one clean way to comply.
///
/// SPDX disjunction means the licensee chooses. `MIT OR Apache-2.0 OR
/// LGPL-2.1-or-later` (r-efi) is fine — we take MIT. A conjunction (`AND`) is
/// not a choice, so every operand must be clean. `AND` binds tighter than `OR`,
/// parentheses group, and `WITH` adds an exception without changing the base
/// license. A malformed expression cannot be cleared, so it fails.
fn is_acceptable(expr: &str) -> bool {
    let tokens = spdx_tokens(expr);
    let mut pos = 0;
    parse_or(&tokens, &mut pos) == Some(true) && pos == tokens.len()
}

/// Splits on whitespace and parentheses. The pre-SPDX `/` separator, which
/// Cargo still reports verbatim for old crates, becomes `OR`.
fn spdx_tokens(expr: &str) -> Vec<String> {
    expr.replace('(', " ( ")
        .replace(')', " ) ")
        .replace('/', " OR ")
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

fn is_op(token: Option<&String>, op: &str) -> bool {
    token.is_some_and(|t| t.eq_ignore_ascii_case(op))
}

fn parse_or(tokens: &[String], pos: &mut usize) -> Option<bool> {
    let mut ok = parse_and(tokens, pos)?;
    while is_op(tokens.get(*pos), "OR") {
        *pos += 1;
        ok |= parse_and(tokens, pos)?;
    }
    Some(ok)
}

fn parse_and(tokens: &[String], pos: &mut usize) -> Option<bool> {
    let mut ok = parse_atom(tokens, pos)?;
    while is_op(tokens.get(*pos), "AND") {
        *pos += 1;
        ok &= parse_atom(tokens, pos)?;
    }
    Some(ok)
}

fn parse_atom(tokens: &[String], pos: &mut usize) -> Option<bool> {
    let token = tokens.get(*pos)?;
    *pos += 1;
    if token == "(" {
        let ok = parse_or(tokens, pos)?;
        (tokens.get(*pos)? == ")").then_some(())?;
        *pos += 1;
        return Some(ok);
    }
    if token == ")"
        || ["OR", "AND", "WITH"]
            .iter()
            .any(|op| token.eq_ignore_ascii_case(op))
    {
        return None;
    }
    if is_op(tokens.get(*pos), "WITH") {
        tokens.get(*pos + 1)?;
        *pos += 2;
    }
    Some(!BLOCKING.iter().any(|b| token.contains(b)))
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
    // The workspace `[workspace.package] license` is what puts AGPL on every
    // in-tree crate. If a crate opts out (its own `license = ...`), the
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
    fn a_parenthesised_choice_does_not_rescue_a_conjoined_copyleft() {
        assert!(!is_acceptable("(MIT OR Apache-2.0) AND GPL-3.0-only"));
        assert!(!is_acceptable("GPL-3.0-only AND (MIT OR Apache-2.0)"));
        assert!(!is_acceptable("MIT AND (GPL-2.0-only OR LGPL-3.0-only)"));
    }

    #[test]
    fn a_parenthesised_choice_is_still_a_choice() {
        assert!(is_acceptable("(MIT OR Apache-2.0) AND Unicode-3.0"));
        assert!(is_acceptable("(MIT OR GPL-3.0-only) AND BSD-3-Clause"));
        assert!(is_acceptable(
            "(Apache-2.0 WITH LLVM-exception OR Apache-2.0) AND (MIT OR GPL-2.0-only)"
        ));
        assert!(is_acceptable("GPL-3.0-only OR (MIT AND ISC)"));
    }

    #[test]
    fn precedence_binds_and_before_or() {
        // `A OR B AND C` is `A OR (B AND C)`.
        assert!(is_acceptable("MIT OR Apache-2.0 AND GPL-3.0-only"));
        assert!(!is_acceptable(
            "GPL-3.0-only OR Apache-2.0 AND GPL-2.0-only"
        ));
    }

    #[test]
    fn a_copyleft_exception_target_is_still_copyleft() {
        assert!(!is_acceptable("GPL-2.0-only WITH Classpath-exception-2.0"));
    }

    #[test]
    fn the_legacy_slash_separator_is_a_choice() {
        // Cargo still reports pre-SPDX `MIT/Apache-2.0` verbatim.
        assert!(is_acceptable("MIT/Apache-2.0"));
        assert!(!is_acceptable("GPL-3.0/AGPL-3.0"));
    }

    #[test]
    fn malformed_expressions_are_rejected() {
        assert!(!is_acceptable(""));
        assert!(!is_acceptable("(MIT OR Apache-2.0"));
        assert!(!is_acceptable("MIT OR"));
        assert!(!is_acceptable("MIT Apache-2.0"));
    }

    #[test]
    fn weak_file_level_copyleft_passes() {
        // MPL-2.0 attaches to modified files of that component (NOTICE).
        assert!(is_acceptable("MPL-2.0"));
    }
}
