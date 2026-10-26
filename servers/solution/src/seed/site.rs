//! What a spec composes the site of: process zones along the flow and what
//! fills each half of them, equipment standing across a zone boundary, the
//! exit the goods leave by at the east end, the fleet's models by zone, how
//! each kind of equipment presents its ports, and the flow of work between
//! kinds of equipment.
//!
//! Composition is a choice made for the site, so a zone, a boundary, an exit
//! and a fleet share each name the record they rest on like any other spec
//! value.
//! Names refer to the pack: process areas, robot and equipment archetypes.
//! See ADR-100.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use super::catalog::is_tag_code;
use super::knowledge::{KnowledgePack, PackIssue, is_snake_case, issue};
use super::spec::{Basis, BasisClass, Site, SpecReport, Valued, check_basis, check_valued};

/// One side of the spine. The building runs west to east; north is up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Half {
    North,
    South,
}

impl Half {
    pub const BOTH: [Self; 2] = [Self::South, Self::North];

    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::North => "north",
            Self::South => "south",
        }
    }
}

/// A process zone: a strip of the building's length, west to east in flow order.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ZoneSpec {
    pub id: String,
    /// Two capitals or digits: the zone's part of a unit's tag (`EL-CTR-01`).
    pub code: String,
    pub name: String,
    /// The vocabulary's process area it runs; none for a service strip.
    #[serde(default)]
    pub process_area: Option<String>,
    /// Its share of the building's length, 0 – 1.
    pub share: Valued,
    /// What the choice of fills rests on.
    pub composition: Basis,
    #[serde(default)]
    pub north: Vec<Fill>,
    #[serde(default)]
    pub south: Vec<Fill>,
}

impl ZoneSpec {
    #[must_use]
    pub fn fills(&self, half: Half) -> &[Fill] {
        match half {
            Half::North => &self.north,
            Half::South => &self.south,
        }
    }
}

/// What fills a segment of a half-zone, west to east.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "fill", rename_all = "snake_case", deny_unknown_fields)]
pub enum Fill {
    /// Rows of equipment along band aisles. Band `k` takes `rows[2k]` below
    /// its aisle and `rows[2k + 1]` above, cycling; a row naming several
    /// archetypes alternates them along its length.
    Rows {
        rows: Vec<Vec<String>>,
        #[serde(default = "unit_weight")]
        weight: f64,
    },
    /// One storage block fed from a one-way lane beside the spine.
    Stocker {
        equipment: String,
        #[serde(default = "unit_weight")]
        weight: f64,
    },
    /// A maintenance block beside a bank of wait spots.
    Service {
        #[serde(default = "unit_weight")]
        weight: f64,
    },
}

const fn unit_weight() -> f64 {
    1.0
}

impl Fill {
    /// Its part of the half-zone's width against the other fills'.
    #[must_use]
    pub const fn weight(&self) -> f64 {
        match self {
            Self::Rows { weight, .. } | Self::Stocker { weight, .. } | Self::Service { weight } => {
                *weight
            }
        }
    }
}

/// Equipment standing across the boundary of two neighbouring zones in one
/// half: it takes work in from the west zone's aisle and gives it out to the
/// east zone's (a pass-through oven).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoundarySpec {
    pub west: String,
    pub east: String,
    pub half: Half,
    pub equipment: String,
    pub basis: Basis,
}

/// Equipment at the east end of the flow that takes the finished goods out
/// through the east wall (a shipping conveyor), in one half of the last zone.
/// Robots set the goods down on it from the east aisle; the building's east end
/// grows to hold it, and the wall opens where it passes.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExitSpec {
    pub zone: String,
    pub half: Half,
    pub equipment: String,
    pub basis: Basis,
}

/// A robot model's share of the fleet and the zones it works.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FleetShare {
    /// A robot archetype of the catalogue.
    pub robot: String,
    /// Its share of the fleet, 0 – 1.
    pub share: Valued,
    /// Zone ids; empty = every zone.
    #[serde(default)]
    pub zones: Vec<String>,
    /// How it takes and gives its payload.
    pub handover: Handover,
    /// Where a load sits above the floor (m): the transfer height of the ports
    /// it works, which with the body's track and centre of gravity sets how fast
    /// it may corner and brake loaded. See ADR-099.
    #[serde(default)]
    pub deck_height: Option<Valued>,
    /// The drive simulator's model its robots run, a file under `deploy/robot-sim`.
    #[serde(default)]
    pub sim_model: Option<String>,
}

