//! How what the robot carries limits the way it drives.
//!
//! The motion kernel ([`probe_motion::drive_limits`]) turns the robot model's limits
//! and the payloads aboard into one limit per axis, each naming its source. This
//! module tells the kernel what is aboard, holds the limits the robot drives by now
//! and turns them into a [`MotionEnvelope`]. Limits narrow at once and widen only
//! while the robot stands: a load that seems to vanish on the way has fallen off or
//! a sensor has failed, and is no reason to speed up.
//!
//! Crossing a vibration band, the robot may go past the limits its payloads
//! declare, up to the band's acceleration, but never past those the same robot
//! has whatever it carries: its hardware, the site's tuning and its gross mass.
//! See ADR-099.

use std::sync::Arc;

pub use probe_fleet_interface::DriveLimitsReport;
use probe_fleet_interface::types::{AboardPayload, LoadAboard};
use probe_motion::drive_limits::{
    Axes, Axis, Carried, DriveLimits, DriveLimitsError, Limit, LoadLimits, RobotModelLimits,
    Source, VibrationBand, drive_limits, merge_bands,
};

use crate::envelope::MotionEnvelope;
use crate::types::Load;

/// What the robot carries, as the kernel takes it, from its `load` judgement and
/// what the fleet said was `aboard` as its task started. `candidates` are every
/// payload the robot may carry, by the names the fleet uses.
///
/// Where the evidence parts, the robot takes it that it carries. A load the fleet
/// names is carried whatever the sensor reads, since a sensor stuck at empty would
/// otherwise let a laden robot drive as an empty one; one it cannot name, or names
/// by a payload the robot was not told of, is the strictest of any the robot may
/// carry. So it is while the fleet does not know of some slot, whatever it names in
/// the others and the sensor reads. The fleet's empty stands where the sensor does
/// not read a load. With the fleet saying nothing, a load the sensor reads or cannot
/// tell is the strictest, and only an empty reading is empty.
#[must_use]
pub fn carried(load: Load, aboard: &LoadAboard, candidates: &[LoadLimits]) -> Carried {
    let strictest = || Carried::Unidentified(candidates.to_vec());
    match (aboard, load) {
        (LoadAboard::Laden(names), _) => {
            named(names, candidates).map_or_else(strictest, Carried::Loads)
        }
        (LoadAboard::Empty, Load::Absent | Load::Unknown) | (LoadAboard::Unknown, Load::Absent) => {
            Carried::Empty
        }
        (LoadAboard::PartlyKnown(_), _)
        | (LoadAboard::Empty | LoadAboard::Unknown, Load::Present | Load::Unknown) => strictest(),
    }
}

/// The payloads of `candidates` that `aboard` names, one for each; `None` with
/// nothing listed, one not named, or a name none of them has.
fn named(aboard: &[AboardPayload], candidates: &[LoadLimits]) -> Option<Vec<LoadLimits>> {
    if aboard.is_empty() {
        return None;
    }
    aboard
        .iter()
        .map(|p| {
            let name = p.payload.as_ref()?;
            candidates.iter().find(|c| &c.payload == name).cloned()
        })
        .collect()
}

/// The kernel's limits for what a robot carries, with its ceiling: the limits the
/// same robot has were no payload to declare a number, its gross mass still
/// counted. A vibration band's crossing may rise above `limits` to the ceiling.
#[derive(Debug, Clone, PartialEq)]
pub struct CarriedLimits {
    pub limits: DriveLimits,
    pub ceiling: DriveLimits,
}

/// The limits `robot` drives by carrying `carried`, and its ceiling.
///
/// # Errors
/// The kernel's, on the first declared value that is not a limit, mass or band.
pub fn carried_limits(
    robot: &RobotModelLimits,
    carried: &Carried,
) -> Result<CarriedLimits, DriveLimitsError> {
    // Only the numbers a person declared go: a load's size, centre of gravity and
    // its tags' friction stay, as tipping and sliding are worked out from them
    // and bound the crossing too.
    let undeclared = |loads: &[LoadLimits]| -> Vec<LoadLimits> {
        loads
            .iter()
            .map(|load| {
                let mut bare = load.clone();
                bare.pair.limits = Axes::default();
                bare.pinned.limits = Axes::default();
                for tag in &mut bare.tags {
                    tag.declared.limits = Axes::default();
                }
                bare
            })
            .collect()
    };
    let bare = match carried {
        Carried::Empty => Carried::Empty,
        Carried::Loads(loads) => Carried::Loads(undeclared(loads)),
        Carried::Unidentified(candidates) => Carried::Unidentified(undeclared(candidates)),
    };
    Ok(CarriedLimits {
        limits: drive_limits(robot, carried)?,
        ceiling: drive_limits(robot, &bare)?,
    })
}

/// Works out the limits a robot drives by from its hardware, the drive settings
/// its fleet set and what it carries, anew only when one of them changes.
///
/// It runs beside the control loop, which cannot allocate: the loop takes what
/// this works out whole. The settings say every payload the robot may carry; what
/// it carries is told by its load sensor and what the fleet said was aboard as
/// the robot's task started ([`carried`]).
#[derive(Debug, Clone)]
pub struct DriveComposer {
    hardware: Axes<Option<f64>>,
    settings: Option<Box<probe_fleet_interface::DriveSettings>>,
    /// What the fleet said was aboard as the robot's task started, until the
    /// robot moves a payload itself or takes its next task.
    aboard: LoadAboard,
    /// The load the limits last worked out were for, and whether a slot held one the
    /// fleet did not say; `None` = none worked out for the settings and the word aboard
    /// held.
    load: Option<(Load, bool)>,
    /// Settings were ever taken: before them nothing is worked out, and the robot
    /// drives by its own limits alone.
    set: bool,
}

