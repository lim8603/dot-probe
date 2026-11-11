//! A seed's layout from its spec: the building, its zones, the aisle
//! skeleton, bands of equipment rows, stockers, wait banks, equipment across
//! zone boundaries, junction arcs, ports, U-turns, chargers and wait spots.
//!
//! No coordinate here is site-specific: every number comes from the spec, the
//! catalogue, or the robots the site is laid out for. The order of the steps
//! is the method; a step that could not do what the spec asked says so in
//! `warnings`, and one that adjusted something to keep a rule says so in
//! `notes`. See ADR-100.

use std::collections::BTreeMap;

use super::background::Frame;
use super::knowledge::{KnowledgePack, PackIssue, issue};
use super::net::{BranchKind, Graph, LaneKind, Net, Pt, pt, xy};
use super::orders::{exit_loads, orders};
use super::site::{Fill, Half, ZoneSpec};
use super::spec::{SiteSpec, Valued};
use crate::entities::robot_models::DEFAULT_FIELD_SIDE_MARGIN_MM;
use crate::entities::settings::DEFAULT_CHARGER_RATIO;

/// The site values the layout reads, in metres unless named otherwise.
#[derive(Debug, Clone)]
pub struct Params {
    pub lane_pair_gap: f64,
    pub turn_radius: f64,
    pub link_step: f64,
    pub row_clearance: f64,
    pub pocket_length: f64,
    pub dock_inset: f64,
    pub segment_margin: f64,
    pub stocker_setback: f64,
    pub uturn_min_gap: f64,
    pub uturn_clearance: f64,
    pub column_pitch: f64,
    pub column_span: f64,
    pub column_size: f64,
    pub column_clearance: f64,
    pub wall_thickness: f64,
    /// m² per robot.
    pub area_per_robot: f64,
    /// Length over width.
    pub aspect: f64,
    pub band_height: f64,
    pub band_row_min: f64,
    pub perimeter_offset: f64,
    pub end_margin: f64,
    pub half_inset: f64,
    pub equipment_gap: f64,
    pub row_depth_margin: f64,
    pub junction_zone: f64,
    pub stocker_min_width: f64,
    pub service_min_width: f64,
    pub stocker_port_pitch: f64,
    pub stocker_port_group: f64,
    pub stocker_port_end: f64,
    pub service_block_depth: f64,
    pub bank_pitch: f64,
    pub bank_clearance: f64,
    /// Chargers per robot; the product's default unless the site sets one.
    pub charger_ratio: f64,
    /// Robots one process line holds; `None` lays the site out as one line.
    pub bay_robots: Option<f64>,
    /// How busy an exit's port may run; `None` sets one exit per entry.
    pub exit_port: Option<ExitPort>,
}

/// What sizes the exits: as many stand side by side as keep each one's port
/// within `utilization`, a robot holding it `time` per set-down.
#[derive(Debug, Clone, Copy)]
pub struct ExitPort {
    /// Seconds a robot holds the port per set-down: in, docked, the transfer, out.
    pub time: f64,
    /// The largest share of the time one port may be held.
    pub utilization: f64,
}

impl ExitPort {
    /// Reads `exit_port_time` and `exit_port_utilization`, which come together
    /// or not at all; a defect goes to `issues`.
    fn read(spec: &SiteSpec, issues: &mut Vec<PackIssue>) -> Option<Self> {
        match (
            spec.values.get("exit_port_time").map(number),
            spec.values.get("exit_port_utilization").map(number),
        ) {
            (None, None) => None,
            (Some(Some(time)), Some(Some(utilization)))
                if time > 0.0 && utilization > 0.0 && utilization <= 1.0 =>
            {
                Some(Self { time, utilization })
            }
            (Some(_), Some(_)) => {
                issues.push(issue(
                    "values.exit_port_time",
                    "the exits are sized by one time above 0 and one share above 0 and at most 1",
                ));
                None
            }
            (time, _) => {
                let missing = if time.is_none() {
                    "exit_port_time"
                } else {
                    "exit_port_utilization"
                };
                issues.push(issue(
                    format!("values.{missing}"),
                    "`exit_port_time` and `exit_port_utilization` size the exits together; give both or neither",
                ));
                None
            }
        }
    }
}

const GEOMETRY: [&str; 15] = [
    "lane_pair_gap",
    "turn_radius",
    "link_step",
    "row_clearance",
    "pocket_length",
    "dock_inset",
    "segment_margin",
    "stocker_setback",
    "uturn_min_gap",
    "uturn_clearance",
    "column_pitch",
    "column_span",
    "column_size",
    "column_clearance",
    "wall_thickness",
];

const VALUES: [&str; 18] = [
    "area_per_robot",
    "aspect",
    "band_height",
    "band_row_min",
    "perimeter_offset",
    "end_margin",
    "half_inset",
    "equipment_gap",
    "row_depth_margin",
    "junction_zone",
    "stocker_min_width",
    "service_min_width",
    "stocker_port_pitch",
    "stocker_port_group",
    "stocker_port_end",
    "service_block_depth",
    "bank_pitch",
    "bank_clearance",
];

/// One number of a value: the value itself, or the range's `typical`.
#[must_use]
pub fn number(v: &Valued) -> Option<f64> {
    v.value.or_else(|| v.range.and_then(|r| r.typical))
}

/// The largest a value may be: the value, or the range's top.
#[must_use]
pub fn top(v: &Valued) -> Option<f64> {
    v.value.or_else(|| v.range.map(|r| r.max))
}

/// The smallest a value may be: the value, or the range's bottom.
#[must_use]
pub fn bottom(v: &Valued) -> Option<f64> {
    v.value.or_else(|| v.range.map(|r| r.min))
}

impl Params {
    /// Reads the values the layout needs.
    ///
    /// # Errors
    /// Every name the spec lacks, or gives only as a range without `typical`.
    pub fn read(spec: &SiteSpec) -> Result<Self, Vec<PackIssue>> {
        let mut issues = Vec::new();
        let mut got = BTreeMap::new();
        for (section, map, names) in [
            ("geometry", &spec.geometry, &GEOMETRY[..]),
            ("values", &spec.values, &VALUES[..]),
        ] {
            for name in names {
                match map.get(*name).map(number) {
                    Some(Some(v)) => {
                        got.insert(*name, v);
                    }
                    Some(None) => issues.push(issue(
                        format!("{section}.{name}"),
                        "the layout reads one number; give `value` or a range's `typical`",
                    )),
                    None => issues.push(issue(
                        format!("{section}.{name}"),
                        "the layout needs this value",
                    )),
                }
            }
        }
        let bay_robots = match spec.values.get("bay_robots").map(number) {
            Some(Some(v)) if v >= 1.0 => Some(v),
            Some(Some(_)) => {
                issues.push(issue("values.bay_robots", "a bay holds at least one robot"));
                None
            }
            Some(None) => {
                issues.push(issue(
                    "values.bay_robots",
                    "the layout reads one number; give `value` or a range's `typical`",
                ));
                None
            }
            None => None,
        };
        let exit_port = ExitPort::read(spec, &mut issues);
        if !issues.is_empty() {
            return Err(issues);
        }
        let g = |name: &str| got[name];
        Ok(Self {
            lane_pair_gap: g("lane_pair_gap"),
            turn_radius: g("turn_radius"),
            link_step: g("link_step"),
            row_clearance: g("row_clearance"),
            pocket_length: g("pocket_length"),
            dock_inset: g("dock_inset"),
            segment_margin: g("segment_margin"),
            stocker_setback: g("stocker_setback"),
            uturn_min_gap: g("uturn_min_gap"),
            uturn_clearance: g("uturn_clearance"),
            column_pitch: g("column_pitch"),
            column_span: g("column_span"),
            column_size: g("column_size"),
            column_clearance: g("column_clearance"),
            wall_thickness: g("wall_thickness"),
            area_per_robot: g("area_per_robot"),
            aspect: g("aspect"),
            band_height: g("band_height"),
            band_row_min: g("band_row_min"),
            perimeter_offset: g("perimeter_offset"),
            end_margin: g("end_margin"),
            half_inset: g("half_inset"),
            equipment_gap: g("equipment_gap"),
            row_depth_margin: g("row_depth_margin"),
            junction_zone: g("junction_zone"),
            stocker_min_width: g("stocker_min_width"),
            service_min_width: g("service_min_width"),
            stocker_port_pitch: g("stocker_port_pitch"),
            stocker_port_group: g("stocker_port_group"),
            stocker_port_end: g("stocker_port_end"),
            service_block_depth: g("service_block_depth"),
            bank_pitch: g("bank_pitch"),
            bank_clearance: g("bank_clearance"),
            charger_ratio: spec
                .values
                .get("charger_ratio")
                .and_then(number)
                .unwrap_or(DEFAULT_CHARGER_RATIO),
            bay_robots,
            exit_port,
        })
    }
}

