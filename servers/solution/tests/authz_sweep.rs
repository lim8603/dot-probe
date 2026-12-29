//! Exhaustive role x mutation authorization sweep.
//!
//! Two layers:
//!
//! 1. **Inventory** — every `.route()` declaration under `src/entities/` is
//!    extracted from source and must equal the [`EXPECTED`] table. Adding a
//!    mutation route without classifying its tier here fails the test run, so a
//!    new route cannot silently ship ungated or unclassified.
//! 2. **Probe** — every expected mutation is fired as all four roles. A role
//!    outside the tier must get exactly 403; a role inside the tier must get
//!    past the gate (never 401/403) yet never actually succeed — probe bodies
//!    and random UUIDs are constructed so the request dies in validation or
//!    404 *after* the authorization decision, so the sweep mutates nothing.
//!
//! `/auth/*` (public login/refresh + any-role logout/me) lives outside
//! `src/entities/` and is deliberately out of scope; its contract is covered
//! by `auth.rs`.
//!
//! Gated on `TEST_DATABASE_URL` like the other suites (probe half only).
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

mod common;
use common::fixture;

/// Server role tiers, mirroring the client RBAC matrix, each named for the
/// **minimum rung** it demands.
///
/// The role model is a total order with inclusion: Developer ⊃ Administrator ⊃
/// Manager ⊃ Operator. A tier is therefore a *floor*, never a set, and
/// [`Tier::allows`] is the only place a role meets one. One name per rung keeps
/// the ladder legible; an "Administrator only" tier would drop Developer and
/// invert the ladder.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tier {
    /// Putting a release on the shelf: the one rung an Administrator does not
    /// reach.
    Developer,
    /// Master data, solution definitions, user management, promotion, host
    /// install, simulation domain: **Administrator and above**.
    Administrator,
    /// start/stop: **Manager and above** — a Manager runs a solution without
    /// being able to edit its definition.
    Manager,
}

impl Tier {
    /// The ladder, most privileged first — mirrors `auth::ROLES`.
    const LADDER: [&'static str; 4] = ["Developer", "Administrator", "Manager", "Operator"];

    fn floor(self) -> &'static str {
        match self {
            Tier::Developer => "Developer",
            Tier::Administrator => "Administrator",
            Tier::Manager => "Manager",
        }
    }

    fn allows(self, role: &str) -> bool {
        let rank = |r: &str| Self::LADDER.iter().position(|known| *known == r);
        match (rank(role), rank(self.floor())) {
            (Some(actual), Some(floor)) => actual <= floor,
            _ => false,
        }
    }
}