impl DriveComposer {
    /// A composer for a robot whose hardware can do `hardware`, holding no
    /// settings yet.
    #[must_use]
    pub const fn new(hardware: Axes<Option<f64>>) -> Self {
        Self {
            hardware,
            settings: None,
            aboard: LoadAboard::Unknown,
            load: None,
            set: false,
        }
    }

    /// What the robot's hardware can do at all, which every limit worked out stays
    /// within.
    #[must_use]
    pub const fn hardware(&self) -> &Axes<Option<f64>> {
        &self.hardware
    }

    /// Takes what the fleet says is aboard as a task starts, or
    /// [`LoadAboard::Unknown`] once the robot picks or drops a payload itself: from
    /// then until its next task, the fleet's word no longer says what it carries.
    pub fn set_aboard(&mut self, aboard: LoadAboard) {
        if self.aboard != aboard {
            self.aboard = aboard;
            self.load = None;
        }
    }

    /// What the fleet last said is aboard, or [`LoadAboard::Unknown`] once the
    /// robot moved a payload itself. See [`Self::set_aboard`].
    #[must_use]
    pub fn aboard(&self) -> &LoadAboard {
        &self.aboard
    }

    /// Takes the drive settings the fleet set, `None` when it set none. Settings
    /// it already holds change nothing, and so does none before any: settings
    /// withdrawn leave the robot its own limits, worked out once more.
    pub fn set_settings(&mut self, settings: Option<&probe_fleet_interface::DriveSettings>) {
        if self.settings.as_deref() == settings {
            return;
        }
        self.settings = settings.map(|s| Box::new(s.clone()));
        self.set = true;
        self.load = None;
    }

    /// How hard the robot slows carrying nothing, m/s²: the hardest it slows to
    /// stand, under the settings it holds or by its hardware before any, as a
    /// payload only ever lowers it. `None` where nothing bounds it, or for
    /// settings the kernel refuses.
    #[must_use]
    pub fn empty_decel(&self) -> Option<f64> {
        let empty = probe_fleet_interface::DriveSettings::default();
        let settings = self.settings.as_deref().unwrap_or(&empty);
        let limits = drive_limits(&settings.robot_model(self.hardware), &Carried::Empty).ok()?;
        limits
            .axes
            .get(Axis::Decel)
            .as_ref()
            .map(|limit| limit.value)
    }

    /// The limits for the robot whose load sensor judges `load`, when they may
    /// differ from those last worked out; `None` when nothing changed or no
    /// settings were ever set.
    ///
    /// # Errors
    /// The kernel's, on settings it refuses; the link checks them before it takes
    /// them.
    pub fn compose(&mut self, load: Load) -> Option<Result<CarriedLimits, DriveLimitsError>> {
        self.compose_with(load, false)
    }

    /// [`compose`](Self::compose) for a robot of several slots, `untold` when the sensor of
    /// one reads a payload where the fleet says there is none. What that payload is nobody
    /// has said, whatever is known of the others: the strictest it may carry holds.
    ///
    /// # Errors
    /// As [`compose`](Self::compose).
    pub fn compose_with(
        &mut self,
        load: Load,
        untold: bool,
    ) -> Option<Result<CarriedLimits, DriveLimitsError>> {
        if !self.set || self.load == Some((load, untold)) {
            return None;
        }
        self.load = Some((load, untold));
        let empty = probe_fleet_interface::DriveSettings::default();
        let settings = self.settings.as_deref().unwrap_or(&empty);
        let robot = settings.robot_model(self.hardware);
        let carried = if untold {
            Carried::Unidentified(settings.loads.clone())
        } else {
            carried(load, &self.aboard, &settings.loads)
        };
        Some(carried_limits(&robot, &carried))
    }
}

/// The envelope `limits` make: each axis's value, an open axis infinite; a
/// payload's angular limit holds the turn both ways. Lateral jerk has no field
/// of its own: [`turn_cap`] turns it into one at the speed driven.
#[must_use]
pub fn envelope(limits: &DriveLimits) -> MotionEnvelope {
    let value = |axis: Axis| {
        limits
            .axes
            .get(axis)
            .as_ref()
            .map_or(f64::INFINITY, |limit| limit.value)
    };
    MotionEnvelope {
        max_linear_accel: value(Axis::Accel),
        max_angular_accel: value(Axis::AngularAccel),
        max_angular_decel: value(Axis::AngularAccel),
        max_lateral_accel: value(Axis::LateralAccel),
        max_speed: value(Axis::Speed),
        max_decel: value(Axis::Decel),
        max_jerk: value(Axis::Jerk),
        ..MotionEnvelope::UNRESTRICTED
    }
}

/// The cap on the turn's change, rad/s², that keeps a bend's lateral jerk within
/// `lateral_jerk` (m/s³) at `speed` (m/s). The lateral acceleration `v·ω` changes
/// by `v·α` where the curvature steps at a steady speed, and by `2·v·α` along a
/// bend the robot speeds up or slows down on, its turn `α = k·v̇` changing with
/// the speed: `α ≤ j / 2v` holds both. Standing, none. See ADR-099.
#[must_use]
pub fn turn_cap(lateral_jerk: f64, speed: f64) -> f64 {
    if speed > 0.0 {
        lateral_jerk / (2.0 * speed)
    } else {
        f64::INFINITY
    }
}

