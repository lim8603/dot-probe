//! The map of the robots' wireless signal: what they report of their link and
//! where their reports break off, gathered by floor cell. See ADR-110.
//!
//! The robot actors hand over a [`SignalNote`] for each report of a robot whose
//! place is believed and for each link drop. [`Gathered`] adds them up by cell
//! in memory, the keeper adds that to the ledger every few minutes, and the
//! REST surface grades the cells of the last days ([`graded`]) and joins the
//! dead ones into zones ([`zones`]). None of it runs in the tick, and nothing
//! the fleet decides reads it.
//!
//! A dead spot sends no samples, so a cell nothing is known of is not listed at
//! all, or is [`SignalGrade::Unknown`]: it is never taken for a weak one.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use probe_fleet_interface::{LinkMedium, LinkSample};
use probe_world::BundleRef;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::comms_config::LinkNotes;
use crate::link_drops::LinkDrop;

#[cfg(feature = "serve")]
pub mod keeper;
#[cfg(feature = "serve")]
pub mod store;
#[cfg(test)]
mod tests;

/// The width of a histogram step, dB.
pub const STEP_DB: i32 = 5;
/// Where the signal histogram starts, dBm: under the weakest RSRP reported.
pub const SIGNAL_FROM_DBM: i32 = -140;
/// Steps of the signal histogram, up to -20 dBm.
pub const SIGNAL_STEPS: usize = 24;
/// Where the quality histogram starts, dB: under the worst SINR reported.
pub const QUALITY_FROM_DB: i32 = -20;
/// Steps of the quality histogram, up to 60 dB.
pub const QUALITY_STEPS: usize = 16;

/// The share of the samples that lies under the value a cell is graded by.
const LOW_SHARE: f64 = 0.10;

/// How far under the weak threshold the low tenth of a cell's signal makes it
/// bad, dB.
const BAD_BELOW_DB: f64 = 5.0;
/// How far under it the cell is dead, dB: with the default thresholds -90 dBm
/// of Wi-Fi and -125 dBm of cellular, where a link hardly holds.
const DEAD_BELOW_DB: f64 = 15.0;

/// Link drops from which on a cell can be dead by its drops: one or two may be
/// a passing fault anywhere.
const DEAD_DROPS: u64 = 3;
/// The share of the robots' time in a cell lost to drops from which on it is
/// dead.
const DEAD_DROP_SHARE: f64 = 0.10;

/// How close together two samples of a robot that stays in its cell may be, ms:
/// just under the second between two state heartbeats, so none is missed for
/// arriving a little early and reports sent for a change add no weight.
const SAMPLE_EVERY_MS: u64 = 900;

/// The most rows gathered in memory: at a cell of 2 m, 200 000 m² of driven
/// floor. Past it no new cell is taken until they are written.
pub const GATHERED_LIMIT: usize = 50_000;

const DAY_MS: i64 = 86_400_000;

/// What a robot is connected over.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SignalMedium {
    Wifi,
    /// 5G or LTE.
    Cellular,
    /// The robot did not say, or reports no link at all.
    Unknown,
}

impl SignalMedium {
    /// The medium `link` names.
    #[must_use]
    pub fn of(link: Option<&LinkSample>) -> Self {
        match link.map(|link| link.medium) {
            Some(LinkMedium::Wifi) => Self::Wifi,
            Some(LinkMedium::Cellular) => Self::Cellular,
            Some(LinkMedium::Unknown) | None => Self::Unknown,
        }
    }

    /// As the ledger holds it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Wifi => "wifi",
            Self::Cellular => "cellular",
            Self::Unknown => "unknown",
        }
    }

    /// The medium the ledger holds as `name`.
    #[must_use]
    pub fn named(name: &str) -> Self {
        match name {
            "wifi" => Self::Wifi,
            "cellular" => Self::Cellular,
            _ => Self::Unknown,
        }
    }

    /// Under what a signal is weak, dBm; `None` where none can be told.
    const fn weak_dbm(self, notes: &LinkNotes) -> Option<i32> {
        match self {
            Self::Wifi => Some(notes.weak_wifi_dbm),
            Self::Cellular => Some(notes.weak_cellular_dbm),
            Self::Unknown => None,
        }
    }
}

/// What a robot's actor hands over for the map.
#[derive(Debug, Clone, PartialEq)]
pub struct SignalNote {
    pub robot_id: Uuid,
    /// When, Unix ms: the report came, or the robot was last heard before a drop.
    pub wall_ms: i64,
    /// The layout the fleet ran on then.
    pub layout: Arc<BundleRef>,
    /// Where the robot stood, map metres.
    pub at: (f64, f64),
    pub medium: SignalMedium,
    pub said: SignalSaid,
}