/// How a robot and equipment pass a payload, and so the protocol a port runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Handover {
    /// Rollers on both sides, timed by a handshake over the robot's PIO.
    Conveyor,
    /// The robot lifts the payload off or sets it down on a stand or latch,
    /// with no signal traded: the robot's payload sensing is the evidence.
    Lift,
}

/// How a kind of equipment presents its ports on this site.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EquipmentUse {
    /// Between neighbouring ports along its face, centred on it (m).
    #[serde(default)]
    pub port_spacing: Option<Valued>,
    /// Ports this far in from both ends of its face instead (m).
    #[serde(default)]
    pub port_inset: Option<Valued>,
    /// Between two of it along a row (m); the site's `equipment_gap` otherwise.
    #[serde(default)]
    pub gap: Option<Valued>,
    /// Where its load surface stands above the floor (m).
    pub transfer_height: Valued,
    /// How robots take and give payloads at its ports.
    pub handover: Handover,
    /// Only work meant for it enters its outline (a `restricted` zone).
    #[serde(default)]
    pub restricted: bool,
}

/// A kind of payload the site moves, and the robot archetypes whose slots take
/// it. Orders name it, and the fleet gives its work only to a robot whose slot
/// takes it and that bears its weight. See ADR-086.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PayloadSpec {
    /// `snake_case`, unique among the spec's payloads.
    pub id: String,
    /// What people call it.
    pub name: String,
    /// Fleet archetypes whose slots take it.
    pub robots: Vec<String>,
    /// kg.
    pub weight: Valued,
    /// m, the three sides it stands on and up.
    pub length: Valued,
    pub width: Valued,
    pub height: Valued,
}

/// A step of the process flow: work leaves equipment of one archetype for
/// equipment of another, carried as one payload. Every unit of `from` feeds
/// every unit of `to`; the seed's order rules come from these.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlowSpec {
    /// An equipment archetype placed on the site.
    pub from: String,
    /// An equipment archetype placed on the site.
    pub to: String,
    /// A payload id of the spec.
    pub payload: String,
    pub basis: Basis,
}

/// The composition a spec carries beside `geometry` and `values`.
pub(crate) struct Composition<'a> {
    pub zones: &'a [ZoneSpec],
    pub boundaries: &'a [BoundarySpec],
    pub exits: &'a [ExitSpec],
    pub fleet: &'a [FleetShare],
    pub equipment: &'a BTreeMap<String, EquipmentUse>,
    pub payloads: &'a [PayloadSpec],
    pub flows: &'a [FlowSpec],
}

/// Shares that sum to one within this.
const SHARE_SUM_TOLERANCE: f64 = 1e-6;