/// What a robot drives by in a tick beside its payload limits, for the report it
/// sends its fleet. See ADR-099.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DriveOverlay {
    /// How hard the battery takes braking back into it, m/s²; infinite where it
    /// takes any.
    pub regen_mps2: f64,
    /// The speed the confirmed field set holds the robot to while it slows as it
    /// may, after the pack's derate it drives by, m/s; infinite without field sets
    /// and while the robot stands with nowhere to go.
    pub field_speed_mps: f64,
    /// The top speed the pack's derate and the speed limit of the battery's own
    /// raised alarms ([`BATTERY_ALARMS`](crate::alarm::BATTERY_ALARMS)) leave the
    /// robot, m/s; infinite where they hold it no lower. A fleet plans a trip's
    /// time, and the charge it arrives with, by it.
    pub battery_speed_mps: f64,
    /// The top speed the pack's derate and the speed limit of every raised alarm
    /// leave the robot, m/s; infinite where they hold it no lower. Below the
    /// battery's speed only while an alarm other than the battery's slows the
    /// robot more, and reported as that alarm grade's only then.
    pub alarm_speed_mps: f64,
    /// The fleet's flow cap the robot holds, m/s; infinite without one.
    pub fleet_speed_mps: f64,
}

impl DriveOverlay {
    /// Nothing beside the payload limits.
    pub const OPEN: Self = Self {
        regen_mps2: f64::INFINITY,
        field_speed_mps: f64::INFINITY,
        battery_speed_mps: f64::INFINITY,
        alarm_speed_mps: f64::INFINITY,
        fleet_speed_mps: f64::INFINITY,
    };

    /// `report` with what this holds lower in place: the battery on the
    /// deceleration and the speed, the field sets on the speed, whose
    /// deceleration axis says what lowered it, the other alarms' grade on the
    /// speed, and the fleet's flow cap on the speed. `None` where nothing limits
    /// any axis.
    ///
    /// A source takes an axis only where it is strictly lower, so a speed the
    /// battery's alarms and the robot's alarms set alike stays the battery's, and
    /// one the field sets hold the robot to alike stays the lasting one a fleet
    /// plans a trip by. The fleet's cap comes last: a speed the robot holds to
    /// anyway is not one the fleet's traffic set.
    #[must_use]
    pub fn onto(self, report: Option<&DriveLimitsReport>) -> Option<DriveLimitsReport> {
        use probe_fleet_interface::{LimitSource, ReportedLimit};

        let mut out = report.cloned().unwrap_or_default();
        let mut lower = |axis: Axis, value: f64, source: LimitSource| {
            let slot = out.axes.get_mut(axis);
            if value.is_finite() && slot.as_ref().is_none_or(|held| value < held.value) {
                *slot = Some(ReportedLimit { value, source });
            }
        };
        lower(Axis::Decel, self.regen_mps2, LimitSource::Battery);
        lower(Axis::Speed, self.battery_speed_mps, LimitSource::Battery);
        lower(Axis::Speed, self.alarm_speed_mps, LimitSource::AlarmGrade);
        lower(Axis::Speed, self.field_speed_mps, LimitSource::SlowingHeld);
        lower(Axis::Speed, self.fleet_speed_mps, LimitSource::FleetTraffic);
        let any = Axis::ALL.iter().any(|&axis| out.axes.get(axis).is_some());
        (report.is_some() || any).then_some(out)
    }
}

/// The payload limits the robot drives by, and those waiting for it to stand.
///
/// Standing, the robot swaps in the limits that waited for it within a control
/// tick, which may not free memory: the limits swapped out are kept in `spent`
/// until the next [`PayloadLimits::set`], which allocates anyway, frees them.
///
/// Each limits held comes with the report of it the robot sends its fleet, made
/// where the limits are set: a control tick that swaps them in hands its report
/// on by a reference count, and allocates nothing.
#[derive(Debug, Clone, Default)]
pub struct PayloadLimits {
    applied: Option<CarriedLimits>,
    waiting: Option<CarriedLimits>,
    spent: Option<CarriedLimits>,
    applied_report: Option<Arc<DriveLimitsReport>>,
    waiting_report: Option<Arc<DriveLimitsReport>>,
    spent_report: Option<Arc<DriveLimitsReport>>,
    /// Counts each change of the limits applied; see [`Self::generation`].
    generation: u64,
}

impl PayloadLimits {
    /// Takes `limits`, the kernel's for what the robot carries now. Standing, the
    /// robot takes them whole. Moving, it takes each axis that narrows and each
    /// band it has not got, and keeps the rest until it stands; the ceiling alike.
    pub fn set(&mut self, limits: CarriedLimits, standing: bool) {
        let report = |limits: &CarriedLimits| Arc::new(DriveLimitsReport::from(&limits.limits));
        self.spent = None;
        self.spent_report = None;
        match &self.applied {
            Some(applied) if !standing => {
                let narrowed = CarriedLimits {
                    limits: narrowed(&applied.limits, &limits.limits),
                    ceiling: narrowed(&applied.ceiling, &limits.ceiling),
                };
                self.waiting = (narrowed != limits).then_some(limits);
                self.applied_report = Some(report(&narrowed));
                self.waiting_report = self.waiting.as_ref().map(report);
                self.applied = Some(narrowed);
            }
            _ => {
                self.applied_report = Some(report(&limits));
                self.waiting_report = None;
                self.applied = Some(limits);
                self.waiting = None;
            }
        }
        self.generation = self.generation.wrapping_add(1);
    }

    /// The robot stands: limits that waited for it apply. Frees nothing.
    pub fn stand(&mut self) {
        if let Some(waiting) = self.waiting.take() {
            self.spent = self.applied.replace(waiting);
            self.spent_report =
                std::mem::replace(&mut self.applied_report, self.waiting_report.take());
            self.generation = self.generation.wrapping_add(1);
        }
    }

    /// The report of the limits applied the robot sends its fleet, each axis with
    /// its source as the kernel names it; `None` before any were set.
    #[must_use]
    pub fn report(&self) -> Option<&Arc<DriveLimitsReport>> {
        self.applied_report.as_ref()
    }