/// What a [`SignalNote`] tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignalSaid {
    /// A report came, with what it said of the link.
    Heard {
        signal_dbm: Option<i32>,
        quality_db: Option<i32>,
    },
    /// The reports broke off here for `ms`.
    Dropped { ms: i64 },
}

impl SignalNote {
    /// The note of `drop`; `None` for one that marks no spot: of a fleet with no
    /// layout, or of a robot that was off.
    #[must_use]
    pub fn of_drop(drop: &LinkDrop) -> Option<Self> {
        if drop.rebooted {
            return None;
        }
        Some(Self {
            robot_id: drop.robot_id,
            wall_ms: drop.started_wall_ms,
            layout: Arc::clone(drop.layout.as_ref()?),
            at: drop.from,
            medium: SignalMedium::of(drop.link_before.as_ref()),
            said: SignalSaid::Dropped {
                ms: i64::try_from(drop.duration.as_millis()).unwrap_or(i64::MAX),
            },
        })
    }
}

/// The cell of side `cell_mm` that `at` lies in; `None` for a place no floor has.
#[must_use]
pub fn cell_of(at: (f64, f64), cell_mm: i32) -> Option<(i32, i32)> {
    /// Far past any site, and few enough cells to number.
    const FLOOR_M: f64 = 1_000_000.0;
    let side_m = f64::from(cell_mm) / 1_000.0;
    let along = |v: f64| {
        #[allow(
            clippy::cast_possible_truncation,
            reason = "a whole number of at most a million metres over a cell of a metre or more"
        )]
        (v.abs() <= FLOOR_M).then(|| (v / side_m).floor() as i32)
    };
    Some((along(at.0)?, along(at.1)?))
}

/// The UTC day `wall_ms` falls on, in days since 1970.
#[must_use]
pub fn day_of(wall_ms: i64) -> i32 {
    i32::try_from(wall_ms.div_euclid(DAY_MS)).unwrap_or(i32::MAX)
}

/// When the UTC day `day` starts, Unix ms.
#[must_use]
pub fn day_start_ms(day: i32) -> i64 {
    i64::from(day) * DAY_MS
}

/// The step of a histogram from `from` with `steps` steps that `value` counts
/// in; the end steps take what lies outside.
fn step_of(value: i32, from: i32, steps: usize) -> usize {
    let step = value.saturating_sub(from).div_euclid(STEP_DB).max(0);
    usize::try_from(step).unwrap_or(0).min(steps - 1)
}

/// The value under which `share` of what `steps` counted lies, as if each step
/// were spread evenly; `None` where nothing was counted.
#[must_use]
pub fn value_at(steps: &[u64], from: i32, share: f64) -> Option<f64> {
    let total: u64 = steps.iter().sum();
    if total == 0 {
        return None;
    }
    let sought = share * as_f64(total);
    let mut under = 0.0;
    let mut low = f64::from(from);
    for &count in steps {
        let count = as_f64(count);
        if count > 0.0 && under + count >= sought {
            return Some(low + f64::from(STEP_DB) * ((sought - under) / count).clamp(0.0, 1.0));
        }
        under += count;
        low += f64::from(STEP_DB);
    }
    Some(low)
}

#[allow(
    clippy::cast_precision_loss,
    reason = "counts of samples and milliseconds, far under 2^52"
)]
fn as_f64(count: u64) -> f64 {
    count as f64
}

/// Which row a note is added to.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RowKey {
    pub layout: Arc<BundleRef>,
    /// The UTC day, in days since 1970.
    pub day: i32,
    pub medium: SignalMedium,
    pub cell: (i32, i32),
}

/// What was gathered for one row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tally {
    pub signal: [u32; SIGNAL_STEPS],
    pub quality: [u32; QUALITY_STEPS],
    pub samples: u32,
    pub drops: u32,
    pub drop_ms: i64,
    pub first_ms: i64,
    pub last_ms: i64,
}

impl Tally {
    const fn since(wall_ms: i64) -> Self {
        Self {
            signal: [0; SIGNAL_STEPS],
            quality: [0; QUALITY_STEPS],
            samples: 0,
            drops: 0,
            drop_ms: 0,
            first_ms: wall_ms,
            last_ms: wall_ms,
        }
    }

    fn add(&mut self, note: &SignalNote) {
        self.first_ms = self.first_ms.min(note.wall_ms);
        self.last_ms = self.last_ms.max(note.wall_ms);
        match note.said {
            SignalSaid::Heard {
                signal_dbm,
                quality_db,
            } => {
                self.samples += 1;
                if let Some(dbm) = signal_dbm {
                    self.signal[step_of(dbm, SIGNAL_FROM_DBM, SIGNAL_STEPS)] += 1;
                }
                if let Some(db) = quality_db {
                    self.quality[step_of(db, QUALITY_FROM_DB, QUALITY_STEPS)] += 1;
                }
            }
            SignalSaid::Dropped { ms } => {
                self.drops += 1;
                self.drop_ms = self.drop_ms.saturating_add(ms.max(0));
            }
        }
    }
}

