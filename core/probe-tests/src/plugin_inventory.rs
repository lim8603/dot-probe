//! Fail-closed inventory of plugin crates.
//!
//! Some work is due "before the first real driver or adapter lands", but
//! nothing reminds anyone when a *new plugin crate* is added. This test is
//! that tripwire: it enumerates the plugin crates on disk and asserts they
//! exactly match a known, acknowledged inventory. Adding (or removing) a
//! `plugins/**` crate breaks it, forcing a look at the checklist below
//! before the driver merges.
//!
//! ## When this test fails
//!
//! You added or removed a `plugins/**` crate. Before updating [`EXPECTED`]:
//!
//! - Check what a real driver needs from the ports:
//!   - constructors to go with `#[non_exhaustive]` on port structs a driver builds
//!   - constructors for sensor-output structs
//!   - `#[non_exhaustive]` on port enums such as `IoSignalValue`
//! - Wire the crate into `servers/robot/src/factory.rs` if it is runtime-selectable.
//! - Then add its workspace-relative path to [`EXPECTED`] and confirm it is a
//!   `[workspace] members` entry in the root `Cargo.toml`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Workspace-relative paths of every acknowledged plugin crate.
///
/// Kept in sync with the root `Cargo.toml` `[workspace] members` list.
const EXPECTED: &[&str] = &[
    // adapters — communication + storage drivers (ADR-016)
    "plugins/adapters/interfaces/probe-fleet-interface-stub",
    "plugins/adapters/interfaces/probe-fleet-interface-vda5050",
    "plugins/adapters/interfaces/probe-fleet-interface-conduit",
    "plugins/adapters/recording/probe-recording-influxdb",
    "plugins/adapters/maintenance/probe-maintenance-sqlite",
    "plugins/adapters/eventstream/probe-event-stream-redis",
    // strategies — policy-swap algorithms (ADR-016)
    "plugins/strategies/localizations/probe-localization-reflector",
    "plugins/strategies/navigations/probe-navigation-hierarchical-mppi",
    "plugins/strategies/perceptions/probe-perception-traversal-grid",
    "plugins/strategies/orchestration/probe-scheduler-greedy",
    "plugins/strategies/orchestration/probe-router-astar",
    "plugins/strategies/orchestration/probe-traffic-basic",
    // devices — hardware drivers (ADR-016)
    "plugins/devices/joysticks/probe-device-gamepad",
    "plugins/devices/links/probe-device-link-virtual",
    "plugins/devices/bms/probe-device-bms-virtual",
    "plugins/devices/scanners/probe-device-safety-scanner-virtual",
    "plugins/devices/switches/probe-device-operating-switch-virtual",
    "plugins/devices/panels/probe-device-system-panel-virtual",
    "plugins/devices/brakes/probe-device-brake-virtual",
    "plugins/devices/contactors/probe-device-contactor-virtual",
    "plugins/devices/indicators/probe-device-indicator-virtual",
    "plugins/devices/imus/probe-device-imu-virtual",
    "plugins/devices/pio/probe-device-pio-virtual",
    "plugins/devices/attachments/probe-attachment-lift-virtual",
    "plugins/devices/attachments/probe-attachment-conveyor-virtual",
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
         A new plugin crate may be the first real driver: check the port constructors \
         and #[non_exhaustive] items in the module docs, wire the crate into \
         servers/robot/src/factory.rs if runtime-selectable, then update EXPECTED \
         in this file."
    );
}

/// Workspace-relative directories of the workspace members as Cargo resolves
/// them, so globs, `exclude` and comments are handled by Cargo itself.
fn workspace_member_dirs(root: &Path) -> BTreeSet<String> {
    let out = std::process::Command::new(env!("CARGO"))
        .args([
            "metadata",
            "--format-version",
            "1",
            "--no-deps",
            "--offline",
        ])
        .current_dir(root)
        .output()
        .expect("run cargo metadata");
    assert!(
        out.status.success(),
        "cargo metadata failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let meta: serde_json::Value =
        serde_json::from_slice(&out.stdout).expect("parse cargo metadata json");
    let ws_root = Path::new(meta["workspace_root"].as_str().expect("workspace_root"));
    let members: BTreeSet<&str> = meta["workspace_members"]
        .as_array()
        .expect("workspace_members")
        .iter()
        .filter_map(|id| id.as_str())
        .collect();

    meta["packages"]
        .as_array()
        .expect("packages")
        .iter()
        .filter(|p| p["id"].as_str().is_some_and(|id| members.contains(id)))
        .map(|p| {
            Path::new(p["manifest_path"].as_str().expect("manifest_path"))
                .parent()
                .expect("manifest has a parent directory")
                .strip_prefix(ws_root)
                .expect("member is under the workspace root")
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect()
}

/// Entries of `expected` that are not workspace members of the workspace at `root`.
fn non_members<'a>(root: &Path, expected: &[&'a str]) -> Vec<&'a str> {
    let members = workspace_member_dirs(root);
    expected
        .iter()
        .copied()
        .filter(|path| !members.contains(*path))
        .collect()
}

#[test]
fn every_plugin_crate_is_a_workspace_member() {
    // Catches "added on disk but forgotten in [workspace] members" drift, which
    // would otherwise silently exclude the crate from the workspace build.
    let missing = non_members(&workspace_root(), EXPECTED);
    assert!(
        missing.is_empty(),
        "plugin crates in EXPECTED that are not [workspace] members of the root \
         Cargo.toml: {missing:?}"
    );
}

#[test]
fn a_member_path_left_only_in_a_comment_is_not_a_member() {
    let root = std::env::temp_dir().join(format!("probe-ws-{}", uuid::Uuid::new_v4()));
    for name in ["listed", "commented"] {
        let dir = root.join("plugins").join(name);
        std::fs::create_dir_all(dir.join("src")).expect("create crate dir");
        std::fs::write(
            dir.join("Cargo.toml"),
            format!("[package]\nname = \"{name}\"\nversion = \"0.0.0\"\nedition = \"2021\"\n"),
        )
        .expect("write crate manifest");
        std::fs::write(dir.join("src/lib.rs"), "").expect("write lib.rs");
    }
    std::fs::write(
        root.join("Cargo.toml"),
        "[workspace]\nresolver = \"2\"\nmembers = [\n    \"plugins/listed\",\n    \
         # \"plugins/commented\",\n]\n",
    )
    .expect("write workspace manifest");

    let missing = non_members(&root, &["plugins/listed", "plugins/commented"]);
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(missing, ["plugins/commented"]);
}