    /// A count that changes each time the limits applied do, and only then: a
    /// reader that saw this one has seen [`Self::report`]'s.
    #[must_use]
    pub const fn generation(&self) -> u64 {
        self.generation
    }

    /// The limits the robot drives by now, each axis with its source; `None` before
    /// any were set.
    #[must_use]
    pub fn applied(&self) -> Option<&DriveLimits> {
        self.applied.as_ref().map(|applied| &applied.limits)
    }

    /// The vibration bands of what the robot carries, low to high and apart; none
    /// before any limits were set.
    #[must_use]
    pub fn bands(&self) -> &[VibrationBand] {
        self.applied().map_or(&[], |applied| &applied.bands)
    }

    /// The most vibration bands [`Self::bands`] gives until other limits are set: those
    /// applied, or those that wait for the robot to stand.
    #[must_use]
    pub fn most_bands(&self) -> usize {
        [&self.applied, &self.waiting]
            .into_iter()
            .flatten()
            .map(|carried| carried.limits.bands.len())
            .max()
            .unwrap_or(0)
    }

    /// The jerk along the way applied, m/s³; infinite without one.
    #[must_use]
    pub fn jerk(&self) -> f64 {
        self.applied()
            .and_then(|applied| applied.axes.jerk_mps3.as_ref())
            .map_or(f64::INFINITY, |limit| limit.value)
    }

    /// The lateral jerk applied, m/s³; infinite without one.
    #[must_use]
    pub fn lateral_jerk(&self) -> f64 {
        self.applied()
            .and_then(|applied| applied.axes.lateral_jerk_mps3.as_ref())
            .map_or(f64::INFINITY, |limit| limit.value)
    }

    /// The lateral acceleration applied, m/s², where a load sets it: calculated
    /// from it, or a number declared for it, tagged on it or paired with the
    /// robot model. Infinite where the model's own number sets it (its hardware,
    /// the site's tuning or its gross mass) or none does.
    ///
    /// A load's limit is held with room to steer back by; the model's own is the
    /// number the robot drives its curves at, and is driven at as it was before
    /// it carried anything. The kernel names the model where a load's number ties
    /// with it.
    #[must_use]
    pub fn load_lateral_accel(&self) -> f64 {
        self.applied()
            .and_then(|applied| applied.axes.lateral_accel_mps2.as_ref())
            .filter(|limit| {
                !matches!(
                    limit.source,
                    Source::Hardware | Source::SiteTuning | Source::GrossMass
                )
            })
            .map_or(f64::INFINITY, |limit| limit.value)
    }

    /// The cap the lateral jerk applied puts on how fast a turn changes at `speed`
    /// (m/s), rad/s² ([`turn_cap`]): the heading's, and the velocity's of a robot
    /// that slides round a bend. Infinite without one.
    #[must_use]
    pub fn turn_cap(&self, speed: f64) -> f64 {
        turn_cap(self.lateral_jerk(), speed)
    }

    /// The envelope the limits applied make at `speed` (m/s), the lateral jerk
    /// turned into a cap on the turn's change there; open before any were set.
    #[must_use]
    pub fn envelope(&self, speed: f64) -> MotionEnvelope {
        let Some(applied) = self.applied() else {
            return MotionEnvelope::UNRESTRICTED;
        };
        let mut envelope = envelope(applied);
        let turn = self.turn_cap(speed);
        envelope.max_angular_accel = envelope.max_angular_accel.min(turn);
        envelope.max_angular_decel = envelope.max_angular_decel.min(turn);
        envelope
    }

    /// [`Self::envelope`] while the robot crosses a band at `min_accel` (m/s²):
    /// speeding up and slowing down each rise to `min_accel` where the payloads
    /// hold them lower, short of the ceiling, and the jerk to the ceiling's, so
    /// the rate builds up at once. Speed stays: the robot crosses toward a target
    /// it may drive at.
    #[must_use]
    pub fn crossing_envelope(&self, speed: f64, min_accel: f64) -> MotionEnvelope {
        let mut envelope = self.envelope(speed);
        let Some(applied) = &self.applied else {
            return envelope;
        };
        let ceiling = self::envelope(&applied.ceiling);
        let rise = |held: f64, ceiling: f64| held.max(min_accel.min(ceiling));
        envelope.max_linear_accel = rise(envelope.max_linear_accel, ceiling.max_linear_accel);
        envelope.max_decel = rise(envelope.max_decel, ceiling.max_decel);
        envelope.max_jerk = envelope.max_jerk.max(ceiling.max_jerk);
        envelope
    }
}

/// `applied` narrowed by `new` axis by axis, its bands joined with `new`'s. The
/// load mass stays the one last taken whole, until the robot stands.
fn narrowed(applied: &DriveLimits, new: &DriveLimits) -> DriveLimits {
    let axes = Axes::from_fn(|axis| {
        let lower = |a: &Limit, b: &Limit| {
            if b.value < a.value {
                b.clone()
            } else {
                a.clone()
            }
        };
        match (applied.axes.get(axis), new.axes.get(axis)) {
            (Some(a), Some(b)) => Some(lower(a, b)),
            (Some(a), None) => Some(a.clone()),
            (None, b) => b.clone(),
        }
    });
    // Joined as the kernel joins them standing: a crossing assumes bands apart.
    let bands = merge_bands(applied.bands.iter().chain(&new.bands).copied().collect());
    DriveLimits {
        axes,
        bands,
        load_mass: applied.load_mass,
    }
}

#[cfg(test)]
mod tests {
    use probe_motion::drive_limits::{LoadMass, Source};

    use super::*;