/// The canonical mutation surface. Adding a route under `src/entities/`
/// requires adding it here with its tier — the inventory test enforces the
/// pairing.
const EXPECTED: &[(&str, &str, Tier)] = &[
    ("POST", "/equipments", Tier::Administrator),
    // Batch creation takes the same tier as single creation.
    ("POST", "/equipments/batch", Tier::Administrator),
    ("POST", "/robot-instances/batch", Tier::Administrator),
    // Maintenance on a robot, not a master-data edit: a part replaced is
    // recorded by a Manager, the factory baseline set by a Developer.
    (
        "POST",
        "/robot-instances/{id}/counters/part-replacements",
        Tier::Manager,
    ),
    (
        "POST",
        "/robot-instances/{id}/counters/baseline",
        Tier::Developer,
    ),
    (
        "POST",
        "/robot-instances/{id}/counters/restore",
        Tier::Manager,
    ),
    ("POST", "/payload-instances/batch", Tier::Administrator),
    ("PUT", "/settings/{key}", Tier::Administrator),
    (
        "PUT",
        "/host-clocks/{instance_id}/management",
        Tier::Administrator,
    ),
    ("POST", "/host-clocks/sync", Tier::Administrator),
    // A person's two ways out of a failed software update: host installs.
    ("POST", "/sw-update-signals/{id}/retry", Tier::Administrator),
    (
        "POST",
        "/sw-update-signals/{id}/cancel",
        Tier::Administrator,
    ),
    ("POST", "/fleet-pairs", Tier::Administrator),
    ("DELETE", "/fleet-pairs/{id}", Tier::Administrator),
    // Tells the pair's host agents to rewind their databases: the same rung as the pair.
    ("PUT", "/fleet-pairs/{id}/databases", Tier::Administrator),
    // Travels to the pair's hosts with their installs: the same rung as the install.
    ("PUT", "/fleet-pairs/{id}/settings", Tier::Administrator),
    ("PUT", "/equipments/{id}", Tier::Administrator),
    ("DELETE", "/equipments/{id}", Tier::Administrator),
    ("POST", "/equipment-types", Tier::Administrator),
    ("PUT", "/equipment-types/{id}", Tier::Administrator),
    ("DELETE", "/equipment-types/{id}", Tier::Administrator),
    ("POST", "/protocols", Tier::Administrator),
    ("PUT", "/protocols/{id}", Tier::Administrator),
    ("DELETE", "/protocols/{id}", Tier::Administrator),
    ("POST", "/protocols/{id}/clone", Tier::Administrator),
    ("POST", "/job-templates", Tier::Administrator),
    ("PUT", "/job-templates/{id}", Tier::Administrator),
    ("DELETE", "/job-templates/{id}", Tier::Administrator),
    ("POST", "/maps", Tier::Administrator),
    ("PUT", "/maps/{id}", Tier::Administrator),
    ("DELETE", "/maps/{id}", Tier::Administrator),
    // Background import (ADR-028) takes the master-data write tier. Staging
    // also leaves files on disk, so it does not sit in the read tier.
    ("POST", "/map-imports", Tier::Administrator),
    ("POST", "/maps/{map_id}/versions", Tier::Administrator),
    // Background editor publish, blank background and restore publish (ADR-064,
    // ADR-065) add rows to the same version table as the import wizard.
    (
        "POST",
        "/maps/{map_id}/versions/vector",
        Tier::Administrator,
    ),
    ("POST", "/maps/{map_id}/versions/blank", Tier::Administrator),
    (
        "POST",
        "/maps/{map_id}/versions/{version_id}/restore",
        Tier::Administrator,
    ),
    (
        "POST",
        "/maps/{map_id}/versions/{version_id}/republish",
        Tier::Administrator,
    ),
    // Reclaiming a published background's assets edits master data, and the
    // handler additionally refuses the newest version of a referenced
    // background (ADR-028 §7) — the tier is the outer gate, not the guard.
    (
        "DELETE",
        "/maps/{map_id}/versions/{version_id}",
        Tier::Administrator,
    ),
    ("POST", "/organizations", Tier::Administrator),
    ("PUT", "/organizations/{id}", Tier::Administrator),
    ("DELETE", "/organizations/{id}", Tier::Administrator),
    ("POST", "/payload-instances", Tier::Administrator),
    ("PUT", "/payload-instances/{id}", Tier::Administrator),
    // Payload type swap (ADR-069): an instance edit with its own rules, same tier.
    ("PUT", "/payload-instances/{id}/type", Tier::Administrator),
    // Correcting where a unit is and how often it was used: an edit of the same row.
    (
        "PUT",
        "/payload-instances/{id}/tracking",
        Tier::Administrator,
    ),
    ("DELETE", "/payload-instances/{id}", Tier::Administrator),
    ("POST", "/payloads", Tier::Administrator),
    ("PUT", "/payloads/{id}", Tier::Administrator),
    ("DELETE", "/payloads/{id}", Tier::Administrator),
    ("POST", "/payload-tags", Tier::Administrator),
    ("PUT", "/payload-tags/{id}", Tier::Administrator),
    ("DELETE", "/payload-tags/{id}", Tier::Administrator),
    (
        "PUT",
        "/robot-models/{id}/payload-limits/{payload_id}",
        Tier::Administrator,
    ),
    (
        "DELETE",
        "/robot-models/{id}/payload-limits/{payload_id}",
        Tier::Administrator,
    ),
    ("POST", "/robot-instances", Tier::Administrator),
    ("PUT", "/robot-instances/{id}", Tier::Administrator),
    // Robot model swap (ADR-069): an instance edit with its own rules, same tier.
    ("PUT", "/robot-instances/{id}/model", Tier::Administrator),
    ("DELETE", "/robot-instances/{id}", Tier::Administrator),
    ("POST", "/robot-models", Tier::Administrator),
    ("PUT", "/robot-models/{id}", Tier::Administrator),
    ("DELETE", "/robot-models/{id}", Tier::Administrator),
    (
        "PUT",
        "/robot-models/{id}/robot-settings",
        Tier::Administrator,
    ),
    // Simulation job domain (ADR-043). Mutations sit in the Administrator tier;
    // the domain's *reads* are additionally gated to the same roles by
    // `require_simulation_domain`, stricter than this sweep checks and covered by
    // `simulation_jobs::the_simulation_domain_gates_reads_too`.
    ("POST", "/simulation-jobs", Tier::Administrator),
    ("PUT", "/simulation-jobs/{id}", Tier::Administrator),
    ("DELETE", "/simulation-jobs/{id}", Tier::Administrator),
    (
        "POST",
        "/simulation-jobs/{id}/activate",
        Tier::Administrator,
    ),
    (
        "POST",
        "/simulation-jobs/{id}/deactivate",
        Tier::Administrator,
    ),
    (
        "POST",
        "/simulation-jobs/{id}/reservations",
        Tier::Administrator,
    ),
    ("PUT", "/simulation-reservations/{id}", Tier::Administrator),
    (
        "DELETE",
        "/simulation-reservations/{id}",
        Tier::Administrator,
    ),
    ("POST", "/solutions", Tier::Administrator),
    ("PUT", "/solutions/{id}", Tier::Administrator),
    ("DELETE", "/solutions/{id}", Tier::Administrator),
    ("PUT", "/solutions/{id}/overlay", Tier::Administrator),
    (
        "PUT",
        "/solutions/{id}/environment-profile",
        Tier::Administrator,
    ),
    (
        "PUT",
        "/solutions/{id}/robot-assignments",
        Tier::Administrator,
    ),
    ("PUT", "/solutions/{id}/fleet", Tier::Administrator),
    ("POST", "/solutions/{id}/clone", Tier::Administrator),
    ("POST", "/solutions/{id}/start", Tier::Manager),
    ("POST", "/solutions/{id}/stop", Tier::Manager),
    // Recording `Stopped` without the fleet's word (PROP-003 D5).
    ("POST", "/solutions/{id}/confirm-stop", Tier::Administrator),
    // Turning one object off on a live site is operating, not designing
    // (ADR-068): the same rung as start/stop, a rung below the solution-write tier
    // that edits the layout it overrides.
    (
        "PUT",
        "/solutions/{id}/overrides/{kind}/{object_id}",
        Tier::Manager,
    ),
    (
        "DELETE",
        "/solutions/{id}/overrides/{kind}/{object_id}",
        Tier::Manager,
    ),
    // Running the fleet, not editing master data: it pushes what is already
    // saved, and the manager who restarts a solution is the one who retries a
    // sync that could not reach it (ADR-039).
    ("POST", "/solutions/{id}/sync-fleet", Tier::Manager),
    // Not Manager like its sync-fleet sibling: the whole simulation surface is
    // Administrator and above, so a Manager runs solutions but does not touch
    // scenarios.
    (
        "POST",
        "/solutions/{id}/sync-simulation",
        Tier::Administrator,
    ),
    ("POST", "/solutions/{id}/promote", Tier::Administrator),
    (
        "POST",
        "/solutions/{id}/promotion-gates",
        Tier::Administrator,
    ),
    // An exception to one gate check is a promotion-class decision (ADR-075), so it
    // sits on the same rung as promotion.
    (
        "PUT",
        "/solutions/{id}/gate-waivers/{key}",
        Tier::Administrator,
    ),
    (
        "DELETE",
        "/solutions/{id}/gate-waivers/{key}",
        Tier::Administrator,
    ),
    // Two risks split two rungs (ADR-046). Putting software on the catalog runs
    // nothing, so it is **Developer only**; putting it on a host changes what runs
    // in the field, so it is **Administrator and above**. The router's master-write
    // middleware already enforces the Administrator rung, so the `sw-packages`
    // handlers **narrow further** (Developer only) while `sw-instances` keeps that
    // rung.
    ("POST", "/sw-instances", Tier::Administrator),
    ("PUT", "/sw-instances/{id}", Tier::Administrator),
    ("DELETE", "/sw-instances/{id}", Tier::Administrator),
    // Remote operation: same rung. Control and install **change what runs in the
    // field**, the same risk as the three above; observing changes nothing but
    // shares the rung for now.
    ("POST", "/sw-instances/{id}/observe", Tier::Administrator),
    ("POST", "/sw-instances/{id}/control", Tier::Administrator),
    (
        "PUT",
        "/sw-instances/{id}/restart-option",
        Tier::Administrator,
    ),
    // The start options change what runs in the field after a boot, as the restart option
    // does: the same rung, for one install's overrides and for the package-wide value alike
    // (the latter sits on the package, but it is not a catalog operation).
    ("PUT", "/sw-instances/{id}/autostart", Tier::Administrator),
    ("PUT", "/sw-packages/{id}/autostart", Tier::Administrator),
    ("POST", "/sw-instances/{id}/install", Tier::Administrator),
    // Only force-stop sits a rung higher: `require_force_stop` narrows it to
    // Developer. A graceful operation asks for a safety verdict and honors a
    // refusal, while force-stop skips that query, so it sits at the top of the
    // ladder, where an Administrator does not reach.
    ("POST", "/sw-instances/{id}/force-stop", Tier::Developer),
    // Discovery is not a ledger write but it is **the ledger's entrance** (ADR-047
    // §3). Scan uses the group's Administrator rung as is, and approval narrows
    // once more in the handler with `require_sw_install`: the same rung, with a
    // different refusal message.
    ("POST", "/agent-discovery/scan", Tier::Administrator),
    (
        "POST",
        "/agent-discovery/candidates/{agent_id}/approve",
        Tier::Administrator,
    ),
    // Rebinding **changes the ledger entry's identity**: the same gate as approval.
    (
        "POST",
        "/agent-discovery/candidates/{agent_id}/rebind",
        Tier::Administrator,
    ),
    // The person deciding an approval reads this value, so it takes the same gate as approval.
    (
        "POST",
        "/agent-discovery/candidates/{agent_id}/host-info",
        Tier::Administrator,
    ),
    // The catalog has two tiers, package and release. Both are **the shelf** and
    // share a rung.
    ("POST", "/sw-packages", Tier::Developer),
    ("PUT", "/sw-packages/{id}", Tier::Developer),
    ("DELETE", "/sw-packages/{id}", Tier::Developer),
    ("POST", "/sw-releases", Tier::Developer),
    ("DELETE", "/sw-releases/{id}", Tier::Developer),
    // Deploy is the install axis, not a catalog operation. It validates a build
    // for deployment today; ADR-048 makes it an actual deployment.
    ("POST", "/sw-releases/{id}/deploy", Tier::Administrator),
    ("POST", "/users", Tier::Administrator),
    ("PUT", "/users/{id}", Tier::Administrator),
    // Admin lock/unlock and password reset: the user-management tier.
    // Gives an account that signed up its role.
    ("PUT", "/users/{id}/activation", Tier::Administrator),
    ("PUT", "/users/{id}/lock", Tier::Administrator),
    ("PUT", "/users/{id}/password", Tier::Administrator),
    ("DELETE", "/users/{id}", Tier::Administrator),
    ("POST", "/work-instructions", Tier::Administrator),
    ("PUT", "/work-instructions/{id}", Tier::Administrator),
    ("DELETE", "/work-instructions/{id}", Tier::Administrator),
    // Restore publish (ADR-065) edits the head, so it takes the same gate as an
    // edit.
    (
        "POST",
        "/work-instructions/{id}/versions/{version}/restore",
        Tier::Administrator,
    ),
    (
        "POST",
        "/job-templates/{id}/versions/{version}/restore",
        Tier::Administrator,
    ),
    (
        "POST",
        "/protocols/{id}/versions/{version}/restore",
        Tier::Administrator,
    ),
];