impl Params {
    /// The building's frame, for its background drawing.
    #[must_use]
    pub const fn frame(&self) -> Frame {
        Frame {
            column_pitch: self.column_pitch,
            column_span: self.column_span,
            column_size: self.column_size,
            column_clearance: self.column_clearance,
            wall_thickness: self.wall_thickness,
        }
    }
}

/// A robot model the site is laid out for, with its body as the gate reads it.
#[derive(Debug, Clone)]
pub struct Model {
    pub robot: String,
    pub name: String,
    pub count: usize,
    /// Zone ids it works; empty = every zone.
    pub zones: Vec<String>,
    /// Across the body (m), the largest the archetype allows.
    pub width: f64,
    /// Along the body (m), the largest the archetype allows.
    pub length: f64,
    /// Its robots in each bay, south to north; they sum to `count`.
    pub bays: Vec<usize>,
}

impl Model {
    /// The circle a robot turning in place sweeps, across (m).
    #[must_use]
    pub fn sweep(&self) -> f64 {
        self.width.hypot(self.length)
    }
}

/// What a placement is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlacedKind {
    Process,
    Stocker,
    Charger,
    /// Takes the goods out through the east wall, which opens where it passes.
    Exit,
}

/// A port of a placement: its contact node and the heading a robot docks with.
#[derive(Debug, Clone)]
pub struct PortAt {
    pub id: String,
    pub node: Pt,
    /// Radians: the way a robot faces at the contact node.
    pub heading: f64,
}

/// Equipment set down on the floor.
#[derive(Debug, Clone)]
pub struct Placed {
    pub id: String,
    /// The catalogue archetype; empty for a charger.
    pub archetype: String,
    pub name: String,
    pub zone: String,
    pub kind: PlacedKind,
    /// `[x0, y0, x1, y1]`.
    pub rect: [f64; 4],
    pub ports: Vec<PortAt>,
    pub restricted: bool,
    /// Load surface above the floor (m).
    pub transfer_height: f64,
    /// The bay it stands in, 0 the southmost.
    pub bay: usize,
}

/// A drawn area that is not equipment the fleet talks to.
#[derive(Debug, Clone)]
pub struct Block {
    pub name: String,
    pub rect: [f64; 4],
}

/// A zone of the overlay.
#[derive(Debug, Clone)]
pub struct AreaZone {
    pub id: String,
    pub name: String,
    pub taxonomy: &'static str,
    pub rect: [f64; 4],
}

/// A process zone's strip of the building.
#[derive(Debug, Clone)]
pub struct Strip {
    pub id: String,
    /// The zone's part of a unit's tag.
    pub code: String,
    pub name: String,
    pub x0: f64,
    pub x1: f64,
}

/// The laid-out site.
///
/// A site of several bays is several process lines side by side: each bay is
/// the first one moved `pitch` north, with its own perimeters, spine, wall
/// pockets and equipment, and no wall between them. Cross aisles no boundary
/// equipment splits run through every bay, so the lines share one network.
#[derive(Debug)]
pub struct Site {
    pub width: f64,
    /// Every bay together (m).
    pub height: f64,
    pub bays: usize,
    /// How far each bay stands north of the one before (m).
    pub pitch: f64,
    /// The bay each wait spot stands in, by the spot's id.
    pub wait_bays: BTreeMap<String, usize>,
    /// The exits of each `[[exit]]` entry in each bay.
    pub exits: Vec<ExitGroup>,
    /// What sized the exits; `None` when the spec sets one per entry.
    pub exit_port: Option<ExitPort>,
    pub strips: Vec<Strip>,
    pub equipment: Vec<Placed>,
    pub blocks: Vec<Block>,
    pub zones: Vec<AreaZone>,
    pub graph: Graph,
    pub models: Vec<Model>,
    pub chargers: usize,
    pub waits: usize,
    pub uturns: usize,
    /// Shortest link, from the largest robot's sweep (m).
    pub min_link: f64,
    pub notes: Vec<String>,
    pub warnings: Vec<String>,
}

/// The exits one `[[exit]]` entry sets in one bay, side by side along the
/// east wall.
#[derive(Debug, Clone)]
pub struct ExitGroup {
    /// The entry's index in the spec.
    pub entry: usize,
    pub bay: usize,
    /// How many the exit sizing asked for.
    pub wanted: usize,
    /// The ids of those the wall had room for.
    pub units: Vec<String>,
}

/// Rounds to the nearest half metre, the grid the building is set out on.
fn half_m(v: f64) -> f64 {
    (v * 2.0).round() / 2.0
}

/// Extra distance kept from a stop beyond the shortest link (m).
const STOP_SLACK_M: f64 = 0.2;
/// How far a port may slide along its face to keep its distance (m).
const PORT_SLIDE_M: f64 = 4.0;
/// The step every search moves in (m).
const SEARCH_STEP_M: f64 = 0.5;
/// How far a charger stands past its contact node (m).
const CHARGER_REACH_M: f64 = 0.7;

/// A port waiting for the junction arcs before it takes its place.
struct PendingPort {
    equipment: usize,
    root: [f64; 2],
    end: [f64; 2],
}

/// A wait bank's collector lane and the stretch its stubs may take.
struct Bank {
    bay: usize,
    lane: usize,
    y: f64,
    x0: f64,
    x1: f64,
    cursor: f64,
    second: bool,
}

struct PendingBank {
    bay: usize,
    ys: Vec<f64>,
    far_w: f64,
    far_e: f64,
    ux0: f64,
    ux1: f64,
    hy0: f64,
    hy1: f64,
}

/// Lays the site out.
///
/// With [`ExitPort`] values the exits are sized to the flow: each entry has
/// one in each bay to begin with, the site is laid out and its order rules
/// worked out, and an entry whose busiest exit port is held longer than the
/// share allowed gets one more exit in that bay, until none is or the east
/// wall has no room for another, which `warnings` names. Another exit adds
/// rules and slows every period of its model, so each round reads the rules
/// of its own layout; the same spec gives the same rounds.
///
/// # Errors
/// Values the layout needs and the spec lacks, a fleet the lane pairs are too
/// narrow for, or exits to size and no order values to size them by.
pub fn lay_out(spec: &SiteSpec, pack: &KnowledgePack) -> Result<Site, Vec<PackIssue>> {
    let mut counts: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    loop {
        let mut site = place(spec, pack, &counts)?;
        let Some(port) = site.exit_port else {
            return Ok(site);
        };
        // A rule's name does not change how often it fires.
        let found = orders("", spec, &site)?;
        let loads = exit_loads(&site, &found.rules, port.time);
        let busiest = |units: &[String]| {
            loads
                .iter()
                .filter(|l| units.contains(&l.exit))
                .map(|l| l.utilization)
                .fold(0.0, f64::max)
        };
        let mut grown = false;
        let mut short = Vec::new();
        for group in &site.exits {
            let held = busiest(&group.units);
            if held <= port.utilization + 1e-9 {
                continue;
            }
            if group.units.len() == group.wanted {
                counts.insert((group.entry, group.bay), group.wanted + 1);
                grown = true;
            } else {
                short.push(format!(
                    "{} in bay {}: the east wall holds {} exit(s), the busiest port held {:.0} % of the time against {:.0} %",
                    spec.exits[group.entry].equipment,
                    group.bay,
                    group.units.len(),
                    held * 100.0,
                    port.utilization * 100.0
                ));
            }
        }
        if !grown {
            site.warnings.extend(short);
            return Ok(site);
        }
    }
}