    fn limits_for(loads: Vec<LoadLimits>) -> CarriedLimits {
        let carried = if loads.is_empty() {
            Carried::Empty
        } else {
            Carried::Loads(loads)
        };
        carried_limits(&robot(), &carried).unwrap()
    }

    fn robot() -> RobotModelLimits {
        RobotModelLimits {
            hardware: Axes::from_fn(|axis| match axis {
                Axis::Speed => Some(1.5),
                Axis::Accel => Some(0.8),
                Axis::Decel => Some(1.2),
                _ => None,
            }),
            ..RobotModelLimits::default()
        }
    }

    fn payload(name: &str, speed: f64) -> LoadLimits {
        let mut load = LoadLimits {
            payload: name.into(),
            weight_kg: Some(0.0),
            ..LoadLimits::default()
        };
        load.pinned.limits.speed_mps = Some(speed);
        load
    }

    fn speed(limits: &PayloadLimits) -> (f64, Source) {
        let limit = limits.applied().unwrap().axes.speed_mps.clone().unwrap();
        (limit.value, limit.source)
    }

    /// Not knowing whether it carries anything, or told so by one source and not the
    /// other, the robot takes it that it does: what the fleet names, or else the
    /// strictest it may carry. The fleet's empty stands unless the sensor reads a
    /// load; a name the robot was not told of is no name. With any slot unknown it is the
    /// strictest, whatever is known of the others.
    #[test]
    fn a_load_the_robot_cannot_tell_is_carried() {
        let tote = payload("tote", 1.0);
        let candidates = [tote.clone(), payload("glass", 0.4)];
        let strictest = Carried::Unidentified(candidates.to_vec());
        let laden = |names: &[&str]| {
            LoadAboard::Laden(names.iter().map(|&n| AboardPayload::named(n)).collect())
        };
        let partly = |names: &[&str]| {
            let known = names.iter().map(|&n| AboardPayload::named(n)).collect();
            LoadAboard::of_slots(known, vec!["A2".to_owned()])
        };
        let two_totes = Carried::Loads(vec![tote.clone(), tote.clone()]);
        let one_tote = Carried::Loads(vec![tote]);
        let cases = [
            (Load::Absent, laden(&["tote"]), one_tote.clone()),
            (Load::Present, laden(&["tote"]), one_tote.clone()),
            (Load::Unknown, laden(&["tote"]), one_tote),
            (Load::Unknown, laden(&["tote", "tote"]), two_totes),
            (Load::Absent, laden(&[]), strictest.clone()),
            (Load::Unknown, laden(&["tote", "crate"]), strictest.clone()),
            (Load::Absent, LoadAboard::Empty, Carried::Empty),
            (Load::Unknown, LoadAboard::Empty, Carried::Empty),
            (Load::Present, LoadAboard::Empty, strictest.clone()),
            (Load::Absent, LoadAboard::Unknown, Carried::Empty),
            (Load::Present, LoadAboard::Unknown, strictest.clone()),
            (Load::Unknown, LoadAboard::Unknown, strictest.clone()),
            (Load::Absent, partly(&["tote"]), strictest.clone()),
            (Load::Present, partly(&["tote"]), strictest.clone()),
            (Load::Absent, partly(&[]), strictest.clone()),
            (Load::Unknown, partly(&[]), strictest),
        ];
        for (load, aboard, expected) in cases {
            assert_eq!(
                carried(load, &aboard, &candidates),
                expected,
                "{load:?} {aboard:?}"
            );
        }
    }

    /// The fleet's flow cap names the speed only where it holds the robot lower
    /// than anything else does: a speed the robot holds to anyway stays its own.
    #[test]
    fn the_fleet_cap_names_the_speed_only_where_it_is_lowest() {
        use probe_fleet_interface::LimitSource;

        let speed = |overlay: DriveOverlay| {
            let out = overlay.onto(None).unwrap();
            let limit = out.axes.get(Axis::Speed).clone().unwrap();
            (limit.value, limit.source)
        };
        let alarm = DriveOverlay {
            alarm_speed_mps: 0.5,
            ..DriveOverlay::OPEN
        };
        for (cap, expected) in [
            (0.3, (0.3, LimitSource::FleetTraffic)),
            (0.0, (0.0, LimitSource::FleetTraffic)),
            (0.5, (0.5, LimitSource::AlarmGrade)),
            (0.8, (0.5, LimitSource::AlarmGrade)),
        ] {
            let overlay = DriveOverlay {
                fleet_speed_mps: cap,
                ..alarm
            };
            assert_eq!(speed(overlay), expected, "a cap of {cap}");
        }
        assert_eq!(
            speed(DriveOverlay {
                fleet_speed_mps: 0.4,
                ..DriveOverlay::OPEN
            }),
            (0.4, LimitSource::FleetTraffic),
            "alone"
        );
    }