// --- source-scan inventory --------------------------------------------------

/// True when `chunk` registers `verb` as a handler — matches `post(`/`.post(`
/// but not identifier tails like `output(`.
fn has_verb(chunk: &str, verb: &str) -> bool {
    let needle = format!("{verb}(");
    let bytes = chunk.as_bytes();
    let mut from = 0;
    while let Some(found) = chunk[from..].find(&needle) {
        let at = from + found;
        let boundary = at == 0 || {
            let prev = bytes[at - 1] as char;
            !(prev.is_ascii_alphanumeric() || prev == '_')
        };
        if boundary {
            return true;
        }
        from = at + 1;
    }
    false
}

/// Extract every (METHOD, path) mutation registered by `.route()` calls in the
/// entity sources. A chunk runs from one `.route(` to the next (or to the
/// routes-fn closing brace at column 0), so handler bodies — where `fn delete(`
/// would false-match — are never scanned.
///
/// The scanner fails CLOSED: a registration form it cannot
/// classify — no recognizable method token, an `on(...)`/`*_service(...)`
/// registration, a non-literal handler variable, or a nested subdirectory —
/// panics instead of silently dropping the route from the sweep. Extend the
/// parser (and `EXPECTED`) when a new form is introduced.
fn extract_mutations() -> Vec<(String, String)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/entities");
    let mut found = Vec::new();
    for entry in std::fs::read_dir(&dir).expect("entities dir") {
        let path = entry.expect("dir entry").path();
        assert!(
            !path.is_dir(),
            "entities subdirectory {} — the sweep scanner is flat; extend it before nesting modules",
            path.display()
        );
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let content = std::fs::read_to_string(&path).expect("read entity source");
        let mut idx = 0;
        while let Some(pos) = content[idx..].find(".route(") {
            let start = idx + pos + ".route(".len();
            let rest = &content[start..];
            let end = [rest.find(".route("), rest.find("\n}")]
                .into_iter()
                .flatten()
                .min()
                .unwrap_or(rest.len());
            let chunk = &rest[..end];
            let route_path = chunk
                .split('"')
                .nth(1)
                .unwrap_or_else(|| panic!("route path literal missing in {}", path.display()))
                .to_owned();
            assert!(
                !(has_verb(chunk, "on") || chunk.contains("_service(")),
                "unclassifiable route registration for {route_path} in {} — \
                 `on(...)`/`*_service(...)` forms hide the method from the sweep scanner",
                path.display()
            );
            let mut recognized = false;
            for verb in ["get", "head", "options"] {
                recognized |= has_verb(chunk, verb);
            }
            for verb in ["post", "put", "delete", "patch"] {
                if has_verb(chunk, verb) {
                    recognized = true;
                    found.push((verb.to_uppercase(), route_path.clone()));
                }
            }
            assert!(
                recognized,
                "no method token found for route {route_path} in {} — \
                 a handler variable or new registration form would silently escape the sweep",
                path.display()
            );
            idx = start;
        }
    }
    found
}

