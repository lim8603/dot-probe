//! Promotion gate catalogue: what the gate checks, and the shape of one
//! recorded check.
//!
//! The gate record is a list, not a fixed set of flags: a new check is one more
//! [`CheckSpec`] here plus its evaluation (`gate_checks`, `gate_geometry` or
//! `solutions::evaluate_gate`), and the schema stays as it is. A check the server
//! cannot run yet is recorded `skipped` with the reason, never `passed`: a green
//! light nobody ran is worse than an honest gap. See ADR-075.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

/// The five groups the promotion checklist shows. See ADR-075.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum GateGroup {
    Composition,
    RouteGraph,
    Geometry,
    PortsInstructions,
    Simulation,
}

/// `Blocking` fails the gate; `Advisory` is shown and never blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum GateSeverity {
    Blocking,
    Advisory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CheckStatus {
    Passed,
    Failed,
    /// No engine or no data to judge with; `detail` says which.
    Skipped,
    /// Failed, but this solution excuses this check (`solutions.gate_waivers`).
    Waived,
}

/// One catalogue entry. `key` is the wire and locale identifier.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
pub struct CheckSpec {
    #[schema(value_type = String)]
    pub key: &'static str,
    pub group: GateGroup,
    pub severity: GateSeverity,
}

const fn spec_of(key: &'static str, group: GateGroup, severity: GateSeverity) -> CheckSpec {
    CheckSpec {
        key,
        group,
        severity,
    }
}

pub const ROBOTS_ASSIGNED: &str = "robots_assigned";
pub const ROBOTS_FIT_NODES: &str = "robots_fit_nodes";
pub const CHARGERS_ENOUGH: &str = "chargers_enough";
pub const PAYLOAD_HANDLING_COVERED: &str = "payload_handling_covered";
pub const PAYLOAD_WEIGHT_SET: &str = "payload_weight_set";
pub const PAYLOAD_TIPPING_COMPUTABLE: &str = "payload_tipping_computable";
pub const MODEL_TIPPING_COMPUTABLE: &str = "model_tipping_computable";
pub const BATTERY_SWAP_ENOUGH: &str = "battery_swap_enough";
pub const DEVIATION_LIMITS_SET: &str = "deviation_limits_set";
pub const LIVE_FLEET: &str = "live_fleet";
pub const POLICY_VALID: &str = "policy_valid";
pub const POLICY_KEYS_KNOWN: &str = "policy_keys_known";
pub const ROUTE_CONNECTED: &str = "route_connected";
pub const LINKS_UNIQUE: &str = "links_unique";
pub const LINK_SPEED_POSITIVE: &str = "link_speed_positive";
pub const LINKS_NOT_CROSSING: &str = "links_not_crossing";
pub const PORT_REACHABLE: &str = "port_reachable";
pub const DOCK_SHAPE: &str = "dock_shape";
pub const WAIT_NODES_ENOUGH: &str = "wait_nodes_enough";
pub const DOOR_DRAWN: &str = "door_drawn";
pub const DOOR_LINKS_SPEED_LIMITED: &str = "door_links_speed_limited";
pub const NODE_PAIRS_SETTLED: &str = "node_pairs_settled";
pub const NODE_PAIRS_HELD_TOGETHER: &str = "node_pairs_held_together";
pub const PARALLEL_LINKS_SPACED: &str = "parallel_links_spaced";
pub const TWO_WAY_LINK_WIDE: &str = "two_way_link_wide";
pub const TURNING_RADIUS_FITS: &str = "turning_radius_fits";
pub const CURVES_ABOVE_RADIUS_FLOOR: &str = "curves_above_radius_floor";
pub const LINKS_AVOID_WALLS: &str = "links_avoid_walls";
pub const DOOR_WIDE_ENOUGH: &str = "door_wide_enough";
pub const DOOR_LEAF_CLEAR: &str = "door_leaf_clear";
pub const RF_PORT_HAS_PROTOCOL: &str = "rf_port_has_protocol";
pub const SIGNAL_LESS_PORT_EVIDENCE: &str = "signal_less_port_evidence";
pub const INSTRUCTION_TARGETS_RESOLVE: &str = "instruction_targets_resolve";
pub const JOB_TEMPLATES_HAVE_STEPS: &str = "job_templates_have_steps";
pub const PINS_RESOLVE: &str = "pins_resolve";
pub const BACKGROUND_ASSEMBLES: &str = "background_assembles";
pub const RECORDED_PORTS_CURRENT: &str = "recorded_ports_current";
pub const REPLAY: &str = "replay";
pub const BENCHMARK: &str = "benchmark";
pub const CONTRACT: &str = "contract";