    /// The report names the battery on the deceleration and the field sets on the
    /// speed only where they hold the axis lower; with nothing to report, nothing.
    #[test]
    fn the_report_names_what_the_robot_drives_by_beside_its_payload() {
        use probe_fleet_interface::LimitSource;

        let report = DriveLimitsReport::from(&limits_for(vec![payload("glass", 0.4)]).limits);
        let axis = |r: &DriveLimitsReport, axis: Axis| {
            let limit = r.axes.get(axis).clone().unwrap();
            (limit.value, limit.source)
        };
        let glass = LimitSource::Pinned {
            payload: "glass".into(),
        };
        let (decel, by) = axis(&report, Axis::Decel);
        assert_eq!(DriveOverlay::OPEN.onto(Some(&report)), Some(report.clone()));
        assert_eq!(DriveOverlay::OPEN.onto(None), None);

        let held = DriveOverlay {
            regen_mps2: 0.2,
            field_speed_mps: 0.3,
            ..DriveOverlay::OPEN
        };
        let out = held.onto(Some(&report)).unwrap();
        assert_eq!(axis(&out, Axis::Decel), (0.2, LimitSource::Battery));
        assert_eq!(axis(&out, Axis::Speed), (0.3, LimitSource::SlowingHeld));
        let loose = DriveOverlay {
            regen_mps2: decel + 1.0,
            field_speed_mps: 0.5,
            battery_speed_mps: 0.6,
            alarm_speed_mps: 0.7,
            fleet_speed_mps: 0.8,
        };
        let out = loose.onto(Some(&report)).unwrap();
        assert_eq!(axis(&out, Axis::Decel), (decel, by));
        assert_eq!(axis(&out, Axis::Speed), (0.4, glass));
        let alone = held.onto(None).unwrap();
        assert_eq!(axis(&alone, Axis::Decel), (0.2, LimitSource::Battery));
        assert!(alone.axes.accel_mps2.is_none());
    }

    /// The battery's speed stands on the speed axis only where it is the lowest.
    #[test]
    fn the_battery_names_the_speed_where_it_holds_the_robot_slowest() {
        use probe_fleet_interface::LimitSource;

        let report = DriveLimitsReport::from(&limits_for(vec![payload("glass", 0.4)]).limits);
        let speed = |overlay: DriveOverlay, report: Option<&DriveLimitsReport>| {
            let out = overlay.onto(report).unwrap();
            let limit = out.axes.get(Axis::Speed).clone().unwrap();
            (limit.value, limit.source)
        };
        let derated = DriveOverlay {
            battery_speed_mps: 0.25,
            ..DriveOverlay::OPEN
        };
        assert_eq!(speed(derated, Some(&report)), (0.25, LimitSource::Battery));
        assert_eq!(
            speed(derated, None),
            (0.25, LimitSource::Battery),
            "with no payload"
        );
        let fields_lower = DriveOverlay {
            field_speed_mps: 0.2,
            ..derated
        };
        assert_eq!(
            speed(fields_lower, Some(&report)),
            (0.2, LimitSource::SlowingHeld)
        );
        let fields_alike = DriveOverlay {
            field_speed_mps: 0.25,
            ..derated
        };
        assert_eq!(
            speed(fields_alike, Some(&report)),
            (0.25, LimitSource::Battery),
            "a tie stays the lasting speed"
        );
        let fields_alike_alarm = DriveOverlay {
            field_speed_mps: 0.2,
            alarm_speed_mps: 0.2,
            ..derated
        };
        assert_eq!(
            speed(fields_alike_alarm, None),
            (0.2, LimitSource::AlarmGrade)
        );
    }

    /// Another alarm's grade names the speed only where it holds the robot lower
    /// than the battery does: the battery's own alarms leave both at one speed,
    /// which stays the battery's.
    #[test]
    fn an_alarm_grade_names_the_speed_only_below_the_battery() {
        use probe_fleet_interface::LimitSource;

        let speed = |overlay: DriveOverlay| {
            let out = overlay.onto(None).unwrap();
            let limit = out.axes.get(Axis::Speed).clone().unwrap();
            (limit.value, limit.source)
        };
        let battery_alone = DriveOverlay {
            battery_speed_mps: 0.25,
            alarm_speed_mps: 0.25,
            ..DriveOverlay::OPEN
        };
        assert_eq!(speed(battery_alone), (0.25, LimitSource::Battery));
        let link_lower = DriveOverlay {
            alarm_speed_mps: 0.2,
            ..battery_alone
        };
        assert_eq!(speed(link_lower), (0.2, LimitSource::AlarmGrade));
        let link_alone = DriveOverlay {
            alarm_speed_mps: 0.5,
            ..DriveOverlay::OPEN
        };
        assert_eq!(speed(link_alone), (0.5, LimitSource::AlarmGrade));
    }

    #[test]
    fn the_envelope_carries_each_axis_and_leaves_the_rest_open() {
        let mut load = payload("glass", 0.4);
        load.pinned.limits.decel_mps2 = Some(0.3);
        load.pinned.limits.jerk_mps3 = Some(2.0);
        let limits = drive_limits(&robot(), &Carried::Loads(vec![load])).unwrap();
        let e = envelope(&limits);
        assert!((e.max_speed - 0.4).abs() < 1e-12);
        assert!((e.max_decel - 0.3).abs() < 1e-12);
        assert!((e.max_jerk - 2.0).abs() < 1e-12);
        assert!((e.max_linear_accel - 0.8).abs() < 1e-12);
        assert!(e.max_regen_accel.is_infinite() && e.max_lateral_accel.is_infinite());
        assert!((e.velocity_factor - 1.0).abs() < 1e-12);
    }

    /// Picking up glass on the way narrows at once; setting it down on the way does
    /// not widen until the robot stands.
    #[test]
    fn limits_narrow_at_once_and_widen_only_standing() {
        let empty = limits_for(vec![]);
        let glass = limits_for(vec![payload("glass", 0.4)]);
        let mut limits = PayloadLimits::default();
        limits.set(empty.clone(), true);
        assert_eq!(speed(&limits), (1.5, Source::Hardware));

        limits.set(glass, false);
        assert_eq!(
            speed(&limits),
            (
                0.4,
                Source::Pinned {
                    payload: "glass".into()
                }
            )
        );

        limits.set(empty.clone(), false);
        assert!((speed(&limits).0 - 0.4).abs() < 1e-12, "held while moving");
        limits.stand();
        assert_eq!(speed(&limits), (1.5, Source::Hardware));
        assert_eq!(limits.applied(), Some(&empty.limits));
    }