/// Lays the site out with `exits[(entry, bay)]` exits for each `[[exit]]`
/// entry in each bay, one where it names none.
///
/// # Errors
/// Values the layout needs and the spec lacks, or a fleet the lane pairs are
/// too narrow for.
#[allow(
    clippy::too_many_lines,
    reason = "the steps run in one order and share the network they build"
)]
#[allow(
    clippy::many_single_char_names,
    reason = "the geometry reads as its formulas: `h` half a lane pair, `p` the site values"
)]
fn place(
    spec: &SiteSpec,
    pack: &KnowledgePack,
    exits: &BTreeMap<(usize, usize), usize>,
) -> Result<Site, Vec<PackIssue>> {
    let p = Params::read(spec)?;
    let n = spec.robots as usize;
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a fleet of a few hundred robots"
    )]
    let bays = p
        .bay_robots
        .map_or(1, |per| (f64::from(spec.robots) / per).ceil() as usize)
        .max(1);
    // Each bay runs its share of the fleet, split by model as the whole is.
    let bay_counts = apportion(n, &vec![1; bays]);
    let bay_fleets = bay_counts
        .iter()
        .map(|&count| fleet(spec, pack, count))
        .collect::<Result<Vec<_>, _>>()?;
    let mut models = bay_fleets[0].clone();
    for m in &mut models {
        m.count = 0;
        m.bays.clear();
    }
    for bay in &bay_fleets {
        for (m, part) in models.iter_mut().zip(bay) {
            m.count += part.count;
            m.bays.push(part.count);
        }
    }
    let widest = models.iter().map(|m| m.width).fold(0.0, f64::max);
    let sweep = models.iter().map(Model::sweep).fold(0.0, f64::max);
    if p.lane_pair_gap < 2.0 * widest {
        return Err(vec![issue(
            "geometry.lane_pair_gap",
            format!(
                "{} m is narrower than two of the widest robot ({widest} m) passing",
                p.lane_pair_gap
            ),
        )]);
    }
    // Two of the largest robot turn on a link's ends without either one's
    // fields reaching the other, the side margin on each: then no two stops
    // interfere and traffic never holds them as one. See ADR-105.
    let margin = f64::from(DEFAULT_FIELD_SIDE_MARGIN_MM) / 1000.0;
    let min_link = (2.0f64.mul_add(margin, sweep) * 10.0).ceil() / 10.0;
    let stop_gap = min_link + STOP_SLACK_M;
    // A pocket is a two-way lane two robots could meet in.
    let pocket_spacing = (2.0 * widest).max(stop_gap);
    let h = p.lane_pair_gap / 2.0;
    let clear = p.row_clearance;
    let mut net = Net::new(h, p.turn_radius, p.link_step, min_link);
    let mut notes = Vec::new();
    let mut warnings = Vec::new();

    // 1 The building: one bay's, laid out for its share of the fleet.
    #[allow(clippy::cast_precision_loss, reason = "a handful of bays")]
    let bay_share = f64::from(spec.robots) / bays as f64;
    let area = bay_share * p.area_per_robot;
    let mut height = half_m((area / p.aspect).sqrt());
    let floor = 2.0 * (p.perimeter_offset + 2.0 * (h + clear + p.half_inset) + p.band_height);
    let mut width = if height < floor {
        notes.push(format!(
            "building height {height} m is below the skeleton's {floor} m; the plan is {floor} m deep"
        ));
        height = half_m(floor);
        half_m(area / height)
    } else {
        half_m(p.aspect * height)
    };
    let (y_s, y_c, y_n) = (
        p.perimeter_offset,
        half_m(height / 2.0),
        height - p.perimeter_offset,
    );
    // With no wall between bays, a bay's north wall pockets face the next
    // bay's south ones across the perimeter offsets, and a through aisle runs
    // from a junction on one perimeter to a junction on the other. The bays
    // stand apart by as much more as keeps those pocket ends a stop apart and
    // those junction zones a shortest link apart, on the half-metre grid.
    let facing = 2.0 * (p.perimeter_offset - h - p.pocket_length);
    let apart = (stop_gap - facing)
        .max(p.junction_zone + min_link - 2.0 * p.perimeter_offset)
        .max(0.0);
    let pitch = height + (apart * 2.0).ceil() / 2.0;
    #[allow(clippy::cast_precision_loss, reason = "a handful of bays")]
    let lift = |bay: usize| pitch * bay as f64;
    let halves = |bay: usize, half: Half| {
        let oy = lift(bay);
        match half {
            Half::South => (
                y_s + oy + h + clear + p.half_inset,
                y_c + oy - h - clear - p.half_inset,
            ),
            Half::North => (
                y_c + oy + h + clear + p.half_inset,
                y_n + oy - h - clear - p.half_inset,
            ),
        }
    };

    // 2 Zone strips: each its share of the length, never less than its fills need.
    let catalogue = |id: &str| pack.equipment.get(id);
    let face = |id: &str| -> f64 {
        catalogue(id)
            .and_then(|e| e.values.get("width"))
            .and_then(bottom)
            .unwrap_or(0.0)
    };
    let gap_of = |id: &str| -> f64 {
        spec.equipment
            .get(id)
            .and_then(|u| u.gap.as_ref())
            .and_then(number)
            .unwrap_or(p.equipment_gap)
    };
    let row_need = |row: &[String]| -> f64 {
        row.iter().map(|k| face(k)).sum::<f64>()
            + row[..row.len().saturating_sub(1)]
                .iter()
                .map(|k| gap_of(k))
                .sum::<f64>()
    };
    let seg_need = |fill: &Fill| -> f64 {
        match fill {
            Fill::Rows { rows, .. } => rows.iter().map(|r| row_need(r)).fold(0.0, f64::max),
            Fill::Stocker { .. } => p.stocker_min_width,
            Fill::Service { .. } => p.service_min_width,
        }
    };
    let margin = p.segment_margin;
    let half_min = |fills: &[Fill]| -> f64 {
        let rows: Vec<&Fill> = fills
            .iter()
            .filter(|f| matches!(f, Fill::Rows { .. }))
            .collect();
        let other: f64 = fills
            .iter()
            .filter(|f| !matches!(f, Fill::Rows { .. }))
            .map(|f| seg_need(f) + 2.0 * margin)
            .sum();
        if rows.is_empty() {
            return other;
        }
        let apart: f64 = rows.iter().map(|f| seg_need(f) + 2.0 * margin).sum();
        let merged = rows
            .iter()
            .filter_map(|f| match f {
                Fill::Rows { rows, .. } => Some(rows.clone()),
                _ => None,
            })
            .reduce(|a, b| merge_rows(&a, &b))
            .unwrap_or_default();
        let together = merged.iter().map(|r| row_need(r)).fold(0.0, f64::max) + 2.0 * margin;
        other + apart.min(together)
    };
    // Equipment across a boundary moves that half's aisle pairs apart, on the
    // half-metre grid. They cross the spine either side of the other half's
    // aisle, and each crossing is a junction zone: the zones stand at least a
    // shortest link apart, so a robot bound for the next one waits outside
    // both rather than in the one it crosses, which would make the three one
    // junction.
    let through = |id: &str| -> f64 {
        let depth = catalogue(id)
            .and_then(|e| e.values.get("depth"))
            .and_then(top)
            .unwrap_or(0.0);
        let reach = (depth / 2.0 + clear + h).max(p.junction_zone + min_link);
        (reach * 2.0).ceil() / 2.0
    };
    let zones = &spec.zones;
    let zmin: Vec<f64> = zones
        .iter()
        .map(|z| {
            Half::BOTH
                .iter()
                .map(|&half| {
                    let extra: f64 = spec
                        .boundaries
                        .iter()
                        .filter(|b| b.half == half && (b.west == z.id || b.east == z.id))
                        .map(|b| through(&b.equipment))
                        .sum();
                    half_min(z.fills(half)) + extra
                })
                .fold(0.0, f64::max)
        })
        .collect();
    let need: f64 = zmin.iter().sum();
    if need > width - 2.0 * p.end_margin {
        let grown = half_m(need.mul_add(1.05, 2.0 * p.end_margin));
        notes.push(format!(
            "the process mix does not fit {} m2 per robot: the building grows from {width} m to {grown} m long ({:.0} m2 per robot)",
            p.area_per_robot,
            grown * height / bay_share
        ));
        width = grown;
    }
    let avail = width - 2.0 * p.end_margin;
    let share_sum: f64 = zones
        .iter()
        .map(|z| z.share.value.unwrap_or(0.0))
        .sum::<f64>()
        .max(f64::MIN_POSITIVE);
    let mut widths: Vec<f64> = zones
        .iter()
        .map(|z| avail * z.share.value.unwrap_or(0.0) / share_sum)
        .collect();
    give_way(&mut widths, &zmin, |short| {
        notes.push(format!(
            "zone shares adjusted for minimum width: {}",
            short
                .iter()
                .map(|&i| zones[i].id.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    });
    let mut xs = vec![p.end_margin];
    for w in &widths[..widths.len().saturating_sub(1)] {
        xs.push(half_m(xs[xs.len() - 1] + w));
    }
    xs.push(width - p.end_margin);
    let strips: Vec<Strip> = zones
        .iter()
        .zip(xs.windows(2))
        .map(|(z, w)| Strip {
            id: z.id.clone(),
            code: z.code.clone(),
            name: z.name.clone(),
            x0: w[0],
            x1: w[1],
        })
        .collect();

    // 3 The skeleton: perimeters and spine in every bay, a cross aisle at
    // every zone edge. A cross aisle no boundary equipment splits runs
    // through every bay, from the first's south perimeter to the last's north.
    // Where aisles cross one aisle in a row, each crossing a junction zone,
    // a hold midway between them is where a robot waits for the next: the
    // zones stand a shortest link apart, so the hold keeps half a link, a
    // robot's turning circle and side margin, clear of both.
    let (x_w, x_e) = (xs[0] - h, xs[xs.len() - 1] + h);
    let hold_across = |net: &mut Net, x: f64, y: f64| {
        net.hold(pt(x - h, y));
        net.hold(pt(x + h, y));
    };
    let hold_along = |net: &mut Net, x: f64, y: f64| {
        net.hold(pt(x, y - h));
        net.hold(pt(x, y + h));
    };
    for bay in 0..bays {
        let oy = lift(bay);
        net.h_pair(y_s + oy, x_w, x_e, LaneKind::Perimeter);
        net.h_pair(y_c + oy, x_w, x_e, LaneKind::Spine);
        net.h_pair(y_n + oy, x_w, x_e, LaneKind::Perimeter);
    }
    let boundary_at = |i: usize, half: Half| {
        spec.boundaries.iter().find(|b| {
            b.half == half
                && i > 0
                && i < zones.len()
                && b.west == zones[i - 1].id
                && b.east == zones[i].id
        })
    };
    let span = |bay: usize, half: Half| {
        let oy = lift(bay);
        match half {
            Half::South => (y_s + oy - h, y_c + oy + h),
            Half::North => (y_c + oy - h, y_n + oy + h),
        }
    };
    for (i, &x) in xs.iter().enumerate() {
        let split: Vec<Half> = Half::BOTH
            .into_iter()
            .filter(|&half| boundary_at(i, half).is_some())
            .collect();
        if split.is_empty() {
            net.v_pair(x, y_s - h, y_n + lift(bays - 1) + h, LaneKind::Cross);
            for bay in 1..bays {
                hold_across(
                    &mut net,
                    x,
                    f64::midpoint(y_n + lift(bay - 1), y_s + lift(bay)),
                );
            }
            continue;
        }
        // The spine is crossed at `x` from an unsplit half and either side of
        // it from a split one.
        let mut crossings: Vec<f64> = Half::BOTH
            .into_iter()
            .flat_map(|half| match boundary_at(i, half) {
                Some(b) => vec![x - through(&b.equipment), x + through(&b.equipment)],
                None => vec![x],
            })
            .collect();
        crossings.sort_by(f64::total_cmp);
        crossings.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        for bay in 0..bays {
            for w in crossings.windows(2) {
                hold_along(&mut net, f64::midpoint(w[0], w[1]), y_c + lift(bay));
            }
            for half in Half::BOTH {
                let (y0, y1) = span(bay, half);
                match boundary_at(i, half) {
                    Some(b) => {
                        let o = through(&b.equipment);
                        net.v_pair(x - o, y0, y1, LaneKind::Cross);
                        net.v_pair(x + o, y0, y1, LaneKind::Cross);
                    }
                    None => net.v_pair(x, y0, y1, LaneKind::Cross),
                }
            }
        }
    }

    let mut equipment: Vec<Placed> = Vec::new();
    let mut blocks = Vec::new();
    let mut area_zones = Vec::new();
    let mut pending: Vec<PendingPort> = Vec::new();
    let mut pending_banks: Vec<PendingBank> = Vec::new();
    let mut counter: BTreeMap<String, usize> = BTreeMap::new();
    // A unit's tag: its zone's code, its kind's code, its number in both.
    let mut next_id = |zone: &str, kind: &str| {
        let k = counter.entry(format!("{zone}-{kind}")).or_default();
        *k += 1;
        format!("{zone}-{kind}-{k:02}")
    };
    let height_of = |id: &str| -> f64 {
        spec.equipment
            .get(id)
            .map_or(0.0, |u| number(&u.transfer_height).unwrap_or(0.0))
    };
    let restricted_of = |id: &str| spec.equipment.get(id).is_some_and(|u| u.restricted);
    let name_of = |id: &str| catalogue(id).map_or_else(|| id.to_owned(), |e| e.label.clone());

    // Equipment across a boundary: a column along it, entered from the west
    // zone's aisle at the front and the east zone's at the back.
    for (bay, (i, &x)) in (0..bays).flat_map(|bay| xs.iter().enumerate().map(move |ix| (bay, ix))) {
        for half in Half::BOTH {
            let Some(b) = boundary_at(i, half) else {
                continue;
            };
            let Some(arch) = catalogue(&b.equipment) else {
                continue;
            };
            let face_w = arch.values.get("width").and_then(bottom).unwrap_or(0.0);
            let depth = arch.values.get("depth").and_then(top).unwrap_or(0.0);
            let gap = gap_of(&b.equipment);
            let (hy0, hy1) = halves(bay, half);
            let fits = ((hy1 - hy0 + gap) / (face_w + gap)).floor().max(0.0);
            if fits < 1.0 {
                warnings.push(format!(
                    "{}: no room across the {} / {} boundary",
                    arch.label, b.west, b.east
                ));
                continue;
            }
            let used = fits.mul_add(face_w + gap, -gap);
            let o = through(&b.equipment);
            let mut y0 = hy0 + (hy1 - hy0 - used) / 2.0;
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a few units along one boundary"
            )]
            for _ in 0..fits as usize {
                let yc = y0 + face_w / 2.0;
                let zone_code = zones
                    .iter()
                    .find(|z| z.id == b.west)
                    .map_or("", |z| z.code.as_str());
                let id = next_id(zone_code, &arch.code);
                equipment.push(Placed {
                    id,
                    archetype: b.equipment.clone(),
                    name: arch.label.clone(),
                    zone: b.west.clone(),
                    kind: PlacedKind::Process,
                    rect: [x - depth / 2.0, y0, x + depth / 2.0, y0 + face_w],
                    ports: Vec::new(),
                    restricted: restricted_of(&b.equipment),
                    transfer_height: height_of(&b.equipment),
                    bay,
                });
                let e = equipment.len() - 1;
                pending.push(PendingPort {
                    equipment: e,
                    root: [x - o + h, yc],
                    end: [x - depth / 2.0 + p.dock_inset, yc],
                });
                pending.push(PendingPort {
                    equipment: e,
                    root: [x + o - h, yc],
                    end: [x + depth / 2.0 - p.dock_inset, yc],
                });
                y0 += face_w + gap;
            }
        }
    }

    // 4 – 6 Half-zones: segments, bands of rows, stockers, service blocks.
    for (bay, (zi, zone)) in
        (0..bays).flat_map(|bay| zones.iter().enumerate().map(move |z| (bay, z)))
    {
        let y_c = y_c + lift(bay);
        for half in Half::BOTH {
            let (hy0, hy1) = halves(bay, half);
            let mut zx0 = xs[zi];
            let mut zx1 = xs[zi + 1];
            if let Some(b) = boundary_at(zi, half) {
                zx0 += through(&b.equipment);
            }
            if let Some(b) = boundary_at(zi + 1, half) {
                zx1 -= through(&b.equipment);
            }
            let mut segs: Vec<Fill> = zone.fills(half).to_vec();
            if segs.is_empty() {
                continue;
            }
            merge_segments(
                &mut segs,
                zx1 - zx0,
                margin,
                &seg_need,
                &mut notes,
                &mut warnings,
                zone,
                half,
            );
            let wsum: f64 = segs.iter().map(Fill::weight).sum();
            let mut sw: Vec<f64> = segs
                .iter()
                .map(|f| (zx1 - zx0) * f.weight() / wsum)
                .collect();
            let smin: Vec<f64> = segs.iter().map(|f| seg_need(f) + 2.0 * margin).collect();
            give_way(&mut sw, &smin, |_| {});
            let mut bx = vec![zx0];
            for w in &sw[..sw.len() - 1] {
                bx.push(half_m(bx[bx.len() - 1] + w));
            }
            bx.push(zx1);
            let (yv0, yv1) = span(bay, half);
            for &b in &bx[1..bx.len() - 1] {
                net.v_pair(b, yv0, yv1, LaneKind::Cross);
            }
            for (si, fill) in segs.iter().enumerate() {
                let far_w = bx[si] - h;
                let far_e = bx[si + 1] + h;
                let ux0 = bx[si] + margin;
                let ux1 = bx[si + 1] - margin;
                match fill {
                    Fill::Rows { rows, .. } => {
                        let usable = hy1 - hy0;
                        let band_min = 2.0f64.mul_add(p.band_row_min, 2.0 * (h + clear));
                        let bands = (usable / band_min).floor().max(1.0);
                        let bh = usable / bands;
                        #[allow(
                            clippy::cast_possible_truncation,
                            clippy::cast_sign_loss,
                            clippy::cast_precision_loss,
                            reason = "a few bands per half"
                        )]
                        for j in 0..bands as usize {
                            let b0 = hy0 + bh * j as f64;
                            let yc = half_m(b0 + bh / 2.0);
                            net.h_pair(yc, far_w, far_e, LaneKind::Band);
                            let depth = (bh - 2.0 * (h + clear)) / 2.0 - p.row_depth_margin;
                            let below = &rows[(2 * j) % rows.len()];
                            let above = &rows[(2 * j + 1) % rows.len()];
                            for (keys, side, lane_y) in
                                [(below, -1.0, yc - h), (above, 1.0, yc + h)]
                            {
                                let row = Row {
                                    x0: ux0,
                                    x1: ux1,
                                    face: lane_y + side * clear,
                                    side,
                                    depth,
                                    lane_y,
                                    bay,
                                };
                                fill_row(
                                    &row,
                                    keys,
                                    zone,
                                    spec,
                                    pack,
                                    &p,
                                    &mut next_id,
                                    &mut equipment,
                                    &mut pending,
                                    &mut warnings,
                                );
                            }
                        }
                    }
                    Fill::Stocker {
                        equipment: arch, ..
                    } => {
                        let two_r = 2.0 * p.turn_radius;
                        let (lane_y, rect) = match half {
                            Half::North => {
                                let y = y_c + h + two_r;
                                (y, [ux0, y + p.stocker_setback, ux1, hy1])
                            }
                            Half::South => {
                                let y = y_c - h - two_r;
                                (y, [ux0, hy0, ux1, y - p.stocker_setback])
                            }
                        };
                        net.lane([far_w, lane_y], [far_e, lane_y], LaneKind::Local, false);
                        let id = next_id(
                            &zone.code,
                            catalogue(arch).map_or(arch.as_str(), |e| e.code.as_str()),
                        );
                        equipment.push(Placed {
                            id,
                            archetype: arch.clone(),
                            name: name_of(arch),
                            zone: zone.id.clone(),
                            kind: PlacedKind::Stocker,
                            rect,
                            ports: Vec::new(),
                            restricted: restricted_of(arch),
                            transfer_height: height_of(arch),
                            bay,
                        });
                        let e = equipment.len() - 1;
                        let (face_y, inside) = match half {
                            Half::North => (rect[1], rect[1] + p.dock_inset),
                            Half::South => (rect[3], rect[3] - p.dock_inset),
                        };
                        debug_assert!((face_y - lane_y).abs() > p.dock_inset);
                        let mut x = ux0 + p.stocker_port_pitch;
                        while x + p.stocker_port_pitch <= ux1 - p.stocker_port_end {
                            for at in [x, x + p.stocker_port_pitch] {
                                pending.push(PendingPort {
                                    equipment: e,
                                    root: [at, lane_y],
                                    end: [at, inside],
                                });
                            }
                            x += p.stocker_port_group;
                        }
                    }
                    Fill::Service { .. } => {
                        let depth = p.service_block_depth;
                        let rect = match half {
                            Half::North => [ux0, hy1 - depth, ux1, hy1],
                            Half::South => [ux0, hy0, ux1, hy0 + depth],
                        };
                        blocks.push(Block {
                            name: format!("{} service", zone.name),
                            rect,
                        });
                        let mut ys = Vec::new();
                        let mut k: f64 = 0.0;
                        loop {
                            let y = match half {
                                Half::North => k.mul_add(p.bank_pitch, hy0 + p.pocket_length),
                                Half::South => k.mul_add(-p.bank_pitch, hy1 - p.pocket_length),
                            };
                            let ok = match half {
                                Half::North => y + p.pocket_length <= hy1 - depth,
                                Half::South => y - p.pocket_length >= hy0 + depth,
                            };
                            if !ok {
                                break;
                            }
                            ys.push(y);
                            k += 1.0;
                        }
                        pending_banks.push(PendingBank {
                            bay,
                            ys,
                            far_w,
                            far_e,
                            ux0,
                            ux1,
                            hy0,
                            hy1,
                        });
                    }
                }
            }
        }
    }

    // 6a Wait banks, once the row aisles are down so a collector keeps clear of them.
    // A lane over the bank's stretch ends on the same cross aisle, so the two
    // crossings there keep the stop distance too.
    let lane_gap = p.bank_clearance.max(stop_gap);
    let mut banks: Vec<Bank> = Vec::new();
    for pb in pending_banks {
        let mut placed: Vec<f64> = Vec::new();
        for yb in &pb.ys {
            let others: Vec<f64> = net
                .lanes
                .iter()
                .filter(|l| l.d.1 == 0)
                .filter(|l| {
                    let (a, b) = (xy(l.a)[0], xy(l.b)[0]);
                    a.min(b) <= pb.far_e && a.max(b) >= pb.far_w
                })
                .map(|l| xy(l.a)[1])
                .collect();
            let found = search(*yb, 4.0).into_iter().find(|&y| {
                y >= pb.hy0 + p.pocket_length
                    && y <= pb.hy1 - p.pocket_length
                    && others.iter().all(|&o| (y - o).abs() >= lane_gap)
                    && placed.iter().all(|&o| (y - o).abs() >= p.bank_clearance)
                    && placed
                        .iter()
                        .all(|&o| (y - o).abs() >= p.bank_pitch - SEARCH_STEP_M)
            });
            if let Some(y) = found {
                net.lane([pb.far_w, y], [pb.far_e, y], LaneKind::Local, false);
                banks.push(Bank {
                    bay: pb.bay,
                    lane: net.lanes.len() - 1,
                    y,
                    x0: pb.ux0,
                    x1: pb.ux1,
                    cursor: pb.ux0,
                    second: false,
                });
                placed.push(y);
            }
        }
    }

    // 7 Junction arcs, before anything that keeps its distance from them; then ports.
    net.junctions();

    // Exits: past the last cross aisle, docked into from its east lane where
    // the port keeps its distance from the aisle's stops, nearest the half's
    // middle, and running out through the east wall, which moves east to hold
    // them. More than one of an entry stand side by side along the wall, the
    // equipment gap between them, each in the next place nearest the middle.
    let east_lane = xs[xs.len() - 1] + h;
    let mut exit_groups = Vec::new();
    for (bay, (entry, exit)) in
        (0..bays).flat_map(|bay| spec.exits.iter().enumerate().map(move |e| (bay, e)))
    {
        let Some(arch) = catalogue(&exit.equipment) else {
            continue;
        };
        let wanted = exits.get(&(entry, bay)).copied().unwrap_or(1);
        let mut group = ExitGroup {
            entry,
            bay,
            wanted,
            units: Vec::new(),
        };
        let face_w = arch.values.get("width").and_then(bottom).unwrap_or(0.0);
        let depth = arch.values.get("depth").and_then(top).unwrap_or(0.0);
        let apart = face_w + gap_of(&exit.equipment);
        let (hy0, hy1) = halves(bay, exit.half);
        let middle = half_m(f64::midpoint(hy0, hy1));
        let mut taken: Vec<f64> = Vec::new();
        for _ in 0..wanted {
            let Some(yc) = search(middle, (hy1 - hy0 - face_w) / 2.0)
                .into_iter()
                .find(|&y| {
                    taken.iter().all(|&t| (y - t).abs() >= apart - 1e-6)
                        && net.free(pt(east_lane, y), stop_gap, None)
                })
            else {
                warnings.push(format!(
                    "{}: no place on the east aisle keeps its distance",
                    arch.label
                ));
                break;
            };
            taken.push(yc);
            let x0 = east_lane + clear;
            let wall = ((x0 + depth - p.wall_thickness) * 2.0).ceil() / 2.0;
            if wall > width {
                notes.push(format!(
                    "{} at the east end: the building grows from {width} m to {wall} m long",
                    arch.label
                ));
                width = wall;
            }
            let id = next_id(&strips[strips.len() - 1].code, &arch.code);
            group.units.push(id.clone());
            equipment.push(Placed {
                id,
                archetype: exit.equipment.clone(),
                name: arch.label.clone(),
                zone: exit.zone.clone(),
                kind: PlacedKind::Exit,
                // To the wall's outer face: at least its own depth, past the wall.
                rect: [
                    x0,
                    yc - face_w / 2.0,
                    width + p.wall_thickness,
                    yc + face_w / 2.0,
                ],
                ports: Vec::new(),
                restricted: restricted_of(&exit.equipment),
                transfer_height: height_of(&exit.equipment),
                bay,
            });
            pending.push(PendingPort {
                equipment: equipment.len() - 1,
                root: [east_lane, yc],
                end: [x0 + p.dock_inset, yc],
            });
        }
        exit_groups.push(group);
    }
    for pp in pending {
        place_port(
            &mut net,
            &mut equipment,
            &pp,
            stop_gap,
            &mut notes,
            &mut warnings,
        );
    }

    // 8 U-turn rings.
    let (uturns, missed) = net.place_uturns(p.uturn_min_gap, p.uturn_clearance, stop_gap);
    if missed > 0 {
        notes.push(format!(
            "{missed} stretch(es) long enough found no place for a U-turn"
        ));
    }

    // 10 Ports on a pair are entered from both lanes. A crossing keeps two
    // of the widest robot clear of a U-turn's ring.
    let skipped = net.add_connectors(stop_gap.max(h + widest + STOP_SLACK_M));
    if skipped > 0 {
        notes.push(format!("{skipped} port(s) entered from the near lane only"));
    }

    // 11 Chargers and wait spots in wall pockets, then the banks; each bay
    // its own for its own robots.
    let ids: Vec<String> = zones.iter().map(|z| z.id.clone()).collect();
    let mut banks_of: Vec<Vec<Bank>> = (0..bays).map(|_| Vec::new()).collect();
    for bank in banks {
        banks_of[bank.bay].push(bank);
    }
    let mut charger_n = 0;
    let mut wait_n = 0;
    let mut wait_bays = BTreeMap::new();
    for (bay, bay_models) in bay_fleets.iter().enumerate() {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "a fleet of a few hundred robots"
        )]
        let chargers = (p.charger_ratio * bay_counts[bay] as f64).ceil() as usize;
        let waits = bay_counts[bay];
        let per_model_chargers = apportion(
            chargers,
            &bay_models.iter().map(|m| m.count).collect::<Vec<_>>(),
        );
        let mut load: BTreeMap<&str, f64> = ids.iter().map(|z| (z.as_str(), 0.0)).collect();
        for m in bay_models {
            let works: Vec<&str> = if m.zones.is_empty() {
                ids.iter().map(String::as_str).collect()
            } else {
                m.zones.iter().map(String::as_str).collect()
            };
            #[allow(clippy::cast_precision_loss, reason = "small counts")]
            let each = m.count as f64 / works.len() as f64;
            for z in works {
                *load.entry(z).or_default() += each;
            }
        }
        let wait_counts = apportion_f(
            waits,
            &ids.iter().map(|z| load[z.as_str()]).collect::<Vec<_>>(),
        );
        let oy = lift(bay);
        let wall_lanes: Vec<(usize, f64)> = [(y_s + oy - h, -1.0), (y_n + oy + h, 1.0)]
            .into_iter()
            .filter_map(|(y, out)| {
                net.lanes
                    .iter()
                    .position(|l| {
                        l.kind == LaneKind::Perimeter && l.d.1 == 0 && (xy(l.a)[1] - y).abs() < 1e-6
                    })
                    .map(|i| (i, out))
            })
            .collect();
        let mut pockets = Pockets {
            cursor: BTreeMap::new(),
            spacing: pocket_spacing,
            length: p.pocket_length,
            walls: wall_lanes,
            banks: std::mem::take(&mut banks_of[bay]),
        };
        for (m, count) in bay_models.iter().zip(&per_model_chargers) {
            let works: Vec<usize> = if m.zones.is_empty() {
                (0..strips.len()).collect()
            } else {
                m.zones
                    .iter()
                    .filter_map(|z| strips.iter().position(|s| &s.id == z))
                    .collect()
            };
            for k in 0..*count {
                let zi = works[k % works.len()];
                let id = next_id(&strips[zi].code, "CHG");
                let Some((contact, heading)) =
                    pockets.place(&mut net, &strips, zi, &BranchKind::Charger, &id, &mut notes)
                else {
                    warnings.push(format!("charger {id}: no pocket left"));
                    continue;
                };
                let c = xy(contact);
                let (dx, dy) = (heading.cos(), heading.sin());
                let at = [c[0] + dx * CHARGER_REACH_M, c[1] + dy * CHARGER_REACH_M];
                equipment.push(Placed {
                    id: id.clone(),
                    archetype: String::new(),
                    name: format!("charger for {}", m.name),
                    zone: strips[zi].id.clone(),
                    kind: PlacedKind::Charger,
                    rect: [at[0] - 0.5, at[1] - 0.3, at[0] + 0.5, at[1] + 0.3],
                    ports: vec![PortAt {
                        id: format!("{id}-C1"),
                        node: contact,
                        heading,
                    }],
                    restricted: false,
                    transfer_height: 0.0,
                    bay,
                });
                charger_n += 1;
            }
        }
        for (zi, count) in wait_counts.iter().enumerate() {
            for _ in 0..*count {
                let id = next_id(&strips[zi].code, "WT");
                if pockets
                    .place(&mut net, &strips, zi, &BranchKind::Wait, &id, &mut notes)
                    .is_some()
                {
                    wait_n += 1;
                    wait_bays.insert(id, bay);
                } else {
                    warnings.push(format!("wait spot {id}: no pocket left"));
                }
            }
        }
    }

    // 12 Build.
    let graph = net.build();
    for e in &mut equipment {
        e.ports.retain(|port| graph.nodes.contains_key(&port.node));
    }
    if graph.dropped > 0 {
        warnings.push(format!(
            "{} path node(s) had no way in or out",
            graph.dropped
        ));
    }
    if net.arcs_skipped > 0 {
        notes.push(format!(
            "{} right turn(s) stay square: their arc would stand too near another stop",
            net.arcs_skipped
        ));
    }

    // Junction zones: one robot at a time where two pairs cross. Two runs on
    // one centre line can meet a crossing run at the same point; the crossing
    // gets one zone, since two zones on one square make a robot standing there
    // hold both and wait for both.
    let jz = p.junction_zone / 2.0;
    for rh in &net.runs_h {
        for rv in &net.runs_v {
            if rh.lo - 1e-6 <= rv.centre
                && rv.centre <= rh.hi + 1e-6
                && rv.lo - 1e-6 <= rh.centre
                && rh.centre <= rv.hi + 1e-6
            {
                let rect = [
                    rv.centre - jz,
                    rh.centre - jz,
                    rv.centre + jz,
                    rh.centre + jz,
                ];
                let same =
                    |z: &AreaZone| z.rect.iter().zip(&rect).all(|(a, b)| (a - b).abs() < 1e-6);
                if area_zones.iter().any(same) {
                    continue;
                }
                let n = area_zones.len() + 1;
                area_zones.push(AreaZone {
                    id: format!("junction-{n:03}"),
                    name: format!("junction {n}"),
                    taxonomy: "route",
                    rect,
                });
            }
        }
    }
    for e in equipment.iter().filter(|e| e.restricted) {
        area_zones.push(AreaZone {
            id: format!("{}-restricted", e.id),
            name: format!("{} (restricted)", e.name),
            taxonomy: "restricted",
            rect: e.rect,
        });
    }

    #[allow(clippy::cast_precision_loss, reason = "a handful of bays")]
    let height = pitch.mul_add((bays - 1) as f64, height);
    Ok(Site {
        width,
        height,
        bays,
        pitch,
        wait_bays,
        exits: exit_groups,
        exit_port: p.exit_port,
        strips,
        equipment,
        blocks,
        zones: area_zones,
        graph,
        models,
        chargers: charger_n,
        waits: wait_n,
        uturns,
        min_link,
        notes,
        warnings,
    })
}