/// Everything the gate knows how to record, in display order.
///
/// The field checks are evaluated in `gate_checks`, the geometry checks in
/// `gate_geometry`, and `live_fleet`, `route_connected`, `background_assembles`,
/// `recorded_ports_current` and `pins_resolve` in `solutions::evaluate_gate`. `replay`, `benchmark` and
/// `contract` are recorded `skipped` until the simulation engines exist.
pub const CATALOG: &[CheckSpec] = &[
    spec_of(
        ROBOTS_ASSIGNED,
        GateGroup::Composition,
        GateSeverity::Blocking,
    ),
    spec_of(
        ROBOTS_FIT_NODES,
        GateGroup::Composition,
        GateSeverity::Blocking,
    ),
    spec_of(
        CHARGERS_ENOUGH,
        GateGroup::Composition,
        GateSeverity::Advisory,
    ),
    spec_of(
        PAYLOAD_HANDLING_COVERED,
        GateGroup::Composition,
        GateSeverity::Blocking,
    ),
    spec_of(
        PAYLOAD_WEIGHT_SET,
        GateGroup::Composition,
        GateSeverity::Blocking,
    ),
    spec_of(
        PAYLOAD_TIPPING_COMPUTABLE,
        GateGroup::Composition,
        GateSeverity::Advisory,
    ),
    spec_of(
        MODEL_TIPPING_COMPUTABLE,
        GateGroup::Composition,
        GateSeverity::Advisory,
    ),
    spec_of(
        BATTERY_SWAP_ENOUGH,
        GateGroup::Composition,
        GateSeverity::Advisory,
    ),
    spec_of(
        DEVIATION_LIMITS_SET,
        GateGroup::Composition,
        GateSeverity::Blocking,
    ),
    spec_of(LIVE_FLEET, GateGroup::Composition, GateSeverity::Blocking),
    spec_of(POLICY_VALID, GateGroup::Composition, GateSeverity::Blocking),
    spec_of(
        POLICY_KEYS_KNOWN,
        GateGroup::Composition,
        GateSeverity::Advisory,
    ),
    spec_of(
        ROUTE_CONNECTED,
        GateGroup::RouteGraph,
        GateSeverity::Blocking,
    ),
    spec_of(LINKS_UNIQUE, GateGroup::RouteGraph, GateSeverity::Blocking),
    spec_of(
        LINK_SPEED_POSITIVE,
        GateGroup::RouteGraph,
        GateSeverity::Blocking,
    ),
    spec_of(
        LINKS_NOT_CROSSING,
        GateGroup::RouteGraph,
        GateSeverity::Advisory,
    ),
    spec_of(
        PORT_REACHABLE,
        GateGroup::RouteGraph,
        GateSeverity::Blocking,
    ),
    spec_of(DOCK_SHAPE, GateGroup::RouteGraph, GateSeverity::Blocking),
    spec_of(
        WAIT_NODES_ENOUGH,
        GateGroup::RouteGraph,
        GateSeverity::Advisory,
    ),
    spec_of(DOOR_DRAWN, GateGroup::RouteGraph, GateSeverity::Blocking),
    spec_of(
        DOOR_LINKS_SPEED_LIMITED,
        GateGroup::RouteGraph,
        GateSeverity::Blocking,
    ),
    spec_of(
        NODE_PAIRS_SETTLED,
        GateGroup::Geometry,
        GateSeverity::Blocking,
    ),
    spec_of(
        NODE_PAIRS_HELD_TOGETHER,
        GateGroup::Geometry,
        GateSeverity::Advisory,
    ),
    spec_of(
        PARALLEL_LINKS_SPACED,
        GateGroup::Geometry,
        GateSeverity::Blocking,
    ),
    spec_of(
        TWO_WAY_LINK_WIDE,
        GateGroup::Geometry,
        GateSeverity::Blocking,
    ),
    spec_of(
        TURNING_RADIUS_FITS,
        GateGroup::Geometry,
        GateSeverity::Blocking,
    ),
    spec_of(
        CURVES_ABOVE_RADIUS_FLOOR,
        GateGroup::Geometry,
        GateSeverity::Blocking,
    ),
    spec_of(
        LINKS_AVOID_WALLS,
        GateGroup::Geometry,
        GateSeverity::Blocking,
    ),
    spec_of(
        DOOR_WIDE_ENOUGH,
        GateGroup::Geometry,
        GateSeverity::Blocking,
    ),
    spec_of(DOOR_LEAF_CLEAR, GateGroup::Geometry, GateSeverity::Blocking),
    spec_of(
        RF_PORT_HAS_PROTOCOL,
        GateGroup::PortsInstructions,
        GateSeverity::Blocking,
    ),
    spec_of(
        SIGNAL_LESS_PORT_EVIDENCE,
        GateGroup::PortsInstructions,
        GateSeverity::Blocking,
    ),
    spec_of(
        INSTRUCTION_TARGETS_RESOLVE,
        GateGroup::PortsInstructions,
        GateSeverity::Blocking,
    ),
    spec_of(
        JOB_TEMPLATES_HAVE_STEPS,
        GateGroup::PortsInstructions,
        GateSeverity::Blocking,
    ),
    spec_of(
        PINS_RESOLVE,
        GateGroup::PortsInstructions,
        GateSeverity::Blocking,
    ),
    spec_of(
        BACKGROUND_ASSEMBLES,
        GateGroup::PortsInstructions,
        GateSeverity::Blocking,
    ),
    spec_of(
        RECORDED_PORTS_CURRENT,
        GateGroup::PortsInstructions,
        GateSeverity::Advisory,
    ),
    spec_of(REPLAY, GateGroup::Simulation, GateSeverity::Blocking),
    spec_of(BENCHMARK, GateGroup::Simulation, GateSeverity::Blocking),
    spec_of(CONTRACT, GateGroup::Simulation, GateSeverity::Blocking),
];