    #[test]
    fn bands_join_while_moving() {
        let band = |low_mps, high_mps| VibrationBand {
            low_mps,
            high_mps,
            min_accel_mps2: 0.3,
        };
        let banded = |b: VibrationBand| {
            let mut load = payload("panel", 1.5);
            load.pinned.bands = vec![b];
            limits_for(vec![load])
        };
        let mut limits = PayloadLimits::default();
        limits.set(banded(band(0.6, 0.8)), true);
        limits.set(banded(band(0.2, 0.3)), false);
        assert_eq!(
            limits.applied().unwrap().bands,
            vec![band(0.2, 0.3), band(0.6, 0.8)]
        );
        limits.stand();
        assert_eq!(limits.bands(), [band(0.2, 0.3)]);

        // Overlapping, they are one band, crossed at the higher rate: the low end of
        // the one is no target inside the other.
        let mut limits = PayloadLimits::default();
        limits.set(banded(band(0.4, 0.6)), true);
        let mut steeper = band(0.5, 0.8);
        steeper.min_accel_mps2 = 0.5;
        limits.set(banded(steeper), false);
        let mut joined = band(0.4, 0.8);
        joined.min_accel_mps2 = 0.5;
        assert_eq!(limits.bands(), [joined]);
    }

    /// A load the robot cannot name with no payload declared for it still weighs
    /// the rating: the gross mass slows the robot as for any load it cannot tell.
    #[test]
    fn a_load_with_no_payload_declared_weighs_the_rating() {
        let rated = RobotModelLimits {
            body_mass_kg: Some(100.0),
            max_payload_kg: Some(100.0),
            ..robot()
        };
        for load in [Load::Present, Load::Unknown] {
            let carried = carried(load, &LoadAboard::Unknown, &[]);
            let got = carried_limits(&rated, &carried).unwrap();
            assert_eq!(
                got.limits.load_mass,
                LoadMass::AssumedRated(100.0),
                "{load:?}"
            );
            let accel = got.limits.axes.accel_mps2.unwrap();
            assert!((accel.value - 0.4).abs() < 1e-12, "{load:?} {accel:?}");
            assert_eq!(accel.source, Source::GrossMass);
        }
    }

    /// The ceiling keeps what the robot has whatever it carries, the gross mass
    /// among it, and leaves out every number a payload declares: a pair override
    /// as well, whose word on the gross mass goes with it.
    #[test]
    fn the_ceiling_is_the_robot_with_its_gross_mass_and_no_declared_number() {
        let robot = RobotModelLimits {
            body_mass_kg: Some(100.0),
            ..robot()
        };
        let mut glass = payload("glass", 0.4);
        glass.weight_kg = Some(100.0);
        glass.pair.limits.decel_mps2 = Some(0.9);
        glass.tags.push(probe_motion::drive_limits::Tag {
            name: "fragile".into(),
            declared: probe_motion::drive_limits::Declared {
                limits: Axes::from_fn(|axis| (axis == Axis::Accel).then_some(0.1)),
                bands: vec![],
            },
            friction: None,
        });
        let both = carried_limits(&robot, &Carried::Loads(vec![glass])).unwrap();
        let axis = |limits: &DriveLimits, axis: Axis| limits.axes.get(axis).clone().unwrap();

        assert!((axis(&both.limits, Axis::Speed).value - 0.4).abs() < 1e-12);
        assert!((axis(&both.limits, Axis::Accel).value - 0.1).abs() < 1e-12);
        assert!((axis(&both.limits, Axis::Decel).value - 0.9).abs() < 1e-12);
        assert_eq!(axis(&both.ceiling, Axis::Speed).source, Source::Hardware);
        for (a, half) in [(Axis::Accel, 0.4), (Axis::Decel, 0.6)] {
            let limit = axis(&both.ceiling, a);
            assert_eq!(limit.source, Source::GrossMass, "{a:?}");
            assert!((limit.value - half).abs() < 1e-12, "{a:?}");
        }
        assert_eq!(both.ceiling.load_mass, LoadMass::Known(100.0));
    }

    /// What tipping and sliding allow stays in the ceiling: a load's size, centre
    /// of gravity and its tags' friction are not numbers a person declared. Crossing
    /// a band, the robot rises above its payload's declared rate but not past the
    /// rate its load slides at.
    #[test]
    fn the_ceiling_keeps_what_tipping_and_sliding_allow() {
        let mut tray = payload("tray", 1.5);
        tray.pinned.limits.accel_mps2 = Some(0.2);
        tray.tags.push(probe_motion::drive_limits::Tag {
            name: "loose".into(),
            declared: probe_motion::drive_limits::Declared {
                limits: Axes::from_fn(|axis| (axis == Axis::Decel).then_some(0.2)),
                bands: vec![],
            },
            friction: Some(0.05),
        });
        let both = carried_limits(&robot(), &Carried::Loads(vec![tray])).unwrap();
        let sliding = Source::Calculated {
            payload: "tray".into(),
            rule: probe_motion::drive_limits::Rule::Sliding,
        };
        for axis in [Axis::Accel, Axis::Decel] {
            let limit = both.ceiling.axes.get(axis).clone().unwrap();
            assert_eq!(limit.source, sliding, "{axis:?}");
            assert!(limit.value < 0.8, "{axis:?}: {}", limit.value);
        }

        let slide = both.ceiling.axes.accel_mps2.clone().unwrap().value;
        let mut limits = PayloadLimits::default();
        limits.set(both, true);
        let e = limits.crossing_envelope(0.5, 0.7);
        assert!(
            (e.max_linear_accel - slide).abs() < 1e-12,
            "{}",
            e.max_linear_accel
        );
        assert!((e.max_decel - slide).abs() < 1e-12, "{}", e.max_decel);
    }

