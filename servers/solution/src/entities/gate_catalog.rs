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

use crate::message_codes::Message;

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
pub const CHARGERS_TAKE_MODELS: &str = "chargers_take_models";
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
pub const PORTS_TOLD_APART: &str = "ports_told_apart";
pub const PUT_AWAY_PORT_USABLE: &str = "put_away_port_usable";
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
        CHARGERS_TAKE_MODELS,
        GateGroup::Composition,
        GateSeverity::Blocking,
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
        PORTS_TOLD_APART,
        GateGroup::PortsInstructions,
        GateSeverity::Advisory,
    ),
    spec_of(
        PUT_AWAY_PORT_USABLE,
        GateGroup::PortsInstructions,
        GateSeverity::Advisory,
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

/// Message codes a check's `detail_code`, or a message among its params, may carry
/// (ADR-076). The client translates each under `server.<code>`; a test holds the
/// locales to this list.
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
    /// as one. Params: `count`, `pairs` (each a [`NODE_PAIR_HELD`]).
    pub const NODE_PAIRS_HELD: &str = "gate.node_pairs_held";

    /// One entry of [`NODE_PAIRS_HELD`]. Params: `a`, `b`, `gap` (m), `models`.
    pub const NODE_PAIR_HELD: &str = "gate.node_pair_held";

    /// The last entry of a list cut short. Params: `count` (the entries left out).
    pub const AND_MORE: &str = "gate.and_more";

    /// A model named with the payload it is judged loaded with. Params: `model`,
    /// `payload`.
    pub const LOADED_MODEL: &str = "gate.loaded_model";

    /// A skipped layout check: the overlay is missing or fails its structure
    /// check.
    pub const OVERLAY_UNCHECKED: &str = "gate.overlay_unchecked";

    /// A skipped size check: no assigned model has its width and depth.
    pub const NO_DIMENSIONS: &str = "gate.no_dimensions";

    /// A failed `robots_assigned`.
    pub const NO_ROBOTS: &str = "gate.no_robots";

    /// A failed `robots_fit_nodes`. Params: `robots`, `nodes`.
    pub const TOO_FEW_NODES: &str = "gate.too_few_nodes";

    /// A failed `chargers_enough`. Params: `chargers`, `need`, `robots`,
    /// `percent`.
    pub const TOO_FEW_CHARGERS: &str = "gate.too_few_chargers";

    /// A skipped `chargers_take_models`: no charger is placed.
    pub const NO_CHARGER_PLACED: &str = "gate.no_charger_placed";

    /// A failed `chargers_take_models`: assigned models no placed charger's type
    /// lists. Params: `count`, `names`.
    pub const MODELS_WITHOUT_CHARGER: &str = "gate.models_without_charger";

    /// A skipped check of the driving models: no assigned model drives.
    pub const NO_DRIVING_MODEL: &str = "gate.no_driving_model";

    /// A failed `deviation_limits_set`. Params: `count`, `names`.
    pub const DEVIATION_LIMITS_MISSING: &str = "gate.deviation_limits_missing";

    /// A skipped `battery_swap_enough`: no swap station is placed.
    pub const NO_SWAP_STATION: &str = "gate.no_swap_station";

    /// A skipped `battery_swap_enough`: models without their working and charging
    /// times. Params: `count`, `names`.
    pub const MODEL_CYCLE_MISSING: &str = "gate.model_cycle_missing";

    /// A skipped `battery_swap_enough`: swap stations without a spare count.
    /// Params: `count`, `names`.
    pub const STATION_SPARES_MISSING: &str = "gate.station_spares_missing";

    /// A swap station placement with neither a unit nor a label, as a name.
    pub const UNNAMED_SWAP_STATION: &str = "gate.unnamed_swap_station";

    /// A failed `battery_swap_enough`. Params: `spares`, `need`, `units`.
    pub const TOO_FEW_SPARE_BATTERIES: &str = "gate.too_few_spare_batteries";

    /// A skipped `policy_keys_known`: the policy does not read.
    pub const POLICY_UNREAD: &str = "gate.policy_unread";

    /// A failed `payload_handling_covered`: declared payloads that are not in the
    /// master data. Params: `count`.
    pub const PAYLOADS_GONE: &str = "gate.payloads_gone";

    /// A failed `payload_handling_covered`: job templates whose orders carry a payload
    /// the solution does not declare. Params: `count`, `names`.
    pub const JOB_TEMPLATE_PAYLOAD_UNDECLARED: &str = "gate.job_template_payload_undeclared";

    /// A failed `payload_handling_covered`. Params: `count`, `payloads` (each a
    /// [`PAYLOAD_NO_FORKLIFT`], a [`PAYLOAD_NO_SLOT`], a [`PAYLOAD_NO_SLOT_TAKES`] or a
    /// [`PAYLOAD_TOO_HEAVY`]).
    pub const PAYLOADS_UNCARRIED: &str = "gate.payloads_uncarried";

    /// A pallet with no forklift to take it. Params: `name`.
    pub const PAYLOAD_NO_FORKLIFT: &str = "gate.payload_no_forklift";

    /// A payload with no robot that has a load slot. Params: `name`.
    pub const PAYLOAD_NO_SLOT: &str = "gate.payload_no_slot";

    /// A payload whose type no slot takes. Params: `name`.
    pub const PAYLOAD_NO_SLOT_TAKES: &str = "gate.payload_no_slot_takes";

    /// A payload heavier than every robot whose slot takes it is rated for. Params:
    /// `name`, `weight` (kg).
    pub const PAYLOAD_TOO_HEAVY: &str = "gate.payload_too_heavy";

    /// A skipped `payload_handling_covered`: payloads without their handling.
    /// Params: `count`, `names`.
    pub const PAYLOAD_HANDLING_MISSING: &str = "gate.payload_handling_missing";

    /// A failed `wait_nodes_enough`: fewer wait nodes in all than robots. Params:
    /// `nodes`, `robots`.
    pub const TOO_FEW_WAIT_NODES: &str = "gate.too_few_wait_nodes";

    /// A failed `links_unique`. Params: `count`, `links`.
    pub const LINKS_DUPLICATED: &str = "gate.links_duplicated";

    /// A failed `link_speed_positive`. Params: `count`, `links`.
    pub const LINKS_ZERO_SPEED: &str = "gate.links_zero_speed";

    /// A failed `links_not_crossing`. Params: `count`, `pairs`.
    pub const LINKS_CROSSING: &str = "gate.links_crossing";

    /// A failed `port_reachable`. Params: `count`, `ports` (each a
    /// [`PORT_NODE_OFF`] or a [`PORT_NO_INBOUND`]).
    pub const PORTS_UNREACHABLE: &str = "gate.ports_unreachable";

    /// A port whose contact node is switched off. Params: `port`, `node`.
    pub const PORT_NODE_OFF: &str = "gate.port_node_off";

    /// A port whose contact node no link arrives at. Params: `port`, `node`.
    pub const PORT_NO_INBOUND: &str = "gate.port_no_inbound";

    /// A failed `dock_shape`. Params: `count`, `ports` (each a [`DOCK_WRONG`]).
    pub const DOCKS_WRONG: &str = "gate.docks_wrong";

    /// The ports on one contact node and what is wrong there. Params: `ports`,
    /// `contact`, `why` (each one of the dock reasons below).
    pub const DOCK_WRONG: &str = "gate.dock_wrong";

    /// The contact node is not marked `dock`.
    pub const DOCK_NOT_MARKED: &str = "gate.dock_not_marked";

    /// The contact node is not marked `no-rotation`.
    pub const DOCK_ROTATION_ALLOWED: &str = "gate.dock_rotation_allowed";

    /// The contact node is not a dead end of one entry node. Params: `ins`,
    /// `outs`.
    pub const DOCK_NOT_DEAD_END: &str = "gate.dock_not_dead_end";

    /// The links into and out of the dock are not both driven precisely.
    pub const DOCK_NOT_PRECISE: &str = "gate.dock_not_precise";

    /// A link into or out of the dock is a curve.
    pub const DOCK_CURVED: &str = "gate.dock_curved";

    /// The entry link is no longer than the contact's arrival radius. Params:
    /// `length`, `radius` (m).
    pub const DOCK_ENTRY_SHORT: &str = "gate.dock_entry_short";

    /// The two arrival radii do not fit in the entry link. Params:
    /// `entry_radius`, `radius`, `length` (m).
    pub const DOCK_RADII_OVERLAP: &str = "gate.dock_radii_overlap";

    /// The robot arrives and leaves with different headings. Params: `degrees`.
    pub const DOCK_HEADING_DIFFERS: &str = "gate.dock_heading_differs";

    /// A port without its offset from the contact node.
    pub const DOCK_OFFSET_MISSING: &str = "gate.dock_offset_missing";

    /// A failed `rf_port_has_protocol`. Params: `count`, `names`.
    pub const PORTS_WITHOUT_PROTOCOL: &str = "gate.ports_without_protocol";

    /// A failed `signal_less_port_evidence`. Params: `count`, `names`.
    pub const PORTS_UNWITNESSED: &str = "gate.ports_unwitnessed";

    /// A failed `ports_told_apart`. Params: `count`, `nodes` (each a
    /// [`NODE_PORTS_ALIKE`]).
    pub const PORTS_ALIKE: &str = "gate.ports_alike";

    /// Ports of one contact node that no level tells apart. Params: `node`,
    /// `ports`.
    pub const NODE_PORTS_ALIKE: &str = "gate.node_ports_alike";

    /// A skipped `put_away_port_usable`: no declared payload type whose identifier is read is
    /// put away, by its own word or the policy's.
    pub const NOTHING_PUT_AWAY: &str = "gate.nothing_put_away";

    /// A failed `put_away_port_usable`: the policy names no port.
    pub const PUT_AWAY_PORT_UNNAMED: &str = "gate.put_away_port_unnamed";

    /// A failed `put_away_port_usable`: the layout has no port of that id, or it is switched
    /// off. Params: `port`.
    pub const PUT_AWAY_PORT_ABSENT: &str = "gate.put_away_port_absent";

    /// A failed `put_away_port_usable`: no robot can put a payload down there. Params:
    /// `port`.
    pub const PUT_AWAY_PORT_TAKES_NONE: &str = "gate.put_away_port_takes_none";

    /// A failed `instruction_targets_resolve` where a port's label may name it.
    /// Params: `count`, `steps` (each a [`JOB_TEMPLATE_STEP`]).
    pub const TARGETS_UNRESOLVED: &str = "gate.targets_unresolved";

    /// The same where only ids name a target. Params as [`TARGETS_UNRESOLVED`].
    pub const TARGETS_UNRESOLVED_IDS: &str = "gate.targets_unresolved_ids";

    /// A job template step and its target. Params: `name`, `step`, `target`.
    pub const JOB_TEMPLATE_STEP: &str = "gate.job_template_step";

    /// A failed `curves_above_radius_floor`. Params: `model`, `radius` (mm),
    /// `count`, `curves` (each a [`CURVE_MIN_RADIUS`]).
    pub const CURVES_TOO_TIGHT: &str = "gate.curves_too_tight";

    /// A curved link and the tightest radius it bends to. Params: `link`,
    /// `radius` (m).
    pub const CURVE_MIN_RADIUS: &str = "gate.curve_min_radius";

    /// A skipped `links_avoid_walls`: the background's walls cannot be read.
    pub const WALLS_UNREADABLE: &str = "gate.walls_unreadable";

    /// A failed `links_avoid_walls`. Params: `count`, `links` (each a
    /// [`LINK_WALLS`]).
    pub const LINKS_THROUGH_WALLS: &str = "gate.links_through_walls";

    /// A link and how many walls it crosses. Params: `link`, `walls`.
    pub const LINK_WALLS: &str = "gate.link_walls";

    /// A failed `parallel_links_spaced`. Params: `model`, `width` (m), `count`,
    /// `pairs`.
    pub const LINKS_PARALLEL_CLOSE: &str = "gate.links_parallel_close";

    /// A failed `two_way_link_wide`: the two ways differ in shape. Params:
    /// `count`, `pairs`.
    pub const TWO_WAY_SHAPES_DIFFER: &str = "gate.two_way_shapes_differ";

    /// A failed `two_way_link_wide`. Params: `model`, `need` (m), `count`,
    /// `pairs`.
    pub const TWO_WAY_NARROW: &str = "gate.two_way_narrow";

    /// A skipped `two_way_link_wide`: lanes of unknown width. Params: `count`,
    /// `pairs`.
    pub const TWO_WAY_WIDTH_UNKNOWN: &str = "gate.two_way_width_unknown";

    /// A skipped `turning_radius_fits`: models with no drive declared. Params:
    /// `count`, `names`.
    pub const DRIVE_MISSING: &str = "gate.drive_missing";

    /// A skipped `turning_radius_fits`: steering models with no turning radius.
    /// Params: `count`, `names`.
    pub const TURNING_RADIUS_MISSING: &str = "gate.turning_radius_missing";

    /// A failed `turning_radius_fits`. Params: `model`, `radius` (m), `count`,
    /// `turns` (each a [`TIGHT_TURN`] or a [`CURVE_MIN_RADIUS`]).
    pub const TURNS_TOO_TIGHT: &str = "gate.turns_too_tight";

    /// A bend too tight for its links. Params: `node`, `from`, `to`, `angle`
    /// (degrees), `need`, `budget` (m).
    pub const TIGHT_TURN: &str = "gate.tight_turn";

    /// One entry of [`DOORS_TOO_NARROW`]. Params: `door`, `opening` (m), `model`,
    /// `width` (m).
    pub const DOOR_NARROW: &str = "gate.door_narrow";

    /// One entry of [`DOOR_LEAF_REACHES`]. Params: `node`, `distance` (m), `door`,
    /// `model`.
    pub const DOOR_LEAF_NODE: &str = "gate.door_leaf_node";

    /// A failed `background_assembles`: the overlay is no object.
    pub const OVERLAY_NOT_OBJECT: &str = "gate.overlay_not_object";

    /// A failed `background_assembles`: placements whose unit is gone. Params:
    /// `count`, `ids`.
    pub const PLACEMENT_UNITS_MISSING: &str = "gate.placement_units_missing";

    /// A failed `background_assembles`: ports whose protocol has no pinned body.
    /// Params: `count`, `ports`.
    pub const PROTOCOL_BODIES_MISSING: &str = "gate.protocol_bodies_missing";

    /// A failed `background_assembles`: RF ports without a communication ID.
    /// Params: `count`, `ports`.
    pub const RF_PORTS_UNADDRESSED: &str = "gate.rf_ports_unaddressed";

    /// A failed `background_assembles`: ports without a contact node. Params:
    /// `count`, `ports`.
    pub const PORTS_WITHOUT_NODE: &str = "gate.ports_without_node";

    /// A failed `background_assembles`: the world IR does not build. Params:
    /// `reason`.
    pub const WORLD_IR_INVALID: &str = "gate.world_ir_invalid";

    /// A failed `route_connected`. Params: `body` (nodes of the largest connected
    /// part), `count` (nodes outside it), `groups`.
    pub const ROUTE_DISCONNECTED: &str = "gate.route_disconnected";

    /// Nodes with no link at all. Params: `nodes`.
    pub const NODES_ISOLATED: &str = "gate.nodes_isolated";

    /// Nodes with no way out. Params: `nodes`.
    pub const NODES_NO_EXIT: &str = "gate.nodes_no_exit";

    /// Nodes with no way in. Params: `nodes`.
    pub const NODES_NO_ENTRY: &str = "gate.nodes_no_entry";

    /// Nodes linked both ways that still cannot travel to and from the rest.
    /// Params: `nodes`.
    pub const NODES_CUT_OFF: &str = "gate.nodes_cut_off";

    /// A failed `background_assembles`: no background version is pinned.
    pub const BACKGROUND_NOT_PINNED: &str = "gate.background_not_pinned";

    /// A failed `background_assembles`: the pin is no published version of this
    /// background.
    pub const BACKGROUND_NOT_PUBLISHED: &str = "gate.background_not_published";

    /// A failed `background_assembles`: no overlay is saved.
    pub const OVERLAY_MISSING: &str = "gate.overlay_missing";

    /// A failed `background_assembles`: the overlay fails its structure check.
    /// Params: `reason`.
    pub const OVERLAY_INVALID: &str = "gate.overlay_invalid";

    /// A rollback's failed `background_assembles`: it never had a world pack.
    pub const ROLLBACK_PACK_UNRECORDED: &str = "gate.rollback_pack_unrecorded";

    /// A rollback's failed `background_assembles`: the recorded pack cannot be
    /// brought back. Params: `reason`.
    pub const ROLLBACK_PACK_UNUSABLE: &str = "gate.rollback_pack_unusable";

    /// A skipped simulation check: there is no engine to run it.
    pub const NO_ENGINE: &str = "gate.no_engine";

    /// A failed `pins_resolve`.
    pub const PINS_UNRESOLVED: &str = "gate.pins_unresolved";

    /// An entry of [`RECORDED_PORTS_CHANGED`] for a port the unit no longer has.
    /// Params: `port`.
    pub const PORT_REMOVED: &str = "gate.port_removed";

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
        NODE_PAIR_HELD,
        AND_MORE,
        LOADED_MODEL,
        OVERLAY_UNCHECKED,
        NO_DIMENSIONS,
        NO_ROBOTS,
        TOO_FEW_NODES,
        TOO_FEW_CHARGERS,
        NO_CHARGER_PLACED,
        MODELS_WITHOUT_CHARGER,
        NO_DRIVING_MODEL,
        DEVIATION_LIMITS_MISSING,
        NO_SWAP_STATION,
        MODEL_CYCLE_MISSING,
        STATION_SPARES_MISSING,
        UNNAMED_SWAP_STATION,
        TOO_FEW_SPARE_BATTERIES,
        POLICY_UNREAD,
        PAYLOADS_GONE,
        JOB_TEMPLATE_PAYLOAD_UNDECLARED,
        PAYLOADS_UNCARRIED,
        PAYLOAD_NO_FORKLIFT,
        PAYLOAD_NO_SLOT,
        PAYLOAD_NO_SLOT_TAKES,
        PAYLOAD_TOO_HEAVY,
        PAYLOAD_HANDLING_MISSING,
        TOO_FEW_WAIT_NODES,
        LINKS_DUPLICATED,
        LINKS_ZERO_SPEED,
        LINKS_CROSSING,
        PORTS_UNREACHABLE,
        PORT_NODE_OFF,
        PORT_NO_INBOUND,
        DOCKS_WRONG,
        DOCK_WRONG,
        DOCK_NOT_MARKED,
        DOCK_ROTATION_ALLOWED,
        DOCK_NOT_DEAD_END,
        DOCK_NOT_PRECISE,
        DOCK_CURVED,
        DOCK_ENTRY_SHORT,
        DOCK_RADII_OVERLAP,
        DOCK_HEADING_DIFFERS,
        DOCK_OFFSET_MISSING,
        PORTS_WITHOUT_PROTOCOL,
        PORTS_UNWITNESSED,
        PORTS_ALIKE,
        NODE_PORTS_ALIKE,
        TARGETS_UNRESOLVED,
        TARGETS_UNRESOLVED_IDS,
        NOTHING_PUT_AWAY,
        PUT_AWAY_PORT_UNNAMED,
        PUT_AWAY_PORT_ABSENT,
        PUT_AWAY_PORT_TAKES_NONE,
        JOB_TEMPLATE_STEP,
        CURVES_TOO_TIGHT,
        CURVE_MIN_RADIUS,
        WALLS_UNREADABLE,
        LINKS_THROUGH_WALLS,
        LINK_WALLS,
        LINKS_PARALLEL_CLOSE,
        TWO_WAY_SHAPES_DIFFER,
        TWO_WAY_NARROW,
        TWO_WAY_WIDTH_UNKNOWN,
        DRIVE_MISSING,
        TURNING_RADIUS_MISSING,
        TURNS_TOO_TIGHT,
        TIGHT_TURN,
        DOOR_NARROW,
        DOOR_LEAF_NODE,
        OVERLAY_NOT_OBJECT,
        PLACEMENT_UNITS_MISSING,
        PROTOCOL_BODIES_MISSING,
        RF_PORTS_UNADDRESSED,
        PORTS_WITHOUT_NODE,
        WORLD_IR_INVALID,
        ROUTE_DISCONNECTED,
        NODES_ISOLATED,
        NODES_NO_EXIT,
        NODES_NO_ENTRY,
        NODES_CUT_OFF,
        BACKGROUND_NOT_PINNED,
        BACKGROUND_NOT_PUBLISHED,
        OVERLAY_MISSING,
        OVERLAY_INVALID,
        ROLLBACK_PACK_UNRECORDED,
        ROLLBACK_PACK_UNUSABLE,
        NO_ENGINE,
        PINS_UNRESOLVED,
        PORT_REMOVED,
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
    /// Message code the screen translates `detail` from (ADR-076). Absent on a
    /// manually recorded verdict and on records made before the codes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail_code: Option<String>,
    /// Named values the `detail_code` message fills in. A value, or an entry of a
    /// list, may be a message of its own: `{code, params, text}`.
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

    /// A failure whose reason arrives as a [`Message`].
    #[must_use]
    pub fn failed_as(key: &'static str, why: Message) -> Self {
        Self::failed_with_code(key, why.code, why.params, why.text)
    }

    /// A skip whose reason arrives as a [`Message`].
    #[must_use]
    pub fn skipped_as(key: &'static str, why: Message) -> Self {
        Self::skipped_with_code(key, why.code, why.params, why.text)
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
