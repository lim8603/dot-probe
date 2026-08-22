//! Fail-closed inventory of plugin crates (A2 — #106).
//!
//! Some carry-over work is gated on "before the first real driver / adapter
//! lands", but no document opens automatically when a *new plugin crate* is
//! added — that trigger class is otherwise unguarded (`project_state` §이월 백로그
//! 표 B2, #105 논의). This test is that tripwire: it enumerates the plugin
//! crates on disk and asserts they exactly match a known, acknowledged
//! inventory. Adding (or removing) a `plugins/**` crate breaks it, forcing a
//! look at the B2 checklist before the driver merges.
//!
//! ## When this test fails
//!
//! You added or removed a `plugins/**` crate. Before updating [`EXPECTED`]:
//!
//! - Handle the "first real driver" bundle (`project_state` §이월 백로그 표 B2):
//!   - TASK-140 clippy `unwrap` gate (RSK-014 ③)
//!   - ports constructor-accompanied `#[non_exhaustive]` (~15 sites, #104/#105 audit)
//!   - sensor-output struct constructors provided ahead of the driver
//!   - `IoSignalValue` etc. enum `#[non_exhaustive]` asymmetry
//! - Wire the crate into `servers/robot/src/factory.rs` if it is runtime-selectable.
//! - Then add its workspace-relative path to [`EXPECTED`] and confirm it is a
//!   `[workspace] members` entry in the root `Cargo.toml`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Workspace-relative paths of every acknowledged plugin crate.
///
/// Kept in sync with the root `Cargo.toml` `[workspace] members` list.
const EXPECTED: &[&str] = &[
    // adapters — communication + storage drivers (ADR-016 R3)
    "plugins/adapters/interfaces/probe-fleet-interface-stub",
    "plugins/adapters/interfaces/probe-fleet-interface-vda5050",
    "plugins/adapters/interfaces/probe-fleet-interface-conduit",
    "plugins/adapters/recording/probe-recording-influxdb",
    "plugins/adapters/maintenance/probe-maintenance-sqlite",
    "plugins/adapters/eventstream/probe-event-stream-redis",
    // strategies — policy-swap algorithms (ADR-016 R3)
    "plugins/strategies/localizations/probe-localization-reflector",
    "plugins/strategies/navigations/probe-navigation-hierarchical-mppi",
    "plugins/strategies/perceptions/probe-perception-traversal-grid",
    "plugins/strategies/orchestration/probe-scheduler-greedy",
    "plugins/strategies/orchestration/probe-router-astar",
    "plugins/strategies/orchestration/probe-traffic-basic",
    // devices — hardware drivers (ADR-016 R3)
    "plugins/devices/joysticks/probe-device-gamepad",
    "plugins/devices/bms/probe-device-bms-virtual",
    "plugins/devices/attachments/probe-attachment-lift-virtual",
];

/// Workspace root — two levels above `core/probe-tests`.
fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root is two levels above core/probe-tests")
        .to_path_buf()
}

/// Recursively collect workspace-relative paths of every directory under
/// `plugins/` that is a crate (contains a `Cargo.toml`). Placeholder category
/// directories (only `.gitkeep`/`README.md`, no manifest) are excluded.
fn discover_plugin_crates(root: &Path) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut stack = vec![root.join("plugins")];
    while let Some(dir) = stack.pop() {
        if dir.join("Cargo.toml").is_file() {
            let rel = dir
                .strip_prefix(root)
                .expect("plugin dir is under workspace root")
                .to_string_lossy()
                .replace('\\', "/");
            found.insert(rel);
            continue; // a crate directory — do not descend into its contents
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            }
        }
    }
    found
}

#[test]
fn plugin_crate_inventory_is_fail_closed() {
    let root = workspace_root();
    let discovered = discover_plugin_crates(&root);
    let expected: BTreeSet<String> = EXPECTED.iter().map(|s| (*s).to_string()).collect();

    let added: Vec<&String> = discovered.difference(&expected).collect();
    let removed: Vec<&String> = expected.difference(&discovered).collect();

    assert!(
        added.is_empty() && removed.is_empty(),
        "plugin crate inventory drift.\n  unexpected (new on disk): {added:?}\n  \
         missing (expected, not found): {removed:?}\n\n\
         A new plugin crate means the \"first real driver\" carry-over bundle \
         (`project_state` §이월 백로그 표 B2) may be due: TASK-140 clippy unwrap gate, \
         ports constructor-accompanied #[non_exhaustive] (~15 sites), sensor-output \
         struct constructors, enum #[non_exhaustive] asymmetry. Handle those and wire \
         the crate into servers/robot/src/factory.rs if runtime-selectable, then update \
         EXPECTED in this file (see module docs)."
    );
}

#[test]
fn every_plugin_crate_is_a_workspace_member() {
    // Catches "added on disk but forgotten in [workspace] members" drift, which
    // would otherwise silently exclude the crate from the workspace build.
    let root = workspace_root();
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).expect("read root Cargo.toml");
    for crate_path in EXPECTED {
        assert!(
            manifest.contains(crate_path),
            "plugin crate `{crate_path}` is in EXPECTED but not listed in the root \
             Cargo.toml [workspace] members"
        );
    }
}