/// The fleet by model: each share of `n` robots rounded, the rest to the last.
fn fleet(spec: &SiteSpec, pack: &KnowledgePack, n: usize) -> Result<Vec<Model>, Vec<PackIssue>> {
    let mut issues = Vec::new();
    if spec.fleet.is_empty() {
        issues.push(issue("fleet", "the layout needs the fleet's models"));
    }
    let mut models = Vec::new();
    for (i, share) in spec.fleet.iter().enumerate() {
        let Some(robot) = pack.robots.get(&share.robot) else {
            issues.push(issue(format!("fleet[{i}]"), "not a catalogued robot"));
            continue;
        };
        let (Some(width), Some(length)) = (
            robot.values.get("width").and_then(top),
            robot.values.get("length").and_then(top),
        ) else {
            issues.push(issue(format!("fleet[{i}]"), "the archetype has no outline"));
            continue;
        };
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "a fleet of a few hundred robots"
        )]
        let count = (share.share.value.unwrap_or(0.0) * n as f64).round() as usize;
        models.push(Model {
            robot: share.robot.clone(),
            name: robot.label.clone(),
            count,
            zones: share.zones.clone(),
            width,
            length,
            bays: Vec::new(),
        });
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    let assigned: usize = models.iter().map(|m| m.count).sum();
    if let Some(last) = models.last_mut() {
        last.count = (last.count + n).saturating_sub(assigned);
    }
    for m in &mut models {
        m.bays = vec![m.count];
    }
    Ok(models)
}