    /// The composer works out limits only once settings were set, anew only when
    /// they or the load change, and once more when they are withdrawn: the robot
    /// then keeps its own. A load it senses or cannot tell is the strictest it may
    /// carry; an empty reading is empty.
    #[test]
    fn the_composer_works_limits_out_when_settings_or_load_change() {
        let speed = |limits: &CarriedLimits| {
            let limit = limits.limits.axes.speed_mps.clone().unwrap();
            (limit.value, limit.source)
        };
        let settings = probe_fleet_interface::DriveSettings {
            loads: vec![payload("glass", 0.4), payload("tote", 1.0)],
            ..probe_fleet_interface::DriveSettings::default()
        };
        let mut composer = DriveComposer::new(robot().hardware);
        composer.set_settings(None);
        assert!(composer.compose(Load::Unknown).is_none(), "no settings yet");

        composer.set_settings(Some(&settings));
        let unknown = composer.compose(Load::Unknown).unwrap().unwrap();
        let glass = Source::Pinned {
            payload: "glass".into(),
        };
        assert_eq!(speed(&unknown), (0.4, glass.clone()));
        assert!(composer.compose(Load::Unknown).is_none(), "nothing changed");
        composer.set_settings(Some(&settings));
        assert!(
            composer.compose(Load::Unknown).is_none(),
            "the same settings"
        );

        let empty = composer.compose(Load::Absent).unwrap().unwrap();
        assert_eq!(speed(&empty), (1.5, Source::Hardware));
        let present = composer.compose(Load::Present).unwrap().unwrap();
        assert_eq!(speed(&present), (0.4, glass.clone()));

        // The tote the fleet names, and in another slot a payload it knows nothing of.
        composer.set_aboard(LoadAboard::Laden(vec![AboardPayload::named("tote")]));
        let tote = composer.compose_with(Load::Present, false);
        assert!((speed(&tote.unwrap().unwrap()).0 - 1.0).abs() < 1e-12);
        let untold = composer.compose_with(Load::Present, true);
        assert_eq!(speed(&untold.unwrap().unwrap()), (0.4, glass.clone()));
        assert!(composer.compose_with(Load::Present, true).is_none());

        composer.set_aboard(LoadAboard::Empty);
        let emptied = composer.compose(Load::Unknown).unwrap().unwrap();
        assert_eq!(
            speed(&emptied),
            (1.5, Source::Hardware),
            "the fleet's empty"
        );
        composer.set_aboard(LoadAboard::Empty);
        assert!(composer.compose(Load::Unknown).is_none(), "the same word");
        composer.set_aboard(LoadAboard::Laden(vec![AboardPayload::named("tote")]));
        let tote = composer.compose(Load::Unknown).unwrap().unwrap();
        let tote_speed = Source::Pinned {
            payload: "tote".into(),
        };
        assert_eq!(speed(&tote), (1.0, tote_speed), "named by the fleet");
        composer.set_aboard(LoadAboard::Unknown);
        let unknown = composer.compose(Load::Unknown).unwrap().unwrap();
        assert_eq!(speed(&unknown), (0.4, glass), "moved a payload itself");

        composer.set_settings(None);
        let own = composer.compose(Load::Present).unwrap().unwrap();
        assert_eq!(speed(&own), (1.5, Source::Hardware), "withdrawn");
    }

    /// Crossing a band, speeding up and slowing down rise to the band's
    /// acceleration where a payload holds them lower, short of the ceiling; the
    /// jerk opens to the ceiling's; speed stays.
    #[test]
    fn a_crossing_rises_to_the_bands_rate_short_of_the_ceiling() {
        let mut load = payload("glass", 0.4);
        load.pinned.limits.accel_mps2 = Some(0.2);
        load.pinned.limits.decel_mps2 = Some(0.2);
        load.pinned.limits.jerk_mps3 = Some(0.5);
        let mut limits = PayloadLimits::default();
        limits.set(limits_for(vec![load]), true);

        let e = limits.crossing_envelope(0.5, 0.5);
        assert!((e.max_linear_accel - 0.5).abs() < 1e-12);
        assert!((e.max_decel - 0.5).abs() < 1e-12);
        assert!(e.max_jerk.is_infinite());
        assert!((e.max_speed - 0.4).abs() < 1e-12);

        let e = limits.crossing_envelope(0.5, 1.0);
        assert!((e.max_linear_accel - 0.8).abs() < 1e-12, "hardware accel");
        assert!((e.max_decel - 1.0).abs() < 1e-12);

        let e = limits.crossing_envelope(0.5, 0.1);
        assert!(
            (e.max_linear_accel - 0.2).abs() < 1e-12,
            "never below the payload's"
        );
    }

    /// The empty robot slows by its hardware before any settings, by the site's
    /// tuning once set, and a payload aboard does not lower it.
    #[test]
    fn the_empty_deceleration_follows_the_tuning_not_the_load() {
        let mut composer = DriveComposer::new(robot().hardware);
        assert_eq!(composer.empty_decel(), Some(1.2), "hardware");

        let mut load = payload("glass", 0.4);
        load.pinned.limits.decel_mps2 = Some(0.2);
        let mut settings = probe_fleet_interface::DriveSettings {
            loads: vec![load],
            ..probe_fleet_interface::DriveSettings::default()
        };
        settings.tuned.decel_mps2 = Some(0.55);
        composer.set_settings(Some(&settings));
        composer.set_aboard(LoadAboard::Laden(vec![AboardPayload::named("glass")]));
        assert_eq!(composer.empty_decel(), Some(0.55), "tuned, laden or not");

        composer.set_settings(None);
        assert_eq!(composer.empty_decel(), Some(1.2), "settings withdrawn");
    }
}