/// Pure source scan — runs without a database so the inventory gate holds even
/// where `TEST_DATABASE_URL` is unset (CI default build).
#[test]
fn mutation_route_inventory_matches_expected() {
    let mut found = extract_mutations();
    found.sort();
    let mut expected: Vec<(String, String)> = EXPECTED
        .iter()
        .map(|(m, p, _)| ((*m).to_owned(), (*p).to_owned()))
        .collect();
    expected.sort();
    assert_eq!(
        found, expected,
        "mutation surface drifted — classify new/changed routes in EXPECTED (with a Tier)"
    );
}

// --- role probes ------------------------------------------------------------

/// Substitute every `{param}` with a fresh random UUID (also valid for string
/// params) so probes reference rows that cannot exist.
fn instantiate(path: &str) -> String {
    let mut out = String::new();
    let mut rest = path;
    while let Some(open) = rest.find('{') {
        let close = rest[open..].find('}').expect("balanced param brace") + open;
        out.push_str(&rest[..open]);
        out.push_str(&Uuid::new_v4().to_string());
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    out
}

/// A body that deserializes past the handler's extractors (handler-level tier
/// checks run after extraction) but is guaranteed to fail *after* the
/// authorization decision — reserved username, unknown references, or empty
/// required fields — so an allowed-role probe never persists anything.
fn probe_body(method: &str, path: &str) -> Option<Value> {
    match (method, path) {
        ("POST", "/solutions") => Some(json!({
            "name": "authz-sweep",
            "map_id": Uuid::new_v4(),
        })),
        ("PUT", "/solutions/{id}") => Some(json!({ "name": "authz-sweep" })),
        ("PUT", "/solutions/{id}/environment-profile") => Some(json!({ "profile": "SIMULATION" })),
        ("PUT", "/solutions/{id}/robot-assignments") => Some(json!({ "robot_assignments": [] })),
        ("PUT", "/solutions/{id}/fleet") => Some(json!({ "fleet_sw_instance_id": null })),
        // `admin` is a reserved username (422 after the gate) — the one probe
        // whose body would otherwise be creatable.
        ("POST", "/users") => Some(json!({
            "username": "admin",
            "password": "authz-sweep-pw",
            "role": "Operator",
        })),
        ("PUT", "/users/{id}") => {
            Some(json!({ "username": "authz-sweep-none", "role": "Operator" }))
        }
        // Bodies with required fields: with `{}` the extractor answers 422 **before**
        // the gate, so give the right shape pointing at nothing, and the request dies
        // **after** the gate.
        ("PUT", "/users/{id}/lock") => Some(json!({ "locked": true })),
        ("PUT", "/users/{id}/activation") => Some(json!({ "role": "Operator" })),
        ("POST", "/robot-instances/{id}/counters/part-replacements") => {
            Some(json!({ "part": "authz-sweep" }))
        }
        ("PUT", "/settings/{key}") => Some(json!({ "value": "authz-" })),
        ("PUT", "/host-clocks/{instance_id}/management") => Some(json!({ "mode": "site_it" })),
        // Names a host that does not exist: 404 after the gate, nothing synced.
        ("POST", "/host-clocks/sync") => Some(json!({ "instance_ids": [Uuid::new_v4()] })),
        // The same host twice: 422 after the gate, no pair made.
        ("POST", "/fleet-pairs") => {
            Some(json!({ "name": "authz-sweep", "main_host": "authz", "backup_host": "authz" }))
        }
        ("PUT", "/fleet-pairs/{id}/settings") => {
            Some(json!({ "ha": "off", "ha_db": "shared", "lease_ttl_secs": 10 }))
        }
        ("PUT", "/users/{id}/password") => Some(json!({ "password": "authz-sweep-pw-long" })),
        ("POST", "/robot-instances/batch") => Some(json!({
            "model_id": Uuid::new_v4(), "serial_prefix": "authz-", "start_no": 1, "count": 1
        })),
        ("PUT", "/robot-instances/{id}/model") => Some(json!({ "model_id": Uuid::new_v4() })),
        ("PUT", "/payload-instances/{id}/type") => Some(json!({ "payload_id": Uuid::new_v4() })),
        ("PUT", "/payload-instances/{id}/tracking") => {
            Some(json!({ "usage_count": 1, "seen_usage_count": 0 }))
        }
        ("POST", "/equipments/batch") => Some(json!({
            "type_id": Uuid::new_v4(), "serial_prefix": "authz-", "start_no": 1, "count": 1
        })),
        ("POST", "/payload-instances/batch") => Some(json!({
            "payload_id": Uuid::new_v4(), "serial_prefix": "authz-", "start_no": 1, "count": 1
        })),
        ("POST", "/maps/{map_id}/versions/vector") => Some(json!({
            "source": { "layers": [], "segments": [] },
            "crs": { "unit_scale": 1.0, "origin_x": 0.0, "origin_y": 0.0, "y_axis_down": false },
            "description": "authz-sweep",
        })),
        ("POST", "/maps/{map_id}/versions/blank") => {
            Some(json!({ "width_m": 1.0, "height_m": 1.0, "description": "authz-sweep" }))
        }
        ("POST", "/maps/{map_id}/versions/{version_id}/restore") => {
            Some(json!({ "description": "authz-sweep" }))
        }
        ("POST", "/maps/{map_id}/versions/{version_id}/republish") => Some(json!({
            "crs": { "unit_scale": 1.0, "origin_x": 0.0, "origin_y": 0.0, "y_axis_down": false },
        })),
        // An install has two required fields, so with `{}` the `Json` extractor
        // answers 422 **before** the gate, and the sweep would be measuring
        // deserialization rather than authorization. Point at a build that does not
        // exist so it dies **after** the gate (23503 becomes 422).
        ("POST" | "PUT", "/sw-instances" | "/sw-instances/{id}") => Some(json!({
            "artifact_id": Uuid::new_v4(),
            "host_name": "authz-sweep-none",
        })),
        // Control falls into the same trap: with `{}` there is no `verb`, so the
        // extractor answers 422 **before** the gate. Give a value from the vocabulary
        // to reach the gate (the install does not exist, so it then dies with 404).
        ("POST", "/sw-instances/{id}/control") => Some(json!({ "verb": "Stop" })),
        ("PUT", "/sw-instances/{id}/restart-option") => {
            Some(json!({ "restart_policy": "on_failure" }))
        }
        ("PUT", "/sw-instances/{id}/autostart") => Some(json!({ "enabled": true })),
        ("PUT", "/sw-packages/{id}/autostart") => Some(json!({
            "enabled": true, "start_delay_secs": 0, "start_order": 0, "after_agent_restart": false
        })),
        ("POST", "/sw-instances/{id}/install") => {
            Some(json!({ "package_id": uuid::Uuid::nil(), "version": "0.0.0" }))
        }
        // Packages fall into the same trap: a closed enum, so without it the extractor fails first.
        ("POST" | "PUT", "/sw-packages" | "/sw-packages/{id}") => Some(json!({
            "name": "",
            "target_device_type": "server",
        })),
        // Scan **succeeds** once past the gate (correctly, since it does not touch the
        // ledger). To keep the sweep's "allowed roles never succeed" rule it must die
        // **after** the gate, so give a target that is not an address (422).
        ("POST", "/agent-discovery/scan") => Some(json!({ "targets": ["not-an-address"] })),
        // Without `release_id` the `Json` extractor answers 422 **before** the gate, and
        // the sweep would measure deserialization rather than authorization (the same
        // trap as `sw-instances`).
        ("POST", "/agent-discovery/candidates/{agent_id}/approve") => {
            Some(json!({ "release_id": Uuid::new_v4() }))
        }
        ("POST", "/agent-discovery/candidates/{agent_id}/rebind") => {
            Some(json!({ "instance_id": Uuid::new_v4() }))
        }
        // Overrides fall into the same trap: without `enabled` the `Json` extractor
        // answers 422 **before** the gate. A value is needed to measure authorization
        // (allowed roles then die past the gate because the solution is not live).
        ("PUT", "/solutions/{id}/overrides/{kind}/{object_id}") => {
            Some(json!({ "enabled": false }))
        }
        ("DELETE", _) => None,
        // A waiver needs its reason to get past the extractor to the role check.
        ("PUT", "/solutions/{id}/gate-waivers/{key}") => Some(json!({ "reason": "authz-sweep" })),
        _ => Some(json!({})),
    }
}

/// Both directions of the mirror: denied roles get exactly 403, allowed roles
/// pass the gate (never 401/403) and still never succeed.
#[tokio::test]
async fn every_mutation_route_enforces_its_role_tier() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let roles = ["Operator", "Manager", "Developer", "Administrator"];
    let mut tokens = Vec::with_capacity(roles.len());
    for role in roles {
        let username = role.to_lowercase();
        tokens.push(common::role_token(&fx, &username, role).await);
    }

    for (method, path, tier) in EXPECTED {
        let uri = format!("/api/v1{}", instantiate(path));
        for (role, token) in roles.iter().zip(&tokens) {
            let reply = common::request(
                &fx.app,
                method,
                &uri,
                probe_body(method, path),
                common::Opts {
                    token: Some(token),
                    ..common::Opts::default()
                },
            )
            .await;
            if tier.allows(role) {
                assert!(
                    reply.status != StatusCode::FORBIDDEN
                        && reply.status != StatusCode::UNAUTHORIZED,
                    "{method} {path}: {role} is inside tier {tier:?} but was refused \
                     ({}) — gate drifted from the canonical matrix",
                    reply.status
                );
                assert!(
                    reply.status.is_client_error() || reply.status.is_server_error(),
                    "{method} {path}: probe as {role} unexpectedly succeeded ({}) — \
                     probe bodies must never mutate; body = {}",
                    reply.status,
                    reply.body
                );
            } else {
                assert_eq!(
                    reply.status,
                    StatusCode::FORBIDDEN,
                    "{method} {path}: {role} is outside tier {tier:?} but got {} — \
                     body = {}",
                    reply.status,
                    reply.body
                );
            }
        }
    }
}