/// `total` split in proportion to `weights`, rounded, the rest to the last.
fn apportion(total: usize, weights: &[usize]) -> Vec<usize> {
    #[allow(clippy::cast_precision_loss, reason = "small counts")]
    let w: Vec<f64> = weights.iter().map(|&x| x as f64).collect();
    let mut out = apportion_f(total, &w);
    // `apportion_f` gives the rest to the heaviest; models give it to the last.
    let sum: usize = out.iter().sum();
    if let Some(last) = out.last_mut() {
        *last = (*last + total).saturating_sub(sum);
    }
    out
}

/// `total` split in proportion to `weights`, rounded, the rest to the heaviest.
fn apportion_f(total: usize, weights: &[f64]) -> Vec<usize> {
    let sum: f64 = weights.iter().sum();
    if sum <= 0.0 || weights.is_empty() {
        return vec![0; weights.len()];
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "small counts"
    )]
    let mut out: Vec<usize> = weights
        .iter()
        .map(|w| (total as f64 * w / sum).round() as usize)
        .collect();
    let given: usize = out.iter().sum();
    let heaviest = weights
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .map_or(0, |(i, _)| i);
    out[heaviest] = (out[heaviest] + total).saturating_sub(given);
    out
}

/// Raises every width below its minimum to it; the others give way in
/// proportion. `report` hears which were raised, once.
fn give_way(widths: &mut [f64], minimum: &[f64], mut report: impl FnMut(&[usize])) {
    for _ in 0..10 {
        let short: Vec<usize> = (0..widths.len())
            .filter(|&i| widths[i] < minimum[i] - 1e-6)
            .collect();
        if short.is_empty() {
            return;
        }
        let extra: f64 = short.iter().map(|&i| minimum[i] - widths[i]).sum();
        let rest: Vec<usize> = (0..widths.len()).filter(|i| !short.contains(i)).collect();
        let rest_w: f64 = rest.iter().map(|&i| widths[i]).sum();
        if rest.is_empty() || rest_w <= 0.0 {
            return;
        }
        for &i in &short {
            widths[i] = minimum[i];
        }
        for &i in &rest {
            widths[i] -= extra * widths[i] / rest_w;
        }
        report(&short);
    }
}