/// The notes since the last write, added up by row.
#[derive(Debug)]
pub struct Gathered {
    cell_mm: i32,
    rows: HashMap<RowKey, Tally>,
    /// The last sample taken of each robot, with when, Unix ms.
    last: HashMap<Uuid, (RowKey, i64)>,
    /// Notes with no room or no place, since the last [`Self::take_lost`].
    lost: u64,
}

impl Gathered {
    /// None yet, by cells of side `cell_mm`.
    #[must_use]
    pub fn new(cell_mm: i32) -> Self {
        Self {
            cell_mm,
            rows: HashMap::new(),
            last: HashMap::new(),
            lost: 0,
        }
    }

    /// Adds `note`. A report is a sample of its own when the robot changed its
    /// cell or medium, or a second passed since its last.
    pub fn add(&mut self, note: &SignalNote) {
        let Some(cell) = cell_of(note.at, self.cell_mm) else {
            self.lost += 1;
            return;
        };
        let key = RowKey {
            layout: Arc::clone(&note.layout),
            day: day_of(note.wall_ms),
            medium: note.medium,
            cell,
        };
        if matches!(note.said, SignalSaid::Heard { .. }) {
            if let Some((last, wall_ms)) = self.last.get(&note.robot_id)
                && *last == key
                && wall_ms.abs_diff(note.wall_ms) < SAMPLE_EVERY_MS
            {
                return;
            }
            self.last.insert(note.robot_id, (key.clone(), note.wall_ms));
        }
        if self.rows.len() >= GATHERED_LIMIT && !self.rows.contains_key(&key) {
            self.lost += 1;
            return;
        }
        self.rows
            .entry(key)
            .or_insert_with(|| Tally::since(note.wall_ms))
            .add(note);
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Takes what was gathered, leaving none.
    pub fn take(&mut self) -> HashMap<RowKey, Tally> {
        std::mem::take(&mut self.rows)
    }

    /// Takes how many notes were not gathered since the last call.
    pub fn take_lost(&mut self) -> u64 {
        std::mem::take(&mut self.lost)
    }
}

/// What the days asked for hold of one cell and medium.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellSum {
    pub medium: SignalMedium,
    pub cell: (i32, i32),
    pub signal: Vec<u64>,
    pub quality: Vec<u64>,
    pub samples: u64,
    pub drops: u64,
    pub drop_ms: u64,
    pub first_ms: i64,
    pub last_ms: i64,
}

/// How good the wireless is in a cell, worst first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SignalGrade {
    /// The reports break off here, or the signal is too weak for a link to hold.
    Dead,
    /// Clearly under the weak threshold.
    Bad,
    /// Under the weak threshold.
    Weak,
    /// Robots were here, and none said how strong the signal was. Not a weak
    /// cell: nothing is known.
    Unknown,
    /// At the weak threshold or over it.
    Good,
}

/// A cell with its grade.
#[derive(Debug, Clone, PartialEq)]
pub struct GradedCell {
    pub sum: CellSum,
    pub grade: SignalGrade,
    /// Half the samples lie under it, dBm.
    pub median_dbm: Option<f64>,
    /// A tenth of the samples lies under it, dBm: what the cell is graded by.
    pub low_dbm: Option<f64>,
    /// Half the samples lie under it, dB.
    pub median_quality_db: Option<f64>,
}

/// `sum` graded by the site's weak thresholds.
///
/// By the low tenth of the signal rather than its middle: a robot loses its link
/// at the worst moments of a place, not at its usual ones.
#[must_use]
pub fn graded(sum: CellSum, notes: &LinkNotes) -> GradedCell {
    let low_dbm = value_at(&sum.signal, SIGNAL_FROM_DBM, LOW_SHARE);
    let lost_ms = as_f64(sum.drop_ms);
    let heard_ms = as_f64(sum.samples) * 1_000.0;
    let drops_out = sum.drops >= DEAD_DROPS && lost_ms >= DEAD_DROP_SHARE * (lost_ms + heard_ms);
    let graded_by = low_dbm.zip(sum.medium.weak_dbm(notes).map(f64::from));
    let grade = match graded_by {
        _ if drops_out => SignalGrade::Dead,
        None => SignalGrade::Unknown,
        Some((low, weak)) if low < weak - DEAD_BELOW_DB => SignalGrade::Dead,
        Some((low, weak)) if low < weak - BAD_BELOW_DB => SignalGrade::Bad,
        Some((low, weak)) if low < weak => SignalGrade::Weak,
        Some(_) => SignalGrade::Good,
    };
    GradedCell {
        grade,
        median_dbm: value_at(&sum.signal, SIGNAL_FROM_DBM, 0.5),
        low_dbm,
        median_quality_db: value_at(&sum.quality, QUALITY_FROM_DB, 0.5),
        sum,
    }
}