#[must_use]
pub fn spec(key: &str) -> Option<&'static CheckSpec> {
    CATALOG.iter().find(|s| s.key == key)
}

fn position(key: &str) -> usize {
    CATALOG
        .iter()
        .position(|s| s.key == key)
        .unwrap_or(CATALOG.len())
}

/// Message codes a check's `detail_code` may carry (ADR-076). The client
/// translates each under `server.<code>`; a test holds the locales to this list.
pub mod detail_codes {
    /// The policy holds a value outside its key's vocabulary or range, or is
    /// no JSON object: the fleet refuses its hand-over. Params: `reason`.
    pub const POLICY_INVALID: &str = "gate.policy_invalid";

    /// The policy holds keys no fleet option has: the fleet takes it but acts
    /// on none of them. Params: `keys`.
    pub const POLICY_UNKNOWN_KEYS: &str = "gate.policy_unknown_keys";

    /// Declared job templates with no step the fleet can run. Params: `count`,
    /// `names`.
    pub const JOB_TEMPLATES_WITHOUT_STEPS: &str = "gate.job_templates_without_steps";

    /// Declared job templates with a step the fleet cannot run (an action it does
    /// not know, or no target), which it therefore does not install. Params:
    /// `count`, `names`.
    pub const JOB_TEMPLATES_UNUSABLE_STEPS: &str = "gate.job_templates_unusable_steps";

    /// A passed `live_fleet`: the promotion takes the displaced live solution's
    /// fleet. Params: `solution`, `fleet` (its host names).
    pub const LIVE_FLEET_INHERITED: &str = "gate.live_fleet_inherited";

    /// A passed `live_fleet` with no fleet install chosen. No longer given — a live
    /// solution needs a main install (ADR-082) — but verdicts recorded before
    /// still carry it.
    pub const LIVE_FLEET_DEFAULT: &str = "gate.live_fleet_default";

    /// A failed `live_fleet`: a first live solution with no main fleet install.
    pub const LIVE_FLEET_MISSING: &str = "gate.live_fleet_missing";

    /// A failed `live_fleet`: the displaced live solution, whose fleet a new version
    /// takes, names no main fleet install. Params: `solution`.
    pub const LIVE_FLEET_MISSING_INHERITED: &str = "gate.live_fleet_missing_inherited";

    /// A failed `live_fleet`: the chosen install is another background's live
    /// fleet. Params: `host`, `solution`, `background`.
    pub const LIVE_FLEET_RESERVED: &str = "gate.live_fleet_reserved";