/// Two rows segments' rows side by side: each row takes both segments'
/// archetypes, so every archetype still stands once.
fn merge_rows(a: &[Vec<String>], b: &[Vec<String>]) -> Vec<Vec<String>> {
    (0..a.len().max(b.len()))
        .map(|j| {
            let mut row: Vec<String> = a[j % a.len()].clone();
            for k in &b[j % b.len()] {
                if !row.contains(k) {
                    row.push(k.clone());
                }
            }
            row
        })
        .collect()
}

/// Merges a rows segment too narrow for its widest equipment into a
/// neighbouring rows segment, until the segments fit the half-zone.
#[allow(
    clippy::too_many_arguments,
    reason = "the half-zone's context, read once"
)]
fn merge_segments(
    segs: &mut Vec<Fill>,
    width: f64,
    margin: f64,
    need: &dyn Fn(&Fill) -> f64,
    notes: &mut Vec<String>,
    warnings: &mut Vec<String>,
    zone: &ZoneSpec,
    half: Half,
) {
    let at = format!("{} {}", zone.id, half.word());
    while segs.len() > 1 {
        if segs.iter().map(|f| need(f) + 2.0 * margin).sum::<f64>() <= width {
            return;
        }
        let rows: Vec<usize> = (0..segs.len())
            .filter(|&i| matches!(segs[i], Fill::Rows { .. }))
            .collect();
        let Some(&i) = rows
            .iter()
            .min_by(|&&a, &&b| need(&segs[a]).total_cmp(&need(&segs[b])))
        else {
            warnings.push(format!("{at}: segments too narrow and none to merge"));
            return;
        };
        let j = if i + 1 < segs.len() && matches!(segs[i + 1], Fill::Rows { .. }) {
            i + 1
        } else if i > 0 && matches!(segs[i - 1], Fill::Rows { .. }) {
            i - 1
        } else {
            warnings.push(format!(
                "{at}: segments too narrow and no neighbour to merge"
            ));
            return;
        };
        let (a, c) = (i.min(j), i.max(j));
        let (
            Fill::Rows {
                rows: ra,
                weight: wa,
            },
            Fill::Rows {
                rows: rc,
                weight: wc,
            },
        ) = (&segs[a], &segs[c])
        else {
            return;
        };
        let merged = Fill::Rows {
            rows: merge_rows(ra, rc),
            weight: wa + wc,
        };
        notes.push(format!(
            "{at}: narrow segments {} and {} merged",
            a + 1,
            c + 1
        ));
        segs.splice(a..=c, [merged]);
    }
}