/// Dead cells of one medium that touch, a corner counting.
#[derive(Debug, Clone, PartialEq)]
pub struct Zone {
    pub medium: SignalMedium,
    /// In order.
    pub cells: Vec<(i32, i32)>,
    pub drops: u64,
    pub drop_ms: u64,
    /// The weakest [`GradedCell::low_dbm`] of its cells.
    pub low_dbm: Option<f64>,
}

/// The dead cells among `cells` joined into zones, the one with the most drops
/// first, then the largest.
#[must_use]
pub fn zones(cells: &[GradedCell]) -> Vec<Zone> {
    let mut dead: BTreeMap<(SignalMedium, (i32, i32)), &GradedCell> = cells
        .iter()
        .filter(|cell| cell.grade == SignalGrade::Dead)
        .map(|cell| ((cell.sum.medium, cell.sum.cell), cell))
        .collect();
    let mut zones = Vec::new();
    while let Some(((medium, first), cell)) = dead.pop_first() {
        let mut zone = Zone {
            medium,
            cells: Vec::new(),
            drops: 0,
            drop_ms: 0,
            low_dbm: None,
        };
        let mut reached = vec![(first, cell)];
        while let Some((at, cell)) = reached.pop() {
            zone.cells.push(at);
            zone.drops += cell.sum.drops;
            zone.drop_ms += cell.sum.drop_ms;
            zone.low_dbm = match (zone.low_dbm, cell.low_dbm) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
            for dx in -1..=1 {
                for dy in -1..=1 {
                    let next = (at.0 + dx, at.1 + dy);
                    if let Some(cell) = dead.remove(&(medium, next)) {
                        reached.push((next, cell));
                    }
                }
            }
        }
        zone.cells.sort_unstable();
        zones.push(zone);
    }
    zones.sort_by_key(|zone| std::cmp::Reverse((zone.drops, zone.cells.len())));
    zones
}

/// Where a zone lies, map metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ZoneShape {
    /// The middle of its cells.
    pub center: (f64, f64),
    /// The corners of the box around it.
    pub min: (f64, f64),
    pub max: (f64, f64),
    pub area_m2: f64,
}

impl ZoneShape {
    /// The shape of `zone`, joined from cells of side `cell_mm`.
    #[must_use]
    pub fn of(zone: &Zone, cell_mm: i32) -> Self {
        let side = f64::from(cell_mm) / 1_000.0;
        let cells = as_f64(zone.cells.len() as u64).max(1.0);
        let along = |axis: fn(&(i32, i32)) -> i32| {
            let of = zone.cells.iter().map(|cell| f64::from(axis(cell)));
            let sum: f64 = of.clone().sum();
            let low = of.clone().fold(f64::INFINITY, f64::min);
            let high = of.fold(f64::NEG_INFINITY, f64::max);
            ((sum / cells + 0.5) * side, low * side, (high + 1.0) * side)
        };
        let (x, y) = (along(|cell| cell.0), along(|cell| cell.1));
        Self {
            center: (x.0, y.0),
            min: (x.1, y.1),
            max: (x.2, y.2),
            area_m2: cells * side * side,
        }
    }
}

/// The zones seen so far on the layout the fleet runs on, to tell which are new.
#[derive(Debug, Default)]
pub struct SeenZones {
    layout: Option<Arc<BundleRef>>,
    cells: HashSet<(SignalMedium, (i32, i32))>,
}

impl SeenZones {
    /// Whether the zones there were on `layout` are known.
    #[must_use]
    pub fn knows(&self, layout: &BundleRef) -> bool {
        self.layout.as_deref() == Some(layout)
    }

    /// The fleet runs on `layout`, which has `zones` already.
    pub fn start(&mut self, layout: Arc<BundleRef>, zones: &[Zone]) {
        self.layout = Some(layout);
        self.cells.clear();
        self.note(zones);
    }

    /// Notes `zones`, and returns those that hold no cell seen dead before: one
    /// that grew, or came back, is not new.
    pub fn note(&mut self, zones: &[Zone]) -> Vec<Zone> {
        let new: Vec<Zone> = zones
            .iter()
            .filter(|zone| {
                let mut cells = zone.cells.iter();
                !cells.any(|cell| self.cells.contains(&(zone.medium, *cell)))
            })
            .cloned()
            .collect();
        for zone in zones {
            let cells = zone.cells.iter().map(|cell| (zone.medium, *cell));
            self.cells.extend(cells);
        }
        new
    }
}