    /// A failed `recorded_ports_current`: ports of the pack a rollback brings back
    /// whose unit facts the site has changed since. Params: `count`, `ports` (each
    /// named with the keys that differ).
    pub const RECORDED_PORTS_CHANGED: &str = "gate.recorded_ports_changed";

    /// A skipped `recorded_ports_current`: the rollback has no pack to compare.
    pub const RECORDED_PORTS_UNKNOWN: &str = "gate.recorded_ports_unknown";

    /// A failed `payload_weight_set`: declared payloads with no weight. Params:
    /// `count`, `names`.
    pub const PAYLOAD_WEIGHT_MISSING: &str = "gate.payload_weight_missing";

    /// A skipped payload check: the solution declares no payload it carries.
    pub const PAYLOADS_NOT_DECLARED: &str = "gate.payloads_not_declared";

    /// A failed `payload_tipping_computable`: declared payloads lacking the
    /// length, width, or height (or centre of gravity) tipping is worked out
    /// from. Params: `count`, `names`.
    pub const PAYLOAD_SIZE_MISSING: &str = "gate.payload_size_missing";

    /// A failed `model_tipping_computable`: assigned models that carry loads but
    /// lack a support width, deck height or body centre of gravity. Params:
    /// `count`, `names`.
    pub const MODEL_STANCE_MISSING: &str = "gate.model_stance_missing";

    /// A skipped `model_tipping_computable`: no assigned unit carries a load on
    /// board.
    pub const NO_CARRYING_MODEL: &str = "gate.no_carrying_model";

    /// A skipped door check: no equipment runs a door's protocol.
    pub const NO_DOORS: &str = "gate.no_doors";

    /// A skipped door size check: no assigned model carries the PIO module of
    /// any door's medium, so no robot drives through one.
    pub const NO_DOOR_PASSERS: &str = "gate.no_door_passers";

    /// A failed `door_drawn`: placements whose door ports do not make a door the
    /// fleet routes through. Params: `count`, `doors`.
    pub const DOORS_MISDRAWN: &str = "gate.doors_misdrawn";

    /// A failed `door_links_speed_limited`: links through a door with no speed
    /// limit. Params: `count`, `links`.
    pub const DOOR_LINKS_UNLIMITED: &str = "gate.door_links_unlimited";

    /// A failed door size check: door types without the width or depth it reads.
    /// Params: `count`, `doors`.
    pub const DOOR_SIZE_MISSING: &str = "gate.door_size_missing";

    /// A failed `door_wide_enough`. Params: `count`, `doors` (each with its width
    /// and the widest model through it).
    pub const DOORS_TOO_NARROW: &str = "gate.doors_too_narrow";

    /// A failed `door_leaf_clear`. Params: `count`, `nodes` (each with its door
    /// and how much farther from the door it must stand).
    pub const DOOR_LEAF_REACHES: &str = "gate.door_leaf_reaches";

    /// A failed `wait_nodes_enough` with enough wait nodes in all: models with
    /// fewer wait nodes they may use than robots. Params: `count`, `names`
    /// (each with its wait nodes and robots).
    pub const WAIT_NODES_SHORT_FOR_MODEL: &str = "gate.wait_nodes_short_for_model";

    /// A failed `node_pairs_settled`: interfering node pairs traffic cannot hold
    /// as one. Params: `count`, `pairs` (each with its gap and the equipment
    /// whose two ports they are, or the route a robot on one cuts).
    pub const NODE_PAIRS_UNSETTLED: &str = "gate.node_pairs_unsettled";

    /// A failed `node_pairs_held_together`: interfering node pairs traffic holds
    /// as one. Params: `count`, `pairs` (each with its gap and models).
    pub const NODE_PAIRS_HELD: &str = "gate.node_pairs_held";