/// A row of equipment along one side of a band aisle.
struct Row {
    x0: f64,
    x1: f64,
    /// The row's face toward the aisle (y).
    face: f64,
    /// `1` for a row above its aisle, `-1` below.
    side: f64,
    depth: f64,
    /// The aisle lane its ports are entered from (y).
    lane_y: f64,
    bay: usize,
}

/// Sets equipment along a row, alternating `keys`, centred in it; ports wait
/// for the junction arcs.
#[allow(clippy::too_many_arguments, reason = "the row's context, read once")]
#[allow(
    clippy::many_single_char_names,
    reason = "the geometry reads as its formulas: `h` half a lane pair, `p` the site values"
)]
fn fill_row(
    row: &Row,
    keys: &[String],
    zone: &ZoneSpec,
    spec: &SiteSpec,
    pack: &KnowledgePack,
    p: &Params,
    next_id: &mut dyn FnMut(&str, &str) -> String,
    equipment: &mut Vec<Placed>,
    pending: &mut Vec<PendingPort>,
    warnings: &mut Vec<String>,
) {
    let span = row.x1 - row.x0;
    let gap_of = |k: &str| {
        spec.equipment
            .get(k)
            .and_then(|u| u.gap.as_ref())
            .and_then(number)
            .unwrap_or(p.equipment_gap)
    };
    let gaps: f64 = keys[..keys.len() - 1].iter().map(|k| gap_of(k)).sum();
    // A ranged length shares what the fixed ones leave of the row.
    let face = |k: &String| pack.equipment.get(k).and_then(|a| a.values.get("width"));
    let fixed: f64 = keys.iter().filter_map(|k| face(k)?.value).sum();
    let ranged = keys
        .iter()
        .filter(|k| face(k).is_some_and(|f| f.range.is_some() && f.value.is_none()))
        .count()
        .max(1);
    let mut plan: Vec<(&String, f64, f64)> = Vec::new();
    let mut x = 0.0;
    let mut i = 0;
    loop {
        let k = &keys[i % keys.len()];
        let Some(arch) = pack.equipment.get(k) else {
            break;
        };
        let Some(face) = arch.values.get("width") else {
            break;
        };
        #[allow(clippy::cast_precision_loss, reason = "a few archetypes per row")]
        let w = match face.range {
            Some(r) if face.value.is_none() => {
                let w = r.max.min((span - gaps - fixed) / ranged as f64);
                (w >= r.min - 1e-6).then_some(w)
            }
            _ => face.value,
        };
        let Some(w) = w else {
            break;
        };
        if x + w > span + 1e-6 {
            break;
        }
        plan.push((k, x, w));
        x += w + gap_of(k);
        i += 1;
        // One line of a ranged length fills the row alone.
        if face.range.is_some() && face.value.is_none() && keys.len() == 1 {
            break;
        }
    }
    for k in keys {
        if !plan.iter().any(|(pk, _, _)| *pk == k) {
            warnings.push(format!("{k}: a row of {span:.0} m has no room for it"));
        }
    }
    let Some(&(_, last_x, last_w)) = plan.last() else {
        return;
    };
    let left = row.x0 + (span - (last_x + last_w)) / 2.0;
    for (k, ox, w) in plan {
        let arch = &pack.equipment[k.as_str()];
        let d = arch
            .values
            .get("depth")
            .and_then(top)
            .map_or(row.depth, |d| d.min(row.depth));
        let x0 = left + ox;
        let rect = if row.side > 0.0 {
            [x0, row.face, x0 + w, row.face + d]
        } else {
            [x0, row.face - d, x0 + w, row.face]
        };
        let id = next_id(&zone.code, &arch.code);
        let usage = spec.equipment.get(k.as_str());
        equipment.push(Placed {
            id,
            archetype: k.clone(),
            name: arch.label.clone(),
            zone: zone.id.clone(),
            kind: PlacedKind::Process,
            rect,
            ports: Vec::new(),
            restricted: usage.is_some_and(|u| u.restricted),
            transfer_height: usage
                .and_then(|u| number(&u.transfer_height))
                .unwrap_or(0.0),
            bay: row.bay,
        });
        let e = equipment.len() - 1;
        let count = arch.values.get("ports").and_then(top).unwrap_or(1.0);
        let offsets = port_offsets(w, count, usage);
        for o in offsets {
            let px = x0 + w / 2.0 + o;
            pending.push(PendingPort {
                equipment: e,
                root: [px, row.lane_y],
                end: [px, row.face + row.side * p.dock_inset],
            });
        }
    }
}