/// The robot alarm catalog is read as the robot models are: by every role, and by nobody
/// who is not logged in.
#[tokio::test]
async fn the_robot_alarm_catalog_is_read_by_every_role() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let mut readers = vec![(None, StatusCode::UNAUTHORIZED)];
    for role in ["Operator", "Manager", "Administrator", "Developer"] {
        let token = common::role_token(&fx, &format!("alarms-{role}"), role).await;
        readers.push((Some(token), StatusCode::OK));
    }
    for path in ["/api/v1/robot-alarm-catalog", "/api/v1/robot-models"] {
        for (token, expected) in &readers {
            let opts = common::Opts {
                token: token.as_deref(),
                ..common::Opts::default()
            };
            let reply = common::request(&fx.app, "GET", path, None, opts).await;
            assert_eq!(reply.status, *expected, "{path}: {}", reply.body);
        }
    }
}

/// A user's activity trail (failed logins, role changes) is readable by its owner
/// and by Administrator and above; anyone else gets 403.
#[tokio::test]
async fn activity_trail_is_for_its_owner_and_administrators() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let operator = common::role_token(&fx, "trail-operator", "Operator").await;
    let manager = common::role_token(&fx, "trail-manager", "Manager").await;
    let admin = common::role_token(&fx, "trail-admin", "Administrator").await;
    let id_of = |tag: &str| {
        let pool = fx.pool.clone();
        let username = common::stable_name(tag);
        async move {
            sqlx::query_scalar::<_, Uuid>("SELECT id FROM users WHERE username = $1")
                .bind(username)
                .fetch_one(&pool)
                .await
                .expect("seeded user id")
        }
    };
    let operator_id = id_of("trail-operator").await;
    let manager_id = id_of("trail-manager").await;
    let get = |token: &str, id: Uuid| {
        let app = fx.app.clone();
        let token = token.to_owned();
        async move {
            common::request(
                &app,
                "GET",
                &format!("/api/v1/users/{id}/activities"),
                None,
                common::Opts {
                    token: Some(&token),
                    ..common::Opts::default()
                },
            )
            .await
            .status
        }
    };
    assert_eq!(
        get(&operator, operator_id).await,
        StatusCode::OK,
        "own trail"
    );
    assert_eq!(
        get(&operator, manager_id).await,
        StatusCode::FORBIDDEN,
        "another's trail"
    );
    assert_eq!(
        get(&manager, operator_id).await,
        StatusCode::FORBIDDEN,
        "Manager is below the tier"
    );
    assert_eq!(
        get(&admin, operator_id).await,
        StatusCode::OK,
        "Administrator reads any trail"
    );
}