    /// Every code above.
    pub const ALL: &[&str] = &[
        POLICY_INVALID,
        POLICY_UNKNOWN_KEYS,
        NODE_PAIRS_UNSETTLED,
        NODE_PAIRS_HELD,
        WAIT_NODES_SHORT_FOR_MODEL,
        PAYLOAD_WEIGHT_MISSING,
        PAYLOADS_NOT_DECLARED,
        PAYLOAD_SIZE_MISSING,
        MODEL_STANCE_MISSING,
        NO_CARRYING_MODEL,
        JOB_TEMPLATES_WITHOUT_STEPS,
        JOB_TEMPLATES_UNUSABLE_STEPS,
        LIVE_FLEET_INHERITED,
        LIVE_FLEET_DEFAULT,
        LIVE_FLEET_MISSING,
        LIVE_FLEET_MISSING_INHERITED,
        LIVE_FLEET_RESERVED,
        RECORDED_PORTS_CHANGED,
        RECORDED_PORTS_UNKNOWN,
        NO_DOORS,
        NO_DOOR_PASSERS,
        DOORS_MISDRAWN,
        DOOR_LINKS_UNLIMITED,
        DOOR_SIZE_MISSING,
        DOORS_TOO_NARROW,
        DOOR_LEAF_REACHES,
    ];
}

/// One recorded check: one element of `promotion_gates.checks`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CheckResult {
    pub key: String,
    pub group: GateGroup,
    pub severity: GateSeverity,
    pub status: CheckStatus,
    /// Why it failed, or why it could not run: the actionable text. With a
    /// `detail_code`, the English fallback for it (ADR-076).
    pub detail: Option<String>,
    /// The waiver's reason when `status == Waived`.
    pub waiver_reason: Option<String>,
    /// Message code the screen translates `detail` from (ADR-076). Absent on
    /// checks not yet moved to codes and on records made before them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail_code: Option<String>,
    /// Named values the `detail_code` message fills in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<std::collections::HashMap<String, serde_json::Value>>)]
    pub detail_params: Option<serde_json::Value>,
}

impl CheckResult {
    #[must_use]
    pub fn new(spec: &CheckSpec, status: CheckStatus, detail: Option<String>) -> Self {
        Self {
            key: spec.key.to_owned(),
            group: spec.group,
            severity: spec.severity,
            status,
            detail,
            waiver_reason: None,
            detail_code: None,
            detail_params: None,
        }
    }

    /// A failure told as a message code with its params, `fallback` being the
    /// English text for logs and screens without the code (ADR-076).
    #[must_use]
    pub fn failed_with_code(
        key: &'static str,
        code: &'static str,
        params: serde_json::Value,
        fallback: impl Into<String>,
    ) -> Self {
        Self {
            detail_code: Some(code.to_owned()),
            detail_params: Some(params),
            ..Self::failed(key, fallback)
        }
    }

    /// A pass that says something worth reading — what the promotion will do —
    /// as a message code with its params and an English `fallback` (ADR-076).
    #[must_use]
    pub fn passed_with_code(
        key: &'static str,
        code: &'static str,
        params: serde_json::Value,
        fallback: impl Into<String>,
    ) -> Self {
        Self {
            detail: Some(fallback.into()),
            detail_code: Some(code.to_owned()),
            detail_params: Some(params),
            ..Self::passed(key)
        }
    }

    #[must_use]
    pub fn passed(key: &'static str) -> Self {
        Self::new(known(key), CheckStatus::Passed, None)
    }

    #[must_use]
    pub fn failed(key: &'static str, detail: impl Into<String>) -> Self {
        Self::new(known(key), CheckStatus::Failed, Some(detail.into()))
    }

    #[must_use]
    pub fn skipped(key: &'static str, why: impl Into<String>) -> Self {
        Self::new(known(key), CheckStatus::Skipped, Some(why.into()))
    }

    /// A skip told as a message code with its params and an English `fallback`
    /// (ADR-076).
    #[must_use]
    pub fn skipped_with_code(
        key: &'static str,
        code: &'static str,
        params: serde_json::Value,
        fallback: impl Into<String>,
    ) -> Self {
        Self {
            detail_code: Some(code.to_owned()),
            detail_params: Some(params),
            ..Self::skipped(key, fallback)
        }
    }
}