/// Where along a face of width `w` its ports stand, from its centre.
fn port_offsets(w: f64, count: f64, usage: Option<&super::site::EquipmentUse>) -> Vec<f64> {
    if let Some(inset) = usage.and_then(|u| u.port_inset.as_ref()).and_then(number) {
        let o = w / 2.0 - inset;
        return vec![-o, o];
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a handful of ports"
    )]
    let n = count.round().max(1.0) as i32;
    let spacing = usage
        .and_then(|u| u.port_spacing.as_ref())
        .and_then(number)
        .unwrap_or(0.0);
    (0..n)
        .map(|k| (f64::from(k) - f64::from(n - 1) / 2.0) * spacing)
        .collect()
}

/// Offsets to try around a point, nearest first: `0, +s, -s, +2s, …` up to `reach`.
fn search(base: f64, reach: f64) -> Vec<f64> {
    #[allow(clippy::cast_possible_truncation, reason = "a handful of search steps")]
    let steps = (reach / SEARCH_STEP_M).round() as i32;
    let mut out = vec![base];
    for k in 1..=steps {
        let d = f64::from(k) * SEARCH_STEP_M;
        out.push(base + d);
        out.push(base - d);
    }
    out
}

/// Sets a port on its lane, keeping the stop distance: at its own place, at
/// a neighbour's entry node, or slid along its face.
fn place_port(
    net: &mut Net,
    equipment: &mut [Placed],
    pp: &PendingPort,
    stop_gap: f64,
    notes: &mut Vec<String>,
    warnings: &mut Vec<String>,
) {
    let e = &equipment[pp.equipment];
    let [x0, y0, x1, y1] = e.rect;
    // A port entered from a horizontal lane slides along x, else along y,
    // a metre short of the face's ends; a face narrower than that keeps it
    // at its middle.
    let along_x = (pp.root[1] - pp.end[1]).abs() > 1e-6;
    let (a, b) = if along_x { (x0, x1) } else { (y0, y1) };
    let (lo, hi) = if b - a > 2.0 {
        (a + 1.0, b - 1.0)
    } else {
        let mid = f64::midpoint(a, b);
        (mid, mid)
    };
    let base = if along_x { pp.root[0] } else { pp.root[1] };
    let root_pt = pt(pp.root[0], pp.root[1]);
    let lanes = net.lanes_at(root_pt, false);
    let mut candidates = vec![base];
    let mut snaps: Vec<f64> = lanes
        .iter()
        .flat_map(|&i| net.lane_points(i))
        .filter(|q| net.branches.iter().any(|b| b.root == *q))
        .map(|q| if along_x { xy(q)[0] } else { xy(q)[1] })
        .filter(|c| {
            let d = (c - base).abs();
            d > 1e-6 && d < stop_gap
        })
        .collect();
    snaps.sort_by(f64::total_cmp);
    candidates.extend(snaps);
    candidates.extend(search(base, PORT_SLIDE_M).into_iter().skip(1));
    let heading = (pp.end[1] - pp.root[1]).atan2(pp.end[0] - pp.root[0]);
    for c in candidates {
        if c < lo || c > hi {
            continue;
        }
        let (root, end) = if along_x {
            (pt(c, pp.root[1]), pt(c, pp.end[1]))
        } else {
            (pt(pp.root[0], c), pt(pp.end[0], c))
        };
        if !net.free(root, stop_gap, None) {
            continue;
        }
        let k = equipment[pp.equipment].ports.len() + 1;
        let id = format!("{}-P{k}", equipment[pp.equipment].id);
        net.branch(root, end, BranchKind::Port, id.clone(), None);
        equipment[pp.equipment].ports.push(PortAt {
            id,
            node: end,
            heading,
        });
        if (c - base).abs() > 1e-6 {
            notes.push(format!(
                "{}: a port moved {:+.1} m to keep its distance from another stop",
                equipment[pp.equipment].id,
                c - base
            ));
        }
        return;
    }
    warnings.push(format!(
        "{}: a port found no place that keeps its distance",
        equipment[pp.equipment].id
    ));
}

/// Wall pockets and bank stubs, handed out zone by zone.
struct Pockets {
    /// Next free x along each wall lane, per zone.
    cursor: BTreeMap<(usize, usize), f64>,
    spacing: f64,
    length: f64,
    /// Wall lanes and the side the wall is on (`-1` south, `1` north).
    walls: Vec<(usize, f64)>,
    banks: Vec<Bank>,
}

impl Pockets {
    /// Places a pocket for zone `zi`: its own walls, then a bank, then the
    /// nearest other zones' walls. Answers the end node and the heading a
    /// robot faces there.
    fn place(
        &mut self,
        net: &mut Net,
        strips: &[Strip],
        zi: usize,
        kind: &BranchKind,
        id: &str,
        notes: &mut Vec<String>,
    ) -> Option<(Pt, f64)> {
        if let Some(found) = self.wall(net, strips, zi, kind, id) {
            return Some(found);
        }
        if let Some(found) = self.bank(net, kind, id) {
            notes.push(format!(
                "{id}: no wall room in {}, set in a wait bank",
                strips[zi].id
            ));
            return Some(found);
        }
        let mut order: Vec<usize> = (0..strips.len()).filter(|&z| z != zi).collect();
        order.sort_by_key(|&z| z.abs_diff(zi));
        for z in order {
            if let Some(found) = self.wall(net, strips, z, kind, id) {
                notes.push(format!(
                    "{id}: no room in {}, set in {}",
                    strips[zi].id, strips[z].id
                ));
                return Some(found);
            }
        }
        None
    }

    fn wall(
        &mut self,
        net: &mut Net,
        strips: &[Strip],
        zi: usize,
        kind: &BranchKind,
        id: &str,
    ) -> Option<(Pt, f64)> {
        for wi in 0..self.walls.len() {
            let (lane, out) = self.walls[wi];
            let y = xy(net.lanes[lane].a)[1];
            let start = strips[zi].x0 + 2.0;
            let mut x = *self.cursor.get(&(zi, wi)).unwrap_or(&start);
            while x <= strips[zi].x1 - 2.0 {
                let root = pt(x, y);
                // A cross aisle that runs on past the wall lane, into the next
                // bay, would run through a pocket dug where it crosses.
                let crossed = !net
                    .lanes_at(pt(x, out.mul_add(SEARCH_STEP_M, y)), false)
                    .is_empty();
                if !crossed && net.free(root, self.spacing, Some(&[lane])) {
                    let end = pt(x, out.mul_add(self.length, y));
                    self.cursor.insert((zi, wi), x + self.spacing);
                    return Some(self.dig(net, root, end, kind, id));
                }
                x += SEARCH_STEP_M;
            }
            self.cursor.insert((zi, wi), x);
        }
        None
    }

    fn bank(&mut self, net: &mut Net, kind: &BranchKind, id: &str) -> Option<(Pt, f64)> {
        for bi in 0..self.banks.len() {
            loop {
                let bank = &self.banks[bi];
                if bank.cursor > bank.x1 {
                    break;
                }
                let x = bank.cursor;
                let root = pt(x, bank.y);
                if bank.second {
                    let end = pt(x, bank.y - self.length);
                    self.banks[bi].second = false;
                    self.banks[bi].cursor = x + self.spacing;
                    return Some(self.dig(net, root, end, kind, id));
                }
                if net.free(root, self.spacing, Some(&[bank.lane])) && x >= bank.x0 {
                    let end = pt(x, bank.y + self.length);
                    self.banks[bi].second = true;
                    return Some(self.dig(net, root, end, kind, id));
                }
                self.banks[bi].cursor = x + SEARCH_STEP_M;
            }
        }
        None
    }

    fn dig(&self, net: &mut Net, root: Pt, end: Pt, kind: &BranchKind, id: &str) -> (Pt, f64) {
        let (r, e) = (xy(root), xy(end));
        let heading = (e[1] - r[1]).atan2(e[0] - r[0]);
        let width = (*kind == BranchKind::Wait).then_some(self.spacing);
        net.branch(root, end, kind.clone(), id.to_owned(), width);
        (end, heading)
    }
}