impl Composition<'_> {
    /// Checks the composition against `pack` and counts its values into `report`.
    #[allow(
        clippy::too_many_lines,
        reason = "one pass over the sections, each checked where it is read"
    )]
    pub(crate) fn check(
        &self,
        pack: &KnowledgePack,
        site: &Site<'_>,
        report: &mut SpecReport,
        issues: &mut Vec<PackIssue>,
    ) {
        let mut count = |class: Option<BasisClass>| {
            if let Some(class) = class {
                *report.by_basis.entry(class).or_default() += 1;
            }
        };
        let mut ids = BTreeSet::new();
        let mut zone_codes = BTreeSet::new();
        let mut used = BTreeSet::new();
        let mut shares = 0.0;
        for (i, zone) in self.zones.iter().enumerate() {
            let at = format!("zone[{i}]");
            if !is_snake_case(&zone.id) {
                issues.push(issue(&at, "the id is not snake_case ASCII"));
            }
            if !ids.insert(zone.id.as_str()) {
                issues.push(issue(&at, format!("zone `{}` is named twice", zone.id)));
            }
            if !is_tag_code(&zone.code, 2) {
                issues.push(issue(&at, "`code` is not two capitals or digits"));
            }
            if !zone_codes.insert(zone.code.as_str()) {
                issues.push(issue(&at, format!("code `{}` is named twice", zone.code)));
            }
            if zone.name.trim().is_empty() {
                issues.push(issue(&at, "`name` is empty"));
            }
            if let Some(area) = &zone.process_area {
                match pack.process_areas.get(area) {
                    None => issues.push(issue(
                        &at,
                        format!("process area `{area}` is not in the vocabulary"),
                    )),
                    Some(a) if a.industry != site.industry => issues.push(issue(
                        &at,
                        format!("process area `{area}` belongs to `{}`", a.industry),
                    )),
                    Some(_) => {}
                }
            }
            count(check_valued(
                &format!("{at}.share"),
                &zone.share,
                false,
                pack,
                Some(site),
                issues,
            ));
            shares += zone.share.value.unwrap_or(0.0);
            count(check_basis(
                &format!("{at}.composition"),
                &zone.composition,
                false,
                pack,
                Some(site),
                issues,
            ));
            for half in Half::BOTH {
                for (j, fill) in zone.fills(half).iter().enumerate() {
                    let at = format!("{at}.{}[{j}]", half.word());
                    if fill.weight().partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
                        issues.push(issue(&at, "`weight` is not above 0"));
                    }
                    match fill {
                        Fill::Rows { rows, .. } => {
                            if rows.is_empty() || rows.iter().any(Vec::is_empty) {
                                issues.push(issue(&at, "a row names no equipment"));
                            }
                            for id in rows.iter().flatten() {
                                check_equipment(&at, id, pack, site, issues);
                                used.insert(id.as_str());
                            }
                        }
                        Fill::Stocker { equipment, .. } => {
                            check_equipment(&at, equipment, pack, site, issues);
                            used.insert(equipment.as_str());
                        }
                        Fill::Service { .. } => {}
                    }
                }
            }
        }
        if !self.zones.is_empty() && (shares - 1.0).abs() > SHARE_SUM_TOLERANCE {
            issues.push(issue(
                "zone",
                format!("the zones' shares sum to {shares}, not 1"),
            ));
        }
        for (i, boundary) in self.boundaries.iter().enumerate() {
            let at = format!("boundary[{i}]");
            let west = self.zones.iter().position(|z| z.id == boundary.west);
            let east = self.zones.iter().position(|z| z.id == boundary.east);
            match (west, east) {
                (Some(w), Some(e)) if e == w + 1 => {}
                (Some(_), Some(_)) => issues.push(issue(
                    &at,
                    format!(
                        "`{}` does not follow `{}` directly",
                        boundary.east, boundary.west
                    ),
                )),
                _ => issues.push(issue(&at, "`west` or `east` names no zone of the spec")),
            }
            check_equipment(&at, &boundary.equipment, pack, site, issues);
            used.insert(boundary.equipment.as_str());
            count(check_basis(
                &format!("{at}.basis"),
                &boundary.basis,
                false,
                pack,
                Some(site),
                issues,
            ));
        }
        let mut exit_halves = BTreeSet::new();
        for (i, exit) in self.exits.iter().enumerate() {
            let at = format!("exit[{i}]");
            if self.zones.last().is_none_or(|z| z.id != exit.zone) {
                issues.push(issue(
                    &at,
                    "`zone` is not the last zone: goods leave at the east end of the flow",
                ));
            }
            if !exit_halves.insert(exit.half) {
                issues.push(issue(&at, "a second exit in the same half"));
            }
            check_equipment(&at, &exit.equipment, pack, site, issues);
            used.insert(exit.equipment.as_str());
            count(check_basis(
                &format!("{at}.basis"),
                &exit.basis,
                false,
                pack,
                Some(site),
                issues,
            ));
        }
        let mut fleet = 0.0;
        for (i, share) in self.fleet.iter().enumerate() {
            let at = format!("fleet[{i}]");
            match pack.robots.get(&share.robot) {
                None => issues.push(issue(
                    &at,
                    format!(
                        "`{}` is not a robot archetype of the catalogue",
                        share.robot
                    ),
                )),
                Some(robot)
                    if !robot.industry.is_empty()
                        && !robot.industry.iter().any(|i| i == site.industry) =>
                {
                    issues.push(issue(
                        &at,
                        format!("`{}` serves {:?}", share.robot, robot.industry),
                    ));
                }
                Some(_) => {}
            }
            for zone in &share.zones {
                if !ids.contains(zone.as_str()) {
                    issues.push(issue(&at, format!("zone `{zone}` is not in the spec")));
                }
            }
            count(check_valued(
                &format!("{at}.share"),
                &share.share,
                false,
                pack,
                Some(site),
                issues,
            ));
            fleet += share.share.value.unwrap_or(0.0);
            if let Some(deck) = &share.deck_height {
                count(check_valued(
                    &format!("{at}.deck_height"),
                    deck,
                    false,
                    pack,
                    Some(site),
                    issues,
                ));
            }
        }
        if !self.fleet.is_empty() && (fleet - 1.0).abs() > SHARE_SUM_TOLERANCE {
            issues.push(issue(
                "fleet",
                format!("the fleet's shares sum to {fleet}, not 1"),
            ));
        }
        for (id, plan) in self.equipment {
            let at = format!("equipment.{id}");
            if !pack.equipment.contains_key(id) {
                issues.push(issue(
                    &at,
                    format!("`{id}` is not an equipment archetype of the catalogue"),
                ));
            }
            if plan.port_spacing.is_some() && plan.port_inset.is_some() {
                issues.push(issue(
                    &at,
                    "`port_spacing` and `port_inset` both place the ports; keep one",
                ));
            }
            // Where ports and outlines stand is layout the gate's geometry reads.
            for (name, value) in [
                ("port_spacing", plan.port_spacing.as_ref()),
                ("port_inset", plan.port_inset.as_ref()),
                ("gap", plan.gap.as_ref()),
                ("transfer_height", Some(&plan.transfer_height)),
            ] {
                if let Some(value) = value {
                    count(check_valued(
                        &format!("{at}.{name}"),
                        value,
                        true,
                        pack,
                        Some(site),
                        issues,
                    ));
                }
            }
        }
        for (i, flow) in self.flows.iter().enumerate() {
            let at = format!("flow[{i}]");
            for end in [&flow.from, &flow.to] {
                if !used.contains(end.as_str()) {
                    issues.push(issue(&at, format!("`{end}` is not placed on this site")));
                }
            }
            if flow.from == flow.to {
                issues.push(issue(&at, "`from` and `to` name the same equipment"));
            }
            if !self.payloads.iter().any(|p| p.id == flow.payload) {
                issues.push(issue(
                    &at,
                    format!("payload `{}` is not in the spec", flow.payload),
                ));
            }
            count(check_basis(
                &format!("{at}.basis"),
                &flow.basis,
                false,
                pack,
                Some(site),
                issues,
            ));
        }
        for id in used {
            if !self.equipment.contains_key(id) {
                issues.push(issue(
                    format!("equipment.{id}"),
                    "placed but not described: say how its ports stand here",
                ));
            }
        }
        let mut payload_ids = BTreeSet::new();
        for (i, payload) in self.payloads.iter().enumerate() {
            let at = format!("payload[{i}]");
            if !is_snake_case(&payload.id) {
                issues.push(issue(&at, "the id is not snake_case ASCII"));
            }
            if !payload_ids.insert(payload.id.as_str()) {
                issues.push(issue(&at, format!("`{}` is listed twice", payload.id)));
            }
            if payload.robots.is_empty() {
                issues.push(issue(&at, "no robot carries it"));
            }
            for robot in &payload.robots {
                if !self.fleet.iter().any(|share| &share.robot == robot) {
                    issues.push(issue(&at, format!("`{robot}` is not in the fleet")));
                }
            }
            for (name, value) in [
                ("weight", &payload.weight),
                ("length", &payload.length),
                ("width", &payload.width),
                ("height", &payload.height),
            ] {
                count(check_valued(
                    &format!("{at}.{name}"),
                    value,
                    false,
                    pack,
                    Some(site),
                    issues,
                ));
            }
        }
    }
}

fn check_equipment(
    at: &str,
    id: &str,
    pack: &KnowledgePack,
    site: &Site<'_>,
    issues: &mut Vec<PackIssue>,
) {
    match pack.equipment.get(id) {
        None => issues.push(issue(
            at,
            format!("`{id}` is not an equipment archetype of the catalogue"),
        )),
        Some(e) if !e.industry.iter().any(|i| i == site.industry) => {
            issues.push(issue(at, format!("`{id}` belongs to {:?}", e.industry)));
        }
        Some(_) => {}
    }
}