/// Catalogue lookup for a key the caller spelled as a constant above.
fn known(key: &'static str) -> &'static CheckSpec {
    // RATIONALE: the constants above are the only callers, and each one is a
    // CATALOG entry — a miss is a programming error, not runtime input.
    #[allow(clippy::expect_used)]
    spec(key).expect("gate check key is in CATALOG")
}

/// Gate pass rule: force approval, or no blocking check failed.
/// `skipped` and `waived` never fail the gate; `advisory` never does either.
/// See ADR-075.
#[must_use]
pub fn passes(checks: &[CheckResult], force_approved: bool) -> bool {
    force_approved
        || !checks
            .iter()
            .any(|c| c.severity == GateSeverity::Blocking && c.status == CheckStatus::Failed)
}

/// One excused check on a solution (`solutions.gate_waivers` element).
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct GateWaiver {
    pub key: String,
    pub reason: String,
    pub waived_by: Uuid,
    pub waived_at: DateTime<Utc>,
}

/// A failed check the solution excuses becomes `waived`; a waiver on a check
/// that passed is left unused (the record keeps the honest `passed`).
pub fn apply_waivers(checks: &mut [CheckResult], waivers: &[GateWaiver]) {
    for check in checks.iter_mut() {
        if check.status != CheckStatus::Failed {
            continue;
        }
        if let Some(w) = waivers.iter().find(|w| w.key == check.key) {
            check.status = CheckStatus::Waived;
            check.waiver_reason = Some(w.reason.clone());
        }
    }
}

/// Catalogue order, so a record reads the same way the checklist does.
pub fn sort_by_catalog(checks: &mut [CheckResult]) {
    checks.sort_by_key(|c| position(&c.key));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the screen reads for the gate: every catalogue key names its row and
    /// every detail code has its message, in all three languages (ADR-076). A
    /// missing one shows a raw key only in that language.
    #[test]
    fn every_key_and_detail_code_is_translated() {
        let root =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/src/locales");
        for lang in ["ko", "en", "zh"] {
            let path = root.join(lang).join("solution.json");
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let locale: serde_json::Value = serde_json::from_str(&text).expect("locale JSON");
            let at = |dotted: &str| {
                dotted
                    .split('.')
                    .try_fold(&locale, |node, part| node.get(part))
                    .and_then(serde_json::Value::as_str)
                    .is_some()
            };
            for spec in CATALOG {
                assert!(
                    at(&format!("gate.checks.{}", spec.key)),
                    "{lang}: gate.checks.{}",
                    spec.key
                );
            }
            for code in detail_codes::ALL {
                assert!(at(&format!("server.{code}")), "{lang}: server.{code}");
            }
        }
    }

    #[test]
    fn a_failed_blocking_check_fails_the_gate_unless_forced() {
        let checks = vec![
            CheckResult::passed(ROUTE_CONNECTED),
            CheckResult::failed(PINS_RESOLVE, "x"),
        ];
        assert!(!passes(&checks, false));
        assert!(passes(&checks, true));
    }

    #[test]
    fn skipped_and_waived_do_not_fail_the_gate() {
        let mut checks = vec![
            CheckResult::skipped(REPLAY, "no engine"),
            CheckResult::failed(ROUTE_CONNECTED, "island"),
        ];
        assert!(!passes(&checks, false));
        apply_waivers(
            &mut checks,
            &[GateWaiver {
                key: ROUTE_CONNECTED.to_owned(),
                reason: "known dead end, fenced".to_owned(),
                waived_by: Uuid::nil(),
                waived_at: Utc::now(),
            }],
        );
        assert_eq!(checks[1].status, CheckStatus::Waived);
        assert_eq!(
            checks[1].waiver_reason.as_deref(),
            Some("known dead end, fenced")
        );
        assert!(passes(&checks, false));
    }

    #[test]
    fn a_waiver_never_upgrades_a_pass_or_a_skip() {
        let mut checks = vec![
            CheckResult::passed(PINS_RESOLVE),
            CheckResult::skipped(REPLAY, "-"),
        ];
        apply_waivers(
            &mut checks,
            &[GateWaiver {
                key: PINS_RESOLVE.to_owned(),
                reason: "r".to_owned(),
                waived_by: Uuid::nil(),
                waived_at: Utc::now(),
            }],
        );
        assert_eq!(checks[0].status, CheckStatus::Passed);
        assert!(checks[0].waiver_reason.is_none());
        assert_eq!(checks[1].status, CheckStatus::Skipped);
    }

    #[test]
    fn catalog_keys_are_unique_and_serialize_snake_case() {
        let mut keys: Vec<&str> = CATALOG.iter().map(|s| s.key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), CATALOG.len());
        let json = serde_json::to_value(CheckResult::passed(ROUTE_CONNECTED)).unwrap_or_default();
        assert_eq!(json["group"], "route_graph");
        assert_eq!(json["severity"], "blocking");
        assert_eq!(json["status"], "passed");
    }
}
