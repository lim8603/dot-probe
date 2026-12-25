//! Safety-field set selection and the speed each set allows.
//!
//! A safety scanner keeps its fields in sets. The robot picks the set for its situation
//! (standing, forward, reverse, a curve, rotating) and never drives faster than the set
//! the scanner has confirmed was drawn for. At equipment the stage of the work
//! (docking, transferring, undocking) picks the set instead, when the model gives
//! that stage one, since the equipment itself stands inside the usual fields. A shorter set is requested only once the
//! robot is already slow enough for it; until then the longer one stays and the robot
//! slows down to the shorter one's speed.
//!
//! Driving forward, the sets form a ladder of top speeds: the forward set, then the
//! fast forward sets from slowest to fastest. The robot climbs it one set at a time, each
//! only while the set below's look-ahead field finds the room the next one needs clear,
//! so a robot behind another creeps up rather than stopping in a longer set's field.
//! Slowing down, it steps down the ladder as its speed passes each set's top, so the
//! protective field shortens with the speed instead of staying drawn for the fastest
//! set until the robot creeps: a robot slowing to a node then does not stop on a body
//! that enters its field from the side. See ADR-079.

use std::fmt;
use std::time::Duration;

use crate::field_sizing::{FieldSizing, Rates, SizingError, WarningPlan};
use crate::types::VelocityCommand;

/// What the robot is doing, as far as its safety fields care.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Situation {
    Standing,
    Forward,
    /// Forward above the model's fast threshold. A model may give it several sets, a
    /// ladder of top speeds; the robot drives in the lowest that covers its speed. Falls
    /// back to [`Self::Forward`].
    ForwardFast,
    /// Forward while turning left faster than the model's curve threshold. Falls back
    /// to [`Self::Forward`].
    CurveLeft,
    /// Falls back to [`Self::Forward`].
    CurveRight,
    Reverse,
    /// Turning on the spot.
    Rotate,
    /// Moving more sideways than forward. Falls back to [`Self::Rotate`], the
    /// all-round field.
    Sideways,
    /// Driving into equipment to dock ([`WorkStage::Docking`]). Without a set of
    /// its own, the motion picks the set.
    Docking,
    /// Standing docked at equipment ([`WorkStage::Transfer`]). Without a set of
    /// its own, the motion picks the set.
    Transfer,
    /// Driving out of equipment ([`WorkStage::Undocking`]). Falls back to
    /// [`Self::Docking`].
    Undocking,
}

impl Situation {
    const ALL: [Self; 11] = [
        Self::Standing,
        Self::Forward,
        Self::ForwardFast,
        Self::CurveLeft,
        Self::CurveRight,
        Self::Reverse,
        Self::Rotate,
        Self::Sideways,
        Self::Docking,
        Self::Transfer,
        Self::Undocking,
    ];

    /// The name used in a model's configuration.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Standing => "standing",
            Self::Forward => "forward",
            Self::ForwardFast => "forward_fast",
            Self::CurveLeft => "curve_left",
            Self::CurveRight => "curve_right",
            Self::Reverse => "reverse",
            Self::Rotate => "rotate",
            Self::Sideways => "sideways",
            Self::Docking => "docking",
            Self::Transfer => "transfer",
            Self::Undocking => "undocking",
        }
    }

    /// The situation with this configuration name.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.name() == name)
    }

    /// The situation whose set this one uses when the model gives it none; `None` for
    /// one every model must cover.
    fn fallback(self) -> Option<Self> {
        match self {
            Self::ForwardFast | Self::CurveLeft | Self::CurveRight => Some(Self::Forward),
            Self::Sideways => Some(Self::Rotate),
            Self::Undocking => Some(Self::Docking),
            Self::Standing
            | Self::Forward
            | Self::Reverse
            | Self::Rotate
            | Self::Docking
            | Self::Transfer => None,
        }
    }

    /// A stage of work at equipment, which a model need not give a set.
    fn is_stage(self) -> bool {
        matches!(self, Self::Docking | Self::Transfer | Self::Undocking)
    }
}

/// The stage of work at equipment the robot is in, as the handshake reports it.
/// See ADR-089.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorkStage {
    /// Driving from the contact node into the docking pose.
    Docking,
    /// Standing docked, from the end of the docking drive until the drive out
    /// begins, whether or not the payload is moving.
    Transfer,
    /// Driving from the docking pose back to the contact node.
    Undocking,
}

impl WorkStage {
    /// The situation this stage puts the robot in.
    #[must_use]
    pub fn situation(self) -> Situation {
        match self {
            Self::Docking => Situation::Docking,
            Self::Transfer => Situation::Transfer,
            Self::Undocking => Situation::Undocking,
        }
    }
}

impl fmt::Display for Situation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// One field set: the number the scanner knows it by and the fastest the robot may
/// drive while it is active.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldSet {
    pub id: u8,
    /// m/s, over ground. Zero allows no motion at all, a turn on the spot included.
    pub max_speed: f64,
}

/// A model's field set as written in its configuration, with the situations it serves.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldSetSpec {
    pub set: FieldSet,
    pub situations: Vec<Situation>,
    /// The protective field drawn in the scanner for this set, along the travel
    /// direction, m. Required once the model gives its sizing.
    pub protective_m: Option<f64>,
}

/// Why a model's field sets were refused.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum FieldSetError {
    #[error("field set {0} is declared twice")]
    DuplicateSet(u8),
    #[error("field set {0}: max_speed_mps must be finite and not negative")]
    MaxSpeed(u8),
    #[error("situation {0} is given to more than one field set")]
    SituationTwice(Situation),
    #[error("forward_fast field sets {0} and {1} share a top speed")]
    TierSpeedTwice(u8, u8),
    #[error("situation {0} has no field set")]
    Uncovered(Situation),
    #[error("situation {0} needs {1}")]
    NoThreshold(Situation, &'static str),
    #[error("{0} must be finite and above 0")]
    Threshold(&'static str),
    #[error("sizing: {0}")]
    Sizing(#[from] SizingError),
    #[error("field set {0} needs protective_m, the protective field drawn for it")]
    NoProtective(u8),
    #[error("field set {0}: protective_m must be finite and above 0")]
    Protective(u8),
    #[error(
        "field set {id}: its {protective_m} m protective field stops the robot in time up to \
         {allowed:.3} m/s, below its max_speed_mps {max_speed}"
    )]
    TooFast {
        id: u8,
        max_speed: f64,
        protective_m: f64,
        allowed: f64,
    },
}

/// Slowest speed counted as moving, m/s or rad/s.
const MOVING: f64 = 1e-3;

/// Who holds the robot to the top speed of the field set its scanner confirmed. Which one
/// a model can use depends on its safety sensors: only a safety controller that monitors
/// the wheel encoders can cut the drive through its own relays. See ADR-079.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpeedGuard {
    /// The robot's software alone: it caps its speed to the set and stops at once when it
    /// is faster than the set allows.
    Software,
    /// A safety controller monitoring the encoders trips the drive when the robot is
    /// faster than the active set allows. The software cap and stop stay as a backup.
    SafetyController,
}

/// How much faster than the confirmed set's top speed the robot may be before it stops,
/// m/s: room for rounding, not for motion.
pub const OVERSPEED_TOLERANCE: f64 = 0.01;

/// How far below a shorter set's top speed the robot is held while it waits to ask for
/// that set, m/s; the set is asked for once the robot is half this below the top.
///
/// The speed eases onto a ceiling to within twice the ramp's crossing slack of it, so a
/// robot held exactly at the shorter top could hover a hair above it and never switch,
/// or switch and then read a hair over the top. Held this far below and switched at half
/// of it, the switch always comes, and the ease back up to the top after it stays inside
/// [`OVERSPEED_TOLERANCE`].
pub const SHORTER_SET_MARGIN: f64 = 0.02;
const _: () = assert!(2.0 * crate::motion::CROSSING_SLACK_MPS < SHORTER_SET_MARGIN / 2.0);

/// How near the too-slow speed a speed held down by the deceleration counts as at it, m/s.
const CREEP_TOLERANCE: f64 = 1e-6;

/// How long the scanner may take to confirm a requested set when a model leaves it out.
pub const DEFAULT_CONFIRM_TIMEOUT_MS: u64 = 200;

/// How many confirm timeouts the scanner may go without confirming any set asked for,
/// however often the request changed meanwhile.
///
/// Each request is timed from when it was made: a robot that stops and is sent on at
/// once asks for two sets inside one confirmation, each confirmed in time. A scanner
/// that follows no request at all is still caught while the request keeps changing
/// before any could be confirmed; the robot meanwhile drives no faster than the set
/// last confirmed allows. See ADR-108.
pub const UNANSWERED_TIMEOUTS: u64 = 3;

/// A model's field sets, resolved for every situation. Built once at start-up; reading
/// it never allocates.
#[derive(Debug, Clone)]
pub struct FieldSetConfig {
    /// `Some` for every situation but a stage the model gives no set.
    by_situation: [Option<FieldSet>; Situation::ALL.len()],
    /// The set the model gives each situation itself, no fallback taken: the
    /// scanner draws a set's fields for these, and a situation falling back to it
    /// drives inside that same drawing. For the fast forward situation, the fastest of
    /// `tiers`.
    given: [Option<FieldSet>; Situation::ALL.len()],
    /// The sets given the fast forward situation, slowest first: the forward ladder's
    /// rungs above the forward set.
    tiers: Box<[FieldSet]>,
    sets: Box<[FieldSet]>,
    /// The protective field drawn for each of `sets`, as the model gave it.
    protective_m: Box<[Option<f64>]>,
    /// Each of `sets`' warning fields, once the model gives its sizing.
    plans: Option<Box<[WarningPlan]>>,
    /// The sizing the plans were drawn with, for slowing at another deceleration.
    sizing: Option<FieldSizing>,
    /// m/s; infinite when the model has no fast set.
    fast_above: f64,
    /// rad/s; infinite when the model has no curve sets.
    curve_above: f64,
    confirm_timeout_ms: u64,
    speed_guard: SpeedGuard,
    /// Entry `k` is rung `k`'s look at the room rung `k + 1`'s protective field covers
    /// (rung 0 = the forward set, rung `k` = `tiers[k - 1]`), once the model gives its
    /// sizing; `None` where it cannot be drawn. Empty without sizing.
    look_aheads: Box<[Option<LookAhead>]>,
}

/// A warning field of one rung of the forward ladder drawn out past where the next
/// rung's nearest warning field ends, by the scanner's tolerance: the scanner judges the
/// active set only, so the room the next rung would need is looked at before it is
/// asked for. The next rung is asked for only while this field and every one inside it
/// are clear, and left for this one once its own nearest warning field is breached; the
/// tolerance between the two edges keeps one reading near the edge from flipping the
/// sets back and forth. See ADR-079 Am.13.
#[derive(Debug, Clone, Copy, PartialEq)]
struct LookAhead {
    lower: FieldSet,
    upper: u8,
    /// The look-ahead field's number in the lower set, 1 = nearest.
    field: usize,
    /// Drawn for the look alone, not a rung of the lower set's warning ladder: it neither
    /// slows the robot nor raises a warning alarm.
    drawn_for_it: bool,
    /// Whether the upper set draws a warning field to change down on; without one its
    /// protective field stops the robot.
    upper_warns: bool,
}

impl FieldSetConfig {
    /// Resolves `specs`. `fast_above` (m/s) and `curve_above` (rad/s) are the
    /// thresholds of the forward-fast and curve situations, needed only by a model
    /// that gives those situations a set.
    ///
    /// The fast forward situation may be given to several sets, the forward ladder;
    /// every other situation to one.
    ///
    /// # Errors
    /// [`FieldSetError`] for a set declared twice, with a bad speed or a protective field
    /// length that is not a positive finite number, a situation given
    /// twice, two fast forward sets with one top speed, a situation without a set and no
    /// fallback, a fast or curve set without its threshold, or a threshold that is not a
    /// positive finite number.
    pub fn new(
        specs: &[FieldSetSpec],
        fast_above: Option<f64>,
        curve_above: Option<f64>,
        confirm_timeout_ms: Option<u64>,
    ) -> Result<Self, FieldSetError> {
        let mut sets: Vec<FieldSet> = Vec::with_capacity(specs.len());
        let mut tiers: Vec<FieldSet> = Vec::new();
        let protective_m: Vec<Option<f64>> = specs.iter().map(|s| s.protective_m).collect();
        let mut given: [Option<FieldSet>; Situation::ALL.len()] = [None; Situation::ALL.len()];
        for spec in specs {
            let set = spec.set;
            if sets.iter().any(|s| s.id == set.id) {
                return Err(FieldSetError::DuplicateSet(set.id));
            }
            if !set.max_speed.is_finite() || set.max_speed < 0.0 {
                return Err(FieldSetError::MaxSpeed(set.id));
            }
            // Checked here, not when sizing: a NaN length compares false against any
            // speed and would pass as long enough.
            if spec
                .protective_m
                .is_some_and(|m| !(m.is_finite() && m > 0.0))
            {
                return Err(FieldSetError::Protective(set.id));
            }
            sets.push(set);
            for &situation in &spec.situations {
                if situation == Situation::ForwardFast {
                    tiers.push(set);
                    continue;
                }
                let slot = &mut given[situation as usize];
                if slot.is_some() {
                    return Err(FieldSetError::SituationTwice(situation));
                }
                *slot = Some(set);
            }
        }
        tiers.sort_by(|a, b| a.max_speed.total_cmp(&b.max_speed));
        if let Some(pair) = tiers
            .windows(2)
            .find(|pair| pair[0].max_speed.total_cmp(&pair[1].max_speed).is_eq())
        {
            return Err(FieldSetError::TierSpeedTwice(pair[0].id, pair[1].id));
        }
        given[Situation::ForwardFast as usize] = tiers.last().copied();
        let fast_above = threshold(fast_above, "fast_above_mps")?;
        let curve_above = threshold(curve_above, "curve_above_radps")?;
        for (situation, needs, name) in [
            (Situation::ForwardFast, fast_above, "fast_above_mps"),
            (Situation::CurveLeft, curve_above, "curve_above_radps"),
            (Situation::CurveRight, curve_above, "curve_above_radps"),
        ] {
            if given[situation as usize].is_some() && needs.is_infinite() {
                return Err(FieldSetError::NoThreshold(situation, name));
            }
        }
        let mut by_situation = [None; Situation::ALL.len()];
        for situation in Situation::ALL {
            let mut from = situation;
            by_situation[situation as usize] = loop {
                if let Some(set) = given[from as usize] {
                    break Some(set);
                }
                match from.fallback() {
                    Some(next) => from = next,
                    None if situation.is_stage() => break None,
                    None => return Err(FieldSetError::Uncovered(situation)),
                }
            };
        }
        Ok(Self {
            by_situation,
            given,
            tiers: tiers.into_boxed_slice(),
            sets: sets.into_boxed_slice(),
            protective_m: protective_m.into_boxed_slice(),
            plans: None,
            sizing: None,
            fast_above,
            curve_above,
            confirm_timeout_ms: confirm_timeout_ms.unwrap_or(DEFAULT_CONFIRM_TIMEOUT_MS),
            speed_guard: SpeedGuard::Software,
            look_aheads: Box::default(),
        })
    }

    /// Sets who holds the robot to its set's top speed; [`SpeedGuard::Software`] until set.
    #[must_use]
    pub fn guarded_by(mut self, guard: SpeedGuard) -> Self {
        self.speed_guard = guard;
        self
    }

    /// Who holds the robot to its set's top speed.
    #[must_use]
    pub fn speed_guard(&self) -> SpeedGuard {
        self.speed_guard
    }

    /// How long the scanner may take to confirm a set asked for, ms.
    #[must_use]
    pub fn confirm_timeout_ms(&self) -> u64 {
        self.confirm_timeout_ms
    }

    /// The set for `situation`; `None` only for a stage the model gives no set. For the
    /// fast forward situation, the fastest rung of the forward ladder.
    #[must_use]
    pub fn set_for(&self, situation: Situation) -> Option<FieldSet> {
        self.by_situation[situation as usize]
    }

    /// The set the robot drives in at `stage` with `target` commanded: as
    /// [`set_for`](Self::set_for) its situation, the fast forward situation taking the
    /// lowest rung whose top speed covers the commanded speed.
    ///
    /// Policy TP-08.
    #[must_use]
    pub fn set_at(&self, target: &VelocityCommand, stage: Option<WorkStage>) -> Option<FieldSet> {
        let situation = self.situation_at(target, stage);
        if situation == Situation::ForwardFast
            && let Some(&top) = self.tiers.last()
        {
            return Some(
                self.tiers
                    .iter()
                    .copied()
                    .find(|tier| tier.max_speed >= target.linear)
                    .unwrap_or(top),
            );
        }
        self.set_for(situation)
    }

    /// [`set_at`](Self::set_at), the forward ladder's rung also covering `reach`, the
    /// speed the robot gets to before it can stop speeding up (m/s): the lowest rung at
    /// or above the commanded speed's whose top is at least that. Under a jerk a robot
    /// may run past the speed it was commanded, as onto a bend's limit that levels off,
    /// and a set chosen by the command alone is then confirmed with a top the robot
    /// climbs past, an overspeed. A set off the ladder, or one a stage of work gives,
    /// passes unchanged.
    #[must_use]
    pub fn set_reaching(
        &self,
        target: &VelocityCommand,
        stage: Option<WorkStage>,
        reach: f64,
    ) -> Option<FieldSet> {
        let set = self.set_at(target, stage)?;
        let on_ladder = matches!(
            self.situation_at(target, stage),
            Situation::Forward | Situation::ForwardFast
        );
        let Some(k) = self.rung_of(set.id).filter(|_| on_ladder) else {
            return Some(set);
        };
        // A reach that is no number counts as past every rung: the top one.
        Some(
            (k..=self.tiers.len())
                .filter_map(|j| self.rung(j))
                .find(|rung| rung.max_speed >= reach)
                .or_else(|| self.tiers.last().copied())
                .unwrap_or(set),
        )
    }

    /// Rung `k` of the forward ladder: 0 = the forward set, `k` = the `k`-th fast one.
    fn rung(&self, k: usize) -> Option<FieldSet> {
        match k {
            0 => self.given[Situation::Forward as usize],
            k => self.tiers.get(k - 1).copied(),
        }
    }

    /// Which rung of the forward ladder set `id` is, `None` for a set off it.
    fn rung_of(&self, id: u8) -> Option<usize> {
        if self.rung(0).is_some_and(|s| s.id == id) {
            return Some(0);
        }
        self.tiers.iter().position(|s| s.id == id).map(|i| i + 1)
    }

    /// `wanted` as the robot may ask for it now with `requested` asked for and driving at
    /// `speed` (m/s): a rung of the forward ladder below the one asked for is reached one
    /// rung at a time, the lowest whose top the robot is already slow enough for, so the
    /// longer fields are left as the speed passes each rung rather than all at once once
    /// the robot is slow enough for `wanted`. Any other change passes unchanged.
    fn stepping_down(&self, wanted: FieldSet, requested: Option<FieldSet>, speed: f64) -> FieldSet {
        let (Some(q), Some(w)) = (
            requested.and_then(|s| self.rung_of(s.id)),
            self.rung_of(wanted.id),
        ) else {
            return wanted;
        };
        if w >= q {
            return wanted;
        }
        (w..q)
            .filter_map(|k| self.rung(k))
            .find(|rung| speed <= switch_speed(rung))
            .or_else(|| self.rung(q))
            .unwrap_or(wanted)
    }

    /// The situation the robot is in at `stage` with `target` commanded: the
    /// stage's, when the model gives it a set, else the motion's.
    #[must_use]
    pub fn situation_at(&self, target: &VelocityCommand, stage: Option<WorkStage>) -> Situation {
        stage
            .map(WorkStage::situation)
            .filter(|s| self.set_for(*s).is_some())
            .unwrap_or_else(|| self.situation(target))
    }

    /// The situation a commanded velocity puts the robot in.
    #[must_use]
    pub fn situation(&self, target: &VelocityCommand) -> Situation {
        if target.ground_speed() < MOVING {
            if target.angular.abs() < MOVING {
                Situation::Standing
            } else {
                Situation::Rotate
            }
        } else if target.lateral.abs() > target.linear.abs() {
            Situation::Sideways
        } else if target.linear < 0.0 {
            Situation::Reverse
        } else if target.angular.abs() > self.curve_above {
            if target.angular > 0.0 {
                Situation::CurveLeft
            } else {
                Situation::CurveRight
            }
        } else if target.linear > self.fast_above {
            Situation::ForwardFast
        } else {
            Situation::Forward
        }
    }

    /// Checks every set against the model's physics and plans its warning fields.
    ///
    /// A set's protective field must stop the robot in time from the set's top speed;
    /// a set that would let the robot drive faster than its protective field covers is
    /// refused, so a model cannot be configured to run into an obstacle.
    ///
    /// # Errors
    /// [`FieldSetError::Sizing`] for unusable sizing values,
    /// [`FieldSetError::NoProtective`] for a set without its protective length, and
    /// [`FieldSetError::TooFast`] for a set faster than its protective field covers.
    pub fn sized(mut self, sizing: &FieldSizing) -> Result<Self, FieldSetError> {
        sizing.validate()?;
        let mut plans = Vec::with_capacity(self.sets.len());
        for (set, protective_m) in self.sets.iter().zip(self.protective_m.iter()) {
            let protective_m = protective_m.ok_or(FieldSetError::NoProtective(set.id))?;
            let allowed = sizing.max_speed_for(protective_m);
            if set.max_speed > allowed {
                return Err(FieldSetError::TooFast {
                    id: set.id,
                    max_speed: set.max_speed,
                    protective_m,
                    allowed,
                });
            }
            plans.push(self.plan_of(*set, protective_m, sizing));
        }
        self.look_aheads = self.draw_look_aheads(&mut plans, sizing);
        self.plans = Some(plans.into_boxed_slice());
        self.sizing = Some(*sizing);
        Ok(self)
    }

    /// The warning fields of `set`, its protective field drawn `protective_m` long: a
    /// fast forward rung above the first slows only to the top speed of the rung below,
    /// keeping room in its nearest band for the change down; every other set slows to the
    /// creep speed. See ADR-079 Am.15.
    fn plan_of(&self, set: FieldSet, protective_m: f64, sizing: &FieldSizing) -> WarningPlan {
        let below = self
            .rung_of(set.id)
            .filter(|&k| k >= 2)
            .and_then(|k| self.rung(k - 1));
        match below {
            Some(below) => sizing.warning_plan_down_to(
                set.max_speed,
                below.max_speed,
                protective_m,
                Duration::from_millis(self.confirm_timeout_ms).as_secs_f64(),
            ),
            None => sizing.warning_plan(set.max_speed, protective_m),
        }
    }

    /// Draws each rung's [`LookAhead`] at the next rung into `plans`, from the fastest
    /// pair down so that each next rung's own look-ahead is already drawn.
    fn draw_look_aheads(
        &self,
        plans: &mut [WarningPlan],
        sizing: &FieldSizing,
    ) -> Box<[Option<LookAhead>]> {
        let mut looks = vec![None; self.tiers.len()];
        for k in (0..self.tiers.len()).rev() {
            looks[k] = self.draw_look_ahead(k, plans, sizing);
        }
        looks.into_boxed_slice()
    }

    /// Draws rung `k`'s [`LookAhead`] at rung `k + 1` into `plans`: an outer warning field
    /// of rung `k` already that far serves, else one more is drawn, its ladder giving up
    /// a step when the scanner has no field to spare. `None` when the two rungs are one
    /// set, or when the field would reach past the scanner.
    fn draw_look_ahead(
        &self,
        k: usize,
        plans: &mut [WarningPlan],
        sizing: &FieldSizing,
    ) -> Option<LookAhead> {
        let lower = self.rung(k)?;
        let upper = self.rung(k + 1).filter(|s| s.id != lower.id)?;
        let index = |id: u8| self.sets.iter().position(|s| s.id == id);
        let (li, ui) = (index(lower.id)?, index(upper.id)?);
        let upper_plan = &plans[ui];
        let upper_warns = upper_plan.warnings() > 0;
        let edge = upper_plan
            .bounds_m
            .first()
            .copied()
            .unwrap_or(upper_plan.protective_m)
            + sizing.supplement_m;
        let plan = &mut plans[li];
        // The scanner reports sixteen warning fields at most.
        if let Some(i) = plan.bounds_m.iter().take(16).position(|&b| b >= edge) {
            return Some(LookAhead {
                lower,
                upper: upper.id,
                field: i + 1,
                drawn_for_it: false,
                upper_warns,
            });
        }
        if edge > sizing.max_reach_m || sizing.max_warnings == 0 {
            return None;
        }
        if plan.warnings() >= usize::from(sizing.max_warnings) {
            let fewer = FieldSizing {
                max_warnings: sizing.max_warnings - 1,
                ..*sizing
            };
            *plan = self.plan_of(lower, plan.protective_m, &fewer);
        }
        if plan.warnings() >= 16 {
            return None;
        }
        plan.bounds_m.push(edge);
        plan.speeds.push(lower.max_speed);
        Some(LookAhead {
            lower,
            upper: upper.id,
            field: plan.warnings(),
            drawn_for_it: true,
            upper_warns,
        })
    }

    /// `wanted` as the [`LookAhead`]s let it be, where it is a fast rung of the forward
    /// ladder: the robot climbs from the set it drives in one rung at a time, each only
    /// with the look-ahead of the rung below clear, starts the climb from the forward set
    /// whatever set it stood or turned in, and drops a rung once the rung it drives in has
    /// its nearest warning field breached. A rung pair with no look-ahead drawn climbs
    /// unchecked; its upper rung's protective field guards it. Any other set, and every
    /// set without sizing, passes unchanged.
    ///
    /// `warnings` is `None` while the confirmed set is new: a scanner judges its fields
    /// in a set it just switched to only after its response time, and the fields read
    /// meanwhile may still be the set before's. Then the robot neither climbs nor drops;
    /// the protective field of the rung it is in guards it.
    ///
    /// Which rung is kept then is the one `asked` for, where it and the new set confirmed
    /// are both rungs: the scanner reads the set asked for once a cycle and confirms it a
    /// cycle on, so a set confirmed now may be one asked for and replaced since. Kept by
    /// the set confirmed, the request would follow that late confirmation back, and the
    /// scanner the request, a cycle behind each time for as long as the robot drives;
    /// each change holds the robot to the slower set until the scanner confirms it.
    fn through_look_ahead(
        &self,
        wanted: FieldSet,
        asked: Option<u8>,
        reported: Option<u8>,
        warnings: Option<u16>,
    ) -> FieldSet {
        let Some(w) = self.rung_of(wanted.id).filter(|&w| w >= 1) else {
            return wanted;
        };
        if self.look_aheads.iter().all(Option::is_none) {
            return wanted;
        }
        let rung = |k: usize| self.rung(k).unwrap_or(wanted);
        let at = reported.and_then(|id| self.rung_of(id));
        if warnings.is_none()
            && let (Some(_), Some(a)) = (at, asked.and_then(|id| self.rung_of(id)))
        {
            return rung(a.min(w));
        }
        let clear_to =
            |field: usize| warnings.is_some_and(|w| u32::from(w) & ((1u32 << field) - 1) == 0);
        let look = |k: usize| self.look_aheads.get(k).copied().flatten();
        let may_climb = |k: usize| look(k).is_none_or(|l| clear_to(l.field));
        match at {
            Some(r) if r >= 1 => {
                let breached = look(r - 1)
                    .is_some_and(|l| l.upper_warns && warnings.is_some_and(|w| w & 1 != 0));
                if breached {
                    rung(r - 1)
                } else if w <= r {
                    wanted
                } else if may_climb(r) {
                    rung(r + 1)
                } else {
                    rung(r)
                }
            }
            Some(0) if may_climb(0) => rung(1),
            _ => rung(0),
        }
    }

    /// The warning fields of the confirmed set `reported` that raise no alarm: a
    /// look-ahead drawn for the look alone (bit `i` for field `i + 1`).
    #[must_use]
    pub fn silent_warnings(&self, reported: Option<u8>) -> u16 {
        self.look_aheads
            .iter()
            .flatten()
            .filter(|l| l.drawn_for_it && reported == Some(l.lower.id))
            .fold(0, |bits, l| bits | 1 << (l.field - 1))
    }

    /// The warning fields planned for set `id`, `None` without sizing or for a set this
    /// model does not declare.
    #[must_use]
    pub fn plan(&self, id: u8) -> Option<&WarningPlan> {
        let index = self.sets.iter().position(|s| s.id == id)?;
        self.plans.as_ref().map(|plans| &plans[index])
    }

    /// The situations the model gives set `id` itself, those its fields are drawn
    /// for; a situation that only falls back to it is not among them.
    pub fn situations_of(&self, id: u8) -> impl Iterator<Item = Situation> + '_ {
        Situation::ALL.into_iter().filter(move |s| match s {
            Situation::ForwardFast => self.tiers.iter().any(|set| set.id == id),
            _ => self.given[*s as usize].is_some_and(|set| set.id == id),
        })
    }

    /// The protective field drawn for set `id`, m; `None` for a set this model does
    /// not declare or gives no length.
    #[must_use]
    pub fn protective_of(&self, id: u8) -> Option<f64> {
        let index = self.sets.iter().position(|s| s.id == id)?;
        self.protective_m[index]
    }

    /// How far past where its body front comes to rest, at most, the forward ladder's
    /// protective field reaches while the robot slows at `decel` (m/s²) to stand on a
    /// node, m. `None` when a rung of the ladder gives no protective length, or for a
    /// deceleration that is not a positive finite number.
    ///
    /// Slowing, the robot asks for the rung below only once it is slow enough for it
    /// and keeps the rung above until the scanner confirms the change, which may take
    /// the confirm timeout. Each rung above the forward set is therefore still drawn at
    /// the rung below's switch speed less what the timeout takes off it, short of where
    /// the robot stands by the distance it then still needs to stop; the forward set is
    /// drawn up to standing still. A table that grows a standing robot's outline ahead by
    /// less than this reads the robot shorter than the fields it comes in with.
    ///
    /// The harder the deceleration, the farther the reach: give the hardest the robot
    /// stands with. See ADR-105.
    #[must_use]
    pub fn stand_reach_m(&self, decel: f64) -> Option<f64> {
        if !(decel.is_finite() && decel > 0.0) {
            return None;
        }
        #[allow(clippy::cast_precision_loss)]
        let confirm_s = self.confirm_timeout_ms as f64 / 1000.0;
        let mut below = self.rung(0)?;
        let mut reach = self.protective_of(below.id)?;
        for &rung in &*self.tiers {
            let protective = self.protective_of(rung.id)?;
            let left = decel.mul_add(-confirm_s, switch_speed(&below)).max(0.0);
            reach = reach.max(protective - left * left / (2.0 * decel));
            below = rung;
        }
        Some(reach)
    }

    /// Whether the warning fields' speeds come from the model's sizing.
    #[must_use]
    pub fn sizes_warnings(&self) -> bool {
        self.plans.is_some()
    }

    /// The top speed of a set this model declares.
    fn top_speed_of(&self, reported: Option<u8>) -> Option<f64> {
        let id = reported?;
        self.sets.iter().find(|s| s.id == id).map(|s| s.max_speed)
    }

    /// The speed a set confirmed by the scanner allows with `warnings` breached (bit `i`
    /// for warning field `i + 1`) while the robot slows at `decel` (m/s²) under `jerk`
    /// (m/s³). Zero for no
    /// set, or for a set this model does not declare: its fields are unknown. Without
    /// sizing the warning fields do not count here; their alarm grades slow the robot
    /// instead.
    fn max_speed_of(&self, reported: Option<u8>, warnings: u16, rates: Rates) -> f64 {
        let Some(index) = reported.and_then(|id| self.sets.iter().position(|s| s.id == id)) else {
            return 0.0;
        };
        let top = self.sets[index].max_speed;
        let (Some(plans), Some(sizing)) = (&self.plans, &self.sizing) else {
            return top;
        };
        let plan = &plans[index];
        let n = plan.warnings();
        // A field past the plan's last counts as the last, as in `speed_inside`.
        let rung = if warnings == 0 || n == 0 {
            n
        } else {
            (warnings.trailing_zeros() as usize + 1).min(n) - 1
        };
        top.min(sizing.speed_at(plan, rung, rates))
    }

    /// The top speed set `id`'s warning fields still slow the robot from when it slows
    /// at `decel` (m/s²) under `jerk` (m/s³), below the set's own when either is lower
    /// than the model's normal one; infinite without sizing or for a set this model does
    /// not declare. See ADR-099.
    fn slowed_top(&self, id: u8, rates: Rates) -> f64 {
        let (Some(plans), Some(sizing)) = (&self.plans, &self.sizing) else {
            return f64::INFINITY;
        };
        self.sets
            .iter()
            .position(|s| s.id == id)
            .map_or(f64::INFINITY, |index| {
                let plan = &plans[index];
                sizing.speed_at(plan, plan.warnings(), rates)
            })
    }

    /// The speed below which a robot held down by its deceleration counts as too slow
    /// to work in set `id`: the speed inside the second-nearest warning field, so that only
    /// the nearest field's creep band is left. The speeds a gentler deceleration leaves
    /// fall toward the creep speed but never below it, so the creep speed itself is
    /// reached only by a robot that cannot slow at all. With fewer than two warning
    /// fields, the creep speed. Zero without sizing, and for a set whose fields slow to
    /// the rung below rather than to the creep speed: held down there, the robot still
    /// drives at that rung's speed.
    fn too_slow_below(&self, id: u8) -> f64 {
        let (Some(plans), Some(sizing)) = (&self.plans, &self.sizing) else {
            return 0.0;
        };
        self.sets
            .iter()
            .position(|s| s.id == id)
            .map_or(0.0, |index| {
                let plan = &plans[index];
                if self.rung_of(id).is_some_and(|k| k >= 2) {
                    0.0
                } else if plan.warnings() >= 2 {
                    plan.speeds[1]
                } else {
                    sizing.creep_speed
                }
            })
    }
}

/// The speed at or below which a robot asks for the shorter `set`: half
/// [`SHORTER_SET_MARGIN`] under its top.
fn switch_speed(set: &FieldSet) -> f64 {
    (set.max_speed - SHORTER_SET_MARGIN / 2.0).max(0.0)
}

fn threshold(value: Option<f64>, name: &'static str) -> Result<f64, FieldSetError> {
    match value {
        None => Ok(f64::INFINITY),
        Some(v) if v.is_finite() && v > 0.0 => Ok(v),
        Some(_) => Err(FieldSetError::Threshold(name)),
    }
}

/// Picks the field set every control tick and gives the speed the robot may drive at.
#[derive(Debug, Clone)]
pub struct FieldSetSelector {
    config: FieldSetConfig,
    requested: Option<FieldSet>,
    /// The lowest top speed of the sets asked for and replaced before the scanner
    /// confirmed them, m/s. A scanner that read such a request before its replacement
    /// still switches to it, and a confirmation already on its way says the older set
    /// meanwhile: by the id alone a late switch and a stale report look the same.
    in_flight: Option<f64>,
    /// How long `in_flight` has been held, ms. Once the set asked for now is confirmed
    /// and the confirm timeout has passed, any older request would have shown.
    in_flight_ms: u64,
    /// The set the scanner confirmed on the last tick, and for how long it has, ms:
    /// its fields count only once the confirm timeout has passed (see
    /// [`FieldSetConfig::through_look_ahead`]).
    reported: Option<u8>,
    reported_ms: u64,
    /// How long the set asked for now has gone unconfirmed since it was asked for, ms.
    unconfirmed_ms: u64,
    /// How long the scanner has gone without confirming the set asked for at the time,
    /// ms, across changes of the request.
    unanswered_ms: u64,
    overspeed: bool,
    /// How fast the robot slows down normally this tick, m/s², and the jerk it slows
    /// under, m/s³.
    slowing: Rates,
    /// How much faster the robot still gets before it can start to slow, m/s: see
    /// [`FieldSetSelector::set_still_gaining`].
    gaining: f64,
    held_to_creep: bool,
}

impl FieldSetSelector {
    #[must_use]
    pub fn new(config: FieldSetConfig) -> Self {
        Self {
            config,
            requested: None,
            in_flight: None,
            in_flight_ms: 0,
            reported: None,
            reported_ms: 0,
            unconfirmed_ms: 0,
            unanswered_ms: 0,
            overspeed: false,
            slowing: Rates {
                decel: f64::INFINITY,
                jerk: f64::INFINITY,
                accel: 0.0,
            },
            gaining: 0.0,
            held_to_creep: false,
        }
    }

    /// Sets how much faster the robot still gets before it can start to slow from the
    /// next tick on, m/s: under a jerk a robot speeding up first lets its acceleration
    /// die away, gaining speed meanwhile. A shorter set is asked for only once the speed
    /// the robot reaches so is within it: asked for on the speed alone, the set may be
    /// confirmed while the robot still climbs past its top, an overspeed. A value that is
    /// no number counts as too much to ask for any shorter set; one below zero as none.
    /// See ADR-099.
    pub fn set_still_gaining(&mut self, gain_mps: f64) {
        self.gaining = if gain_mps.is_nan() {
            f64::INFINITY
        } else {
            gain_mps.max(0.0)
        };
    }

    /// Sets how fast the robot slows down normally from the next tick on, m/s², and the
    /// jerk its deceleration builds up and dies away at, m/s³ (infinite for none): the
    /// warning fields were drawn for the model's normal deceleration and jerk, and a
    /// robot that slows more gently or under a softer jerk is held to the speeds they
    /// still slow it from. A value that is no number reads as `0.0`. See ADR-099.
    pub fn set_slowing(&mut self, rates: Rates) {
        let sane = |v: f64| if v.is_nan() { 0.0 } else { v };
        // An acceleration that is no number counts as the fastest: it widens the bands.
        let accel = if rates.accel.is_nan() {
            f64::INFINITY
        } else {
            rates.accel
        };
        self.slowing = Rates {
            decel: sane(rates.decel),
            jerk: sane(rates.jerk),
            accel,
        };
    }

    /// One tick: picks the set for `target` (the motion asked for, before any limit)
    /// at `stage` and returns the fastest ground speed allowed now, m/s. `speed` is
    /// the robot's ground speed, `reported` the set the scanner last confirmed and
    /// `warnings` its breached warning fields.
    ///
    /// A shorter set (a lower speed) is requested only once `speed`, with what the robot
    /// still gains ([`Self::set_still_gaining`]), is [`SHORTER_SET_MARGIN`] within it;
    /// until then the longer set stays requested and
    /// the returned speed is held that margin below the shorter one's, so the robot slows
    /// first. The returned speed is never above the confirmed set's, nor above any set
    /// asked for since the scanner last confirmed the one asked for now, nor above what
    /// both sets' warning fields still slow the robot from at the deceleration and jerk
    /// [`Self::set_slowing`] gave.
    pub fn step(
        &mut self,
        target: &VelocityCommand,
        stage: Option<WorkStage>,
        speed: f64,
        reported: Option<u8>,
        warnings: u16,
        delta_ms: u64,
    ) -> f64 {
        if reported == self.reported {
            self.reported_ms = self.reported_ms.saturating_add(delta_ms);
        } else {
            (self.reported, self.reported_ms) = (reported, 0);
        }
        let settled = self.reported_ms >= self.config.confirm_timeout_ms;
        // Whether the robot is slow enough for a set: the speed it reaches before it can
        // slow, not the speed it drives at now.
        let reach = speed + self.gaining;
        // A motion situation always has a set; no set allows no motion. While the robot
        // still speeds up the set covers what it gains; a robot no longer speeding up is
        // held below a shorter set instead (`slowing_to`). Only a set picked by speed is
        // raised so, not one a look-ahead lowers below it.
        let climbing = if self.gaining > 0.0 { reach } else { 0.0 };
        let wanted = self.config.through_look_ahead(
            self.config
                .set_reaching(target, stage, climbing)
                .unwrap_or(FieldSet {
                    id: 0,
                    max_speed: 0.0,
                }),
            self.requested.map(|s| s.id),
            reported,
            settled.then_some(warnings),
        );
        // Until the robot is slow enough for the set it wants, it is held just below that
        // set's top; a set that allows no motion keeps no margin: the robot must still
        // reach it.
        let held_to = (wanted.max_speed - SHORTER_SET_MARGIN).max(0.0);
        let slowing_to = self
            .requested
            .is_some_and(|held| wanted.max_speed < held.max_speed && reach > switch_speed(&wanted));
        let step = self.config.stepping_down(wanted, self.requested, reach);
        let still_too_fast = self
            .requested
            .is_some_and(|held| step.max_speed < held.max_speed && reach > switch_speed(&step));
        let asked_before = self.requested.map(|s| s.id);
        if !still_too_fast {
            if let Some(before) = self
                .requested
                .filter(|held| held.id != step.id && reported != Some(held.id))
            {
                let lowest = self
                    .in_flight
                    .map_or(before.max_speed, |l| l.min(before.max_speed));
                self.in_flight = Some(lowest);
                self.in_flight_ms = 0;
            }
            self.requested = Some(step);
        }
        let requested = self.requested.map_or(step.id, |s| s.id);
        if reported == Some(requested) {
            self.unconfirmed_ms = 0;
            self.unanswered_ms = 0;
        } else {
            if asked_before != Some(requested) {
                self.unconfirmed_ms = 0;
            }
            self.unconfirmed_ms = self.unconfirmed_ms.saturating_add(delta_ms);
            self.unanswered_ms = self.unanswered_ms.saturating_add(delta_ms);
        }
        if self.in_flight.is_some() {
            if reported == Some(requested) && self.in_flight_ms > self.config.confirm_timeout_ms {
                self.in_flight = None;
            } else {
                self.in_flight_ms = self.in_flight_ms.saturating_add(delta_ms);
            }
        }
        // Faster than the confirmed set's fields were drawn for: they may be too short to
        // stop in. A set the model does not know is the unconfirmed case, not this one.
        self.overspeed = self
            .config
            .top_speed_of(reported)
            .is_some_and(|top| speed > top + OVERSPEED_TOLERANCE);
        let slowed = self.config.slowed_top(wanted.id, self.slowing);
        self.held_to_creep = slowed < wanted.max_speed
            && slowed <= self.config.too_slow_below(wanted.id) + CREEP_TOLERANCE;
        let top = if slowing_to {
            held_to
        } else {
            wanted.max_speed
        };
        top.min(slowed)
            .min(self.in_flight.unwrap_or(f64::INFINITY))
            .min(self.config.max_speed_of(reported, warnings, self.slowing))
    }

    /// The set to ask the scanner for, `None` before the first tick.
    #[must_use]
    pub fn requested(&self) -> Option<u8> {
        self.requested.map(|s| s.id)
    }

    /// The top speed of the set the scanner confirmed on the last tick, m/s: past it
    /// the robot is in overspeed. `None` before a confirmed set this model declares.
    #[must_use]
    pub fn confirmed_top(&self) -> Option<f64> {
        self.config.top_speed_of(self.reported)
    }

    /// Whether the warning fields' speeds come from the model's sizing.
    #[must_use]
    pub fn sizes_warnings(&self) -> bool {
        self.config.sizes_warnings()
    }

    /// The warning fields of the confirmed set `reported` that raise no alarm, as
    /// [`FieldSetConfig::silent_warnings`].
    #[must_use]
    pub fn silent_warnings(&self, reported: Option<u8>) -> u16 {
        self.config.silent_warnings(reported)
    }

    /// Whether the robot was faster than the confirmed set's top speed on the last tick.
    #[must_use]
    pub fn overspeed(&self) -> bool {
        self.overspeed
    }

    /// Whether the gentle normal deceleration of the last tick held the set asked for
    /// down to its creep band: the robot moves, but too slowly to work. See ADR-099.
    #[must_use]
    pub fn held_to_creep(&self) -> bool {
        self.held_to_creep
    }

    /// Whether the scanner has left the set asked for now unconfirmed past the confirm
    /// timeout since it was asked for, or confirmed none of the sets asked for over
    /// [`UNANSWERED_TIMEOUTS`] of them. See ADR-108.
    #[must_use]
    pub fn unconfirmed(&self) -> bool {
        let timeout = self.config.confirm_timeout_ms;
        self.unconfirmed_ms > timeout
            || self.unanswered_ms > timeout.saturating_mul(UNANSWERED_TIMEOUTS)
    }
}

/// `cmd` scaled down until its ground speed is at most `max_speed` (m/s). Every axis is
/// scaled alike so the path keeps its curvature; a turn on the spot has no ground speed
/// and passes unchanged.
///
/// No allowed speed (zero, negative or NaN: no confirmed set, or a set that allows no
/// motion) stops every axis, a turn on the spot included. A turning body sweeps the
/// fields too, and they are not known to cover it.
#[must_use]
pub fn cap_ground_speed(cmd: &VelocityCommand, max_speed: f64) -> VelocityCommand {
    if max_speed.is_nan() || max_speed <= 0.0 {
        return VelocityCommand::ZERO;
    }
    let speed = cmd.ground_speed();
    if speed <= max_speed {
        return *cmd;
    }
    cmd.scaled(max_speed / speed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(id: u8, max_speed: f64, situations: &[Situation]) -> FieldSetSpec {
        FieldSetSpec {
            set: FieldSet { id, max_speed },
            situations: situations.to_vec(),
            protective_m: None,
        }
    }

    /// Standing 0 (0.3), forward 1 (0.8), fast 2 (1.5), reverse 3 (0.3), rotate 4 (0.2).
    fn config() -> FieldSetConfig {
        FieldSetConfig::new(
            &[
                spec(0, 0.3, &[Situation::Standing]),
                spec(1, 0.8, &[Situation::Forward]),
                spec(2, 1.5, &[Situation::ForwardFast]),
                spec(3, 0.3, &[Situation::Reverse]),
                spec(4, 0.2, &[Situation::Rotate]),
            ],
            Some(0.8),
            None,
            None,
        )
        .unwrap()
    }

    #[test]
    fn a_command_names_its_situation() {
        let c = config();
        assert_eq!(c.situation(&VelocityCommand::ZERO), Situation::Standing);
        assert_eq!(
            c.situation(&VelocityCommand::new(0.0, 0.3)),
            Situation::Rotate
        );
        assert_eq!(
            c.situation(&VelocityCommand::new(-0.2, 0.0)),
            Situation::Reverse
        );
        assert_eq!(
            c.situation(&VelocityCommand::new(0.5, 0.0)),
            Situation::Forward
        );
        assert_eq!(
            c.situation(&VelocityCommand::new(1.2, 0.0)),
            Situation::ForwardFast
        );
        let strafe = VelocityCommand {
            linear: 0.1,
            lateral: 0.4,
            angular: 0.0,
        };
        assert_eq!(c.situation(&strafe), Situation::Sideways);
        assert_eq!(
            c.situation(&VelocityCommand::new(0.5, 0.9)),
            Situation::Forward,
            "without a curve threshold no turn is a curve"
        );
    }

    #[test]
    fn situations_without_a_set_fall_back() {
        let c = config();
        assert_eq!(
            c.set_for(Situation::CurveLeft).unwrap().id,
            1,
            "curves use forward"
        );
        assert_eq!(
            c.set_for(Situation::Sideways).unwrap().id,
            4,
            "sideways uses rotate"
        );
        assert_eq!(c.set_for(Situation::Docking), None, "a stage needs no set");
    }

    #[test]
    fn a_model_must_cover_what_has_no_fallback_and_give_thresholds() {
        let err = FieldSetConfig::new(&[spec(0, 0.3, &[Situation::Standing])], None, None, None)
            .unwrap_err();
        assert_eq!(err, FieldSetError::Uncovered(Situation::Forward));

        let all = [
            Situation::Standing,
            Situation::Forward,
            Situation::Reverse,
            Situation::Rotate,
        ];
        let err = FieldSetConfig::new(
            &[spec(0, 0.3, &all), spec(1, 1.0, &[Situation::CurveLeft])],
            None,
            None,
            None,
        )
        .unwrap_err();
        assert!(
            matches!(err, FieldSetError::NoThreshold(Situation::CurveLeft, _)),
            "{err}"
        );

        let err = FieldSetConfig::new(&[spec(0, 0.3, &all), spec(0, 1.0, &[])], None, None, None)
            .unwrap_err();
        assert_eq!(err, FieldSetError::DuplicateSet(0));

        let err = FieldSetConfig::new(
            &[spec(0, 0.3, &all), spec(1, 1.0, &[Situation::Forward])],
            None,
            None,
            None,
        )
        .unwrap_err();
        assert_eq!(err, FieldSetError::SituationTwice(Situation::Forward));

        let err = FieldSetConfig::new(&[spec(0, f64::NAN, &all)], None, None, None).unwrap_err();
        assert_eq!(err, FieldSetError::MaxSpeed(0));
        let err = FieldSetConfig::new(&[spec(0, 0.3, &all)], Some(0.0), None, None).unwrap_err();
        assert!(matches!(err, FieldSetError::Threshold(_)), "{err}");
    }

    #[test]
    fn a_longer_set_is_asked_for_at_once_and_the_speed_waits_for_its_confirmation() {
        let mut s = FieldSetSelector::new(config());
        let fast = VelocityCommand::new(1.2, 0.0);

        assert!(s.step(&VelocityCommand::ZERO, None, 0.0, None, 0, 20).abs() < 1e-12);
        assert_eq!(s.requested(), Some(0));
        let cap = s.step(&fast, None, 0.0, Some(0), 0, 20);
        assert_eq!(s.requested(), Some(2), "a longer set is safe to ask for");
        assert!(
            (cap - 0.3).abs() < 1e-12,
            "the standing set still holds: {cap}"
        );
        let cap = s.step(&fast, None, 0.3, Some(2), 0, 20);
        assert!((cap - 1.5).abs() < 1e-12, "confirmed: {cap}");
    }

    #[test]
    fn a_shorter_set_waits_until_the_robot_is_slow_enough() {
        let mut s = FieldSetSelector::new(config());
        let fast = VelocityCommand::new(1.2, 0.0);
        let slow = VelocityCommand::new(0.5, 0.0);
        s.step(&fast, None, 1.4, Some(2), 0, 20);
        assert_eq!(s.requested(), Some(2));

        let cap = s.step(&slow, None, 1.4, Some(2), 0, 20);
        assert_eq!(s.requested(), Some(2), "too fast for the forward set");
        assert!(
            (cap - (0.8 - SHORTER_SET_MARGIN)).abs() < 1e-12,
            "slow down below the shorter set: {cap}"
        );

        let cap = s.step(&slow, None, 0.8, Some(2), 0, 20);
        assert_eq!(
            s.requested(),
            Some(2),
            "at the shorter top is not yet below it"
        );
        assert!((cap - (0.8 - SHORTER_SET_MARGIN)).abs() < 1e-12);

        let cap = s.step(&slow, None, 0.8 - SHORTER_SET_MARGIN, Some(2), 0, 20);
        assert_eq!(s.requested(), Some(1), "slow enough: switch");
        assert!(
            (cap - 0.8).abs() < 1e-12,
            "the shorter top is the cap again"
        );
        assert!(!s.unconfirmed());
    }

    #[test]
    fn a_set_replaced_before_its_confirmation_still_holds_the_speed() {
        let mut s = FieldSetSelector::new(config());
        let fast = VelocityCommand::new(1.2, 0.0);
        let slow = VelocityCommand::new(0.5, 0.0);
        s.step(&fast, None, 0.7, Some(2), 0, 20);
        s.step(&slow, None, 0.7, Some(2), 0, 20);
        assert_eq!(s.requested(), Some(1));

        // The route goes on: the fast set again, while the scanner still says fast.
        let cap = s.step(&fast, None, 0.7, Some(2), 0, 20);
        assert_eq!(s.requested(), Some(2));
        assert!(
            cap <= 0.8 + 1e-12,
            "the forward set may yet be switched to: {cap}"
        );
        // It was: the late confirmation finds the robot within it.
        let cap = s.step(&fast, None, 0.8, Some(1), 0, 20);
        assert!(!s.overspeed());
        assert!(cap <= 0.8 + 1e-12, "{cap}");
        // The fast set confirmed, and long enough for any older request to have shown.
        for _ in 0..=DEFAULT_CONFIRM_TIMEOUT_MS / 20 {
            s.step(&fast, None, 0.8, Some(2), 0, 20);
        }
        let cap = s.step(&fast, None, 0.8, Some(2), 0, 20);
        assert!((cap - 1.5).abs() < 1e-12, "free again: {cap}");
    }

    /// A robot slowing to the end of what it may drive, its route then let on as it
    /// reaches the shorter set, with a scanner that confirms two ticks late: the speed
    /// follows the cap at 1 m/s² either way, and never exceeds the confirmed set.
    #[test]
    fn slowing_into_a_shorter_set_and_away_again_never_overspeeds() {
        let mut s = FieldSetSelector::new(config());
        let fast = VelocityCommand::new(1.2, 0.0);
        let slow = VelocityCommand::new(0.5, 0.0);
        let mut speed: f64 = 1.4;
        s.step(&fast, None, speed, Some(2), 0, 20);
        let mut sent = [Some(2u8); 3];
        let mut let_on = false;
        for tick in 0..400 {
            let target = if let_on { fast } else { slow };
            let cap = s.step(&target, None, speed, sent[0], 0, 20);
            assert!(
                !s.overspeed(),
                "tick {tick}: {speed} over set {:?}",
                sent[0]
            );
            // The scanner reports what it was asked for two ticks ago.
            sent = [sent[1], sent[2], s.requested()];
            let_on |= s.requested() == Some(1);
            let step = 1.0 * 0.02;
            speed = if cap > speed {
                (speed + step).min(cap)
            } else {
                (speed - step).max(cap)
            };
        }
        assert!(speed > 1.4, "it sped up again: {speed}");
    }

    #[test]
    fn a_set_the_scanner_does_not_confirm_stops_the_robot_and_times_out() {
        let mut s = FieldSetSelector::new(config());
        let forward = VelocityCommand::new(0.5, 0.0);
        for _ in 0..DEFAULT_CONFIRM_TIMEOUT_MS / 20 {
            let cap = s.step(&forward, None, 0.0, None, 0, 20);
            assert!(cap.abs() < 1e-12, "no confirmed set, no motion");
        }
        assert!(!s.unconfirmed(), "at the timeout, not past it");
        s.step(&forward, None, 0.0, None, 0, 20);
        assert!(s.unconfirmed(), "past the timeout");
        assert!(
            s.step(&forward, None, 0.0, Some(9), 0, 20).abs() < 1e-12,
            "a set the model does not declare is as good as none"
        );
        s.step(&forward, None, 0.0, Some(1), 0, 20);
        assert!(!s.unconfirmed(), "confirmation clears it");
    }

    #[test]
    fn a_confirmed_set_slower_than_the_robot_is_an_overspeed() {
        let mut s = FieldSetSelector::new(config());
        let fast = VelocityCommand::new(1.2, 0.0);
        s.step(&fast, None, 1.4, Some(2), 0, 20);
        assert!(!s.overspeed());
        // The scanner switched to the forward set by itself while the robot runs at 1.4.
        s.step(&fast, None, 1.4, Some(1), 0, 20);
        assert!(s.overspeed(), "the forward set is drawn for 0.8 m/s");
        s.step(&fast, None, 0.8, Some(1), 0, 20);
        assert!(!s.overspeed(), "within the set");
        s.step(&fast, None, 1.4, None, 0, 20);
        assert!(!s.overspeed(), "no confirmed set is the unconfirmed case");
    }

    #[test]
    fn capping_keeps_the_curvature() {
        let cmd = VelocityCommand::new(1.0, 0.5);
        let capped = cap_ground_speed(&cmd, 0.5);
        assert!((capped.linear - 0.5).abs() < 1e-12);
        assert!((capped.angular - 0.25).abs() < 1e-12);
        assert_eq!(cap_ground_speed(&cmd, 2.0), cmd);
        assert_eq!(cap_ground_speed(&cmd, 0.0), VelocityCommand::ZERO);
        let spin = VelocityCommand::new(0.0, 0.5);
        assert_eq!(
            cap_ground_speed(&spin, 0.5),
            spin,
            "a turn has no ground speed"
        );
    }

    #[test]
    fn a_protective_field_length_must_be_a_positive_finite_number() {
        for length in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.1, 0.0] {
            let set = FieldSetSpec {
                protective_m: Some(length),
                ..spec(0, 0.0, &[Situation::Standing])
            };
            assert!(
                matches!(
                    FieldSetConfig::new(&[set], None, None, None),
                    Err(FieldSetError::Protective(0))
                ),
                "rejects {length}"
            );
        }
    }

    #[test]
    fn no_allowed_speed_stops_a_turn_on_the_spot_too() {
        let spin = VelocityCommand::new(0.0, 1.0);
        for cap in [0.0, -0.1, f64::NAN] {
            assert!(cap_ground_speed(&spin, cap).is_stopped(), "cap {cap}");
        }
    }

    #[test]
    fn a_stage_with_a_set_picks_it_and_one_without_leaves_the_motion_to_pick() {
        let c = FieldSetConfig::new(
            &[
                spec(0, 0.3, &[Situation::Standing]),
                spec(1, 0.8, &[Situation::Forward]),
                spec(3, 0.3, &[Situation::Reverse]),
                spec(4, 0.2, &[Situation::Rotate]),
                spec(5, 0.1, &[Situation::Docking]),
            ],
            None,
            None,
            None,
        )
        .unwrap();
        let forward = VelocityCommand::new(0.05, 0.0);
        let backward = VelocityCommand::new(-0.05, 0.0);

        assert_eq!(c.situation_at(&forward, None), Situation::Forward);
        assert_eq!(
            c.situation_at(&forward, Some(WorkStage::Docking)),
            Situation::Docking
        );
        // Undocking has no set of its own and takes docking's.
        assert_eq!(c.set_for(Situation::Undocking).unwrap().id, 5);
        assert_eq!(
            c.situation_at(&backward, Some(WorkStage::Undocking)),
            Situation::Undocking
        );
        // Transfer has none: the robot standing still picks standing.
        assert_eq!(
            c.situation_at(&VelocityCommand::ZERO, Some(WorkStage::Transfer)),
            Situation::Standing
        );

        let mut s = FieldSetSelector::new(c);
        s.step(&forward, Some(WorkStage::Docking), 0.0, None, 0, 20);
        assert_eq!(s.requested(), Some(5));
    }

    /// The small lift's sets: standing 0, forward 1 and rotate 3 at the creep speed with
    /// 0.3 m fields, reverse 2 (0.5 m/s · 0.45 m), fast 4 (1.6 m/s · 1.95 m).
    fn creeping_and_fast() -> FieldSetConfig {
        let sizing = FieldSizing {
            reaction_s: 0.3,
            brake_decel: 1.0,
            supplement_m: 0.15,
            obstacle_speed: 0.0,
            warning_reaction_s: 0.15,
            normal_decel: 0.5,
            normal_jerk: f64::INFINITY,
            speeding_accel: 0.0,
            creep_speed: 0.3,
            min_band_m: 0.3,
            max_reach_m: 10.0,
            max_warnings: 10,
        };
        let spec = |id, max_speed, protective_m, situations: &[Situation]| FieldSetSpec {
            set: FieldSet { id, max_speed },
            situations: situations.to_vec(),
            protective_m: Some(protective_m),
        };
        FieldSetConfig::new(
            &[
                spec(0, 0.3, 0.3, &[Situation::Standing]),
                spec(1, 0.3, 0.3, &[Situation::Forward]),
                spec(4, 1.6, 1.95, &[Situation::ForwardFast]),
                spec(2, 0.5, 0.45, &[Situation::Reverse]),
                spec(3, 0.3, 0.3, &[Situation::Rotate]),
            ],
            Some(0.3),
            None,
            None,
        )
        .unwrap()
        .sized(&sizing)
        .unwrap()
    }

    #[test]
    fn the_forward_set_looks_past_where_the_fast_set_changes_down() {
        let c = creeping_and_fast();
        let fast = c.plan(4).unwrap();
        let forward = c.plan(1).unwrap();
        assert!(fast.warnings() > 0);
        assert_eq!(
            forward.warnings(),
            1,
            "the creep set has no ladder, only the look"
        );
        let gap = forward.bounds_m[0] - fast.bounds_m[0];
        assert!(
            (gap - 0.15).abs() < 1e-12,
            "a scanner's tolerance past the fast set's nearest warning edge: {gap}"
        );
        assert!(
            (forward.speed_inside(1) - 0.3).abs() < 1e-12,
            "the look slows nothing"
        );
        assert_eq!(c.silent_warnings(Some(1)), 1);
        assert_eq!(c.silent_warnings(Some(4)), 0, "the fast set's fields warn");
        assert_eq!(
            c.plan(0).unwrap().warnings(),
            0,
            "only the forward set looks"
        );
    }

    /// Drawn round a small lift as the simulated world draws them: a robot standing
    /// 1.9 m ahead is inside the fast set's protective field and the forward set's
    /// look-ahead, and outside the forward set's protective field, so the robot behind
    /// creeps up instead of stopping.
    #[test]
    fn a_robot_standing_ahead_takes_the_fast_room_and_leaves_the_creep_room() {
        use crate::field_outline::{Body, set_outline};
        use crate::types::Pose;
        let c = creeping_and_fast();
        let body = Body {
            length_m: 1.152,
            width_m: 0.83,
        };
        let here = Pose {
            x: 0.0,
            y: 0.0,
            theta: 0.0,
        };
        let ahead = |gap: f64| {
            body.at(&Pose {
                x: body.length_m + gap,
                y: 0.0,
                theta: 0.0,
            })
        };
        let draw = |id| set_outline(&c, id, body, 0.3, &here).unwrap();
        let (forward, fast) = (draw(1), draw(4));
        let hits = |field: &[crate::field_outline::FieldPiece], other| {
            field.iter().any(|r| r.overlaps(other))
        };
        let other = ahead(1.9);
        assert!(hits(&fast.protective, &other), "the fast set stops for it");
        assert!(
            !hits(&forward.protective, &other),
            "the forward set does not"
        );
        assert!(hits(&forward.warnings[0], &other), "its look-ahead sees it");
        let past = ahead(c.plan(1).unwrap().bounds_m[0] + 0.05);
        assert!(
            !hits(&forward.warnings[0], &past),
            "beyond the look the fast set may go"
        );
    }

    #[test]
    fn a_robot_starting_behind_one_standing_creeps_in_the_forward_set() {
        let mut s = FieldSetSelector::new(creeping_and_fast());
        let fast = VelocityCommand::new(1.2, 0.0);
        s.step(&fast, None, 0.0, Some(0), 0, 20);
        assert_eq!(
            s.requested(),
            Some(1),
            "from standing, through the forward set"
        );
        for _ in 0..20 {
            let cap = s.step(&fast, None, 0.3, Some(1), 0b1, 20);
            assert_eq!(s.requested(), Some(1), "the fast set's room is taken");
            assert!((cap - 0.3).abs() < 1e-12, "it creeps on: {cap}");
            assert!(!s.overspeed());
        }
        s.step(&fast, None, 0.3, Some(1), 0, 20);
        assert_eq!(s.requested(), Some(4), "the room clears: up");
    }

    /// A robot behind one standing between where the fast set changes down and where the
    /// forward set's look-ahead ends, with a scanner that confirms a switched set a
    /// tick before it judges its fields in it: the fields read right after a switch are
    /// the set before's. The sets must not flip on those.
    #[test]
    fn fields_read_right_after_a_switch_do_not_flip_the_sets() {
        let mut s = FieldSetSelector::new(creeping_and_fast());
        let fast = VelocityCommand::new(1.2, 0.0);
        // What each set's fields see of the robot ahead: the forward set's look-ahead
        // reaches it, the fast set's nearest warning field does not.
        let sees = |set: Option<u8>| u16::from(set == Some(1));
        let (mut active, mut judged) = (Some(0u8), Some(0u8));
        for tick in 0..100 {
            let cap = s.step(&fast, None, 0.0, active, sees(judged), 20);
            assert_ne!(
                s.requested(),
                Some(4),
                "tick {tick}: up into the taken room"
            );
            assert!(!s.unconfirmed(), "tick {tick}: the sets flip");
            assert!(cap <= 0.3 + 1e-12);
            // The scanner switches on its write and judges the new set a tick later.
            judged = active;
            active = s.requested();
        }
        assert_eq!(s.requested(), Some(1));
    }

    /// A robot in the fast set, slowed onto the creep speed for the end of its window,
    /// asks for the forward set and is let on the next tick, with a scanner that
    /// reads the set asked for every 50 ms and reports it a cycle on. The forward
    /// set the scanner read on the way comes back confirmed after the robot has asked
    /// for the fast set again; following that late report, the request would chase
    /// the scanner's own lag from then on, each change holding the robot at the
    /// creep speed anew.
    #[test]
    fn a_report_catching_up_on_an_older_request_leaves_the_set_asked_for() {
        let mut s = FieldSetSelector::new(creeping_and_fast());
        let (creep, let_on) = (
            VelocityCommand::new(0.29, 0.0),
            VelocityCommand::new(1.5, 0.0),
        );
        for _ in 0..=DEFAULT_CONFIRM_TIMEOUT_MS / 20 {
            s.step(&let_on, None, 1.4, Some(4), 0, 20);
        }
        assert_eq!(s.requested(), Some(4));
        let (mut active, mut reported) = (Some(4u8), Some(4u8));
        let mut asked = Vec::new();
        let mut cap = 0.0;
        for tick in 0..100u64 {
            // Let on the tick after the scanner read the forward set asked for.
            let target = if tick == 3 { &creep } else { &let_on };
            cap = s.step(target, None, 0.28, reported, 0, 20);
            if asked.last() != Some(&s.requested()) {
                asked.push(s.requested());
            }
            if (tick * 20) % 50 < 20 {
                reported = active;
                active = s.requested();
            }
        }
        assert_eq!(
            asked,
            [Some(4), Some(1), Some(4)],
            "down once and back up for good"
        );
        assert_eq!(reported, Some(4));
        assert!(
            cap > 0.3,
            "the fast set's speed once it is confirmed: {cap}"
        );
    }

    #[test]
    fn a_robot_coming_up_on_one_in_the_fast_set_changes_down_rather_than_stopping() {
        let mut s = FieldSetSelector::new(creeping_and_fast());
        let fast = VelocityCommand::new(1.2, 0.0);
        for _ in 0..=DEFAULT_CONFIRM_TIMEOUT_MS / 20 {
            s.step(&fast, None, 1.4, Some(4), 0, 20);
        }
        assert_eq!(s.requested(), Some(4));
        let cap = s.step(&fast, None, 1.0, Some(4), 0b1, 20);
        assert_eq!(s.requested(), Some(4), "too fast for the forward set yet");
        assert!(cap <= 0.3, "slowing to it: {cap}");
        s.step(&fast, None, 0.28, Some(4), 0b1, 20);
        assert_eq!(s.requested(), Some(1), "slow enough: down");
        // Down in the forward set, the thing ahead is still inside its look.
        s.step(&fast, None, 0.28, Some(1), 0b1, 20);
        assert_eq!(s.requested(), Some(1), "no flip back up");
    }

    /// A robot that stops and is sent on again before the scanner confirmed the standing
    /// set asks for two sets in a row, each confirmed well inside the confirm timeout:
    /// the scanner keeps up, and no set is unconfirmed.
    #[test]
    fn a_robot_sent_on_as_it_stops_leaves_no_set_unconfirmed() {
        let (creep, still) = (VelocityCommand::new(0.29, 0.0), VelocityCommand::ZERO);
        let mut late = Vec::new();
        for stands in 1..=12u64 {
            let mut s = FieldSetSelector::new(creeping_and_fast());
            for _ in 0..=DEFAULT_CONFIRM_TIMEOUT_MS / 20 {
                s.step(&creep, None, 0.28, Some(1), 0, 20);
            }
            assert_eq!(s.requested(), Some(1));
            // The scanner reads the set asked for every 50 ms and its report reaches
            // the robot 100 ms after: 100 to 150 ms from a request to its confirmation.
            let mut read: Vec<(u64, Option<u8>)> = vec![(0, Some(1))];
            for tick in 0..60u64 {
                let now = tick * 20;
                let reported = read
                    .iter()
                    .rev()
                    .find(|(at, _)| *at + 100 <= now)
                    .map_or(Some(1), |(_, set)| *set);
                let standing = (1..=stands).contains(&tick);
                let (target, speed) = if standing {
                    (&still, 0.0)
                } else {
                    (&creep, 0.28)
                };
                s.step(target, None, speed, reported, 0, 20);
                if s.unconfirmed() {
                    late.push((stands * 20, now));
                    break;
                }
                if now % 50 < 20 {
                    read.push((now, s.requested()));
                }
            }
        }
        assert_eq!(late, [], "(stood ms, unconfirmed at ms)");
    }

    /// A scanner that follows no request is unconfirmed even while the request changes
    /// faster than any could be confirmed, once it has confirmed none for
    /// [`UNANSWERED_TIMEOUTS`] confirm timeouts.
    #[test]
    fn a_scanner_following_no_request_is_unconfirmed_however_the_request_changes() {
        let (creep, still) = (VelocityCommand::new(0.29, 0.0), VelocityCommand::ZERO);
        let mut s = FieldSetSelector::new(creeping_and_fast());
        for _ in 0..=DEFAULT_CONFIRM_TIMEOUT_MS / 20 {
            s.step(&creep, None, 0.28, Some(1), 0, 20);
        }
        let mut first = None;
        for tick in 1..60u64 {
            // Stop and go every 100 ms; the scanner stays in its reverse set, asked
            // for by neither.
            let (target, speed) = if (tick / 5) % 2 == 1 {
                (&still, 0.0)
            } else {
                (&creep, 0.28)
            };
            s.step(target, None, speed, Some(2), 0, 20);
            if s.unconfirmed() && first.is_none() {
                first = Some(tick * 20);
            }
        }
        let limit = DEFAULT_CONFIRM_TIMEOUT_MS * UNANSWERED_TIMEOUTS;
        assert!(
            first.is_some_and(|at| at > limit && at <= limit + 40),
            "unconfirmed at {first:?} ms"
        );
    }

    /// The seed models' ladder: standing 0, forward 1 and rotate 3 at the creep speed,
    /// reverse 2, and the fast forward rungs 5 (0.86 m/s · 0.8 m), 6 (1.23 · 1.3),
    /// 7 (1.52 · 1.8) and 4 (1.6 · 1.95), given out of order.
    fn ladder() -> FieldSetConfig {
        let sizing = FieldSizing {
            reaction_s: 0.3,
            brake_decel: 1.0,
            supplement_m: 0.15,
            obstacle_speed: 0.0,
            warning_reaction_s: 0.15,
            normal_decel: 0.5,
            normal_jerk: f64::INFINITY,
            speeding_accel: 0.0,
            creep_speed: 0.3,
            min_band_m: 0.3,
            max_reach_m: 10.0,
            max_warnings: 10,
        };
        let spec = |id, max_speed, protective_m, situations: &[Situation]| FieldSetSpec {
            set: FieldSet { id, max_speed },
            situations: situations.to_vec(),
            protective_m: Some(protective_m),
        };
        FieldSetConfig::new(
            &[
                spec(0, 0.3, 0.3, &[Situation::Standing]),
                spec(1, 0.3, 0.3, &[Situation::Forward]),
                spec(4, 1.6, 1.95, &[Situation::ForwardFast]),
                spec(6, 1.23, 1.3, &[Situation::ForwardFast]),
                spec(5, 0.86, 0.8, &[Situation::ForwardFast]),
                spec(7, 1.52, 1.8, &[Situation::ForwardFast]),
                spec(2, 0.5, 0.45, &[Situation::Reverse]),
                spec(3, 0.3, 0.3, &[Situation::Rotate]),
            ],
            Some(0.3),
            None,
            None,
        )
        .unwrap()
        .sized(&sizing)
        .unwrap()
    }

    #[test]
    fn fast_forward_sets_form_a_ladder_the_speed_picks_a_rung_of() {
        let c = ladder();
        let at = |v| c.set_at(&VelocityCommand::new(v, 0.0), None).unwrap().id;
        assert_eq!(
            [
                at(0.2),
                at(0.5),
                at(0.86),
                at(1.0),
                at(1.4),
                at(1.6),
                at(2.0)
            ],
            [1, 5, 5, 6, 7, 4, 4]
        );
        assert_eq!(
            c.set_for(Situation::ForwardFast).unwrap().id,
            4,
            "the top rung"
        );
        assert!(
            c.situations_of(6).eq([Situation::ForwardFast]),
            "every rung is drawn ahead"
        );

        let all = [
            Situation::Standing,
            Situation::Forward,
            Situation::Reverse,
            Situation::Rotate,
        ];
        let err = FieldSetConfig::new(
            &[
                spec(0, 0.3, &all),
                spec(1, 1.0, &[Situation::ForwardFast]),
                spec(2, 1.0, &[Situation::ForwardFast]),
            ],
            Some(0.3),
            None,
            None,
        )
        .unwrap_err();
        assert_eq!(err, FieldSetError::TierSpeedTwice(1, 2));
    }

    #[test]
    fn each_rung_above_the_first_slows_only_to_the_rung_below() {
        let c = ladder();
        let first = c.plan(5).unwrap();
        assert!(
            (first.speeds[0] - 0.3).abs() < 1e-12,
            "the first slows to creep"
        );
        assert!(first.switch_m.abs() < 1e-12);
        for (id, below) in [(6, 0.86), (7, 1.23), (4, 1.52)] {
            let plan = c.plan(id).unwrap();
            assert!(plan.warnings() > 0, "{id}");
            assert!((plan.speeds[0] - below).abs() < 1e-12, "{id}");
            assert!((plan.switch_m - below * 0.2).abs() < 1e-12, "{id}");
        }
        for (lower, upper) in [(1, 5), (5, 6), (6, 7), (7, 4)] {
            let edge = c.plan(upper).unwrap().bounds_m[0] + 0.15;
            assert!(
                c.plan(lower)
                    .unwrap()
                    .bounds_m
                    .iter()
                    .any(|&b| (b - edge).abs() < 1e-9 || b > edge),
                "{lower} looks past where {upper} changes down"
            );
        }
    }

    /// From standing with the room clear the robot climbs one rung per settled
    /// confirmation, never two at once.
    #[test]
    fn a_robot_climbs_the_ladder_one_rung_at_a_time() {
        let mut s = FieldSetSelector::new(ladder());
        let fast = VelocityCommand::new(1.5, 0.0);
        let (mut reported, mut asked) = (Some(0), Vec::new());
        for _ in 0..100 {
            s.step(&fast, None, 0.2, reported, 0, 20);
            if asked.last().copied() != s.requested() {
                asked.extend(s.requested());
            }
            reported = s.requested();
        }
        assert_eq!(asked, [1, 5, 6, 7]);
    }

    #[test]
    fn a_rung_whose_look_ahead_is_taken_is_not_left_for_the_next() {
        let c = ladder();
        let edge = c.plan(6).unwrap().bounds_m[0] + 0.15;
        let field = 1 + c
            .plan(5)
            .unwrap()
            .bounds_m
            .iter()
            .position(|&b| (b - edge).abs() < 1e-9 || b > edge)
            .unwrap();
        assert!(field > 1, "the look is not the nearest field");
        let look = 1u16 << (field - 1);
        let mut s = FieldSetSelector::new(c);
        let fast = VelocityCommand::new(1.5, 0.0);
        for _ in 0..30 {
            s.step(&fast, None, 0.8, Some(5), look, 20);
            assert_eq!(s.requested(), Some(5));
        }
        s.step(&fast, None, 0.8, Some(5), 0, 20);
        assert_eq!(s.requested(), Some(6), "the room clears: up one");
    }

    /// Slowing from the top rung to a stop, the robot leaves each rung as its speed
    /// passes the top of the one below, so the 1.95 m field is gone below 1.52 m/s
    /// rather than kept until the robot creeps; the speed is held for the set it slows to
    /// throughout. A breached nearest warning field drops one rung, waiting for the speed.
    #[test]
    fn slowing_down_the_robot_steps_down_the_ladder_as_its_speed_falls() {
        let mut s = FieldSetSelector::new(ladder());
        let top = VelocityCommand::new(1.6, 0.0);
        for _ in 0..20 {
            s.step(&top, None, 1.58, Some(4), 0, 20);
        }
        assert_eq!(s.requested(), Some(4));
        let slow = VelocityCommand::new(0.2, 0.0);
        let mut reported = Some(4);
        for (speed, rung) in [(1.55, 4), (1.5, 7), (1.2, 6), (0.84, 5), (0.28, 1)] {
            let cap = s.step(&slow, None, speed, reported, 0, 20);
            assert_eq!(s.requested(), Some(rung), "at {speed}");
            assert!(
                cap <= 0.3 - SHORTER_SET_MARGIN + 1e-12 || rung == 1,
                "{cap}"
            );
            reported = s.requested();
        }

        let mut s = FieldSetSelector::new(ladder());
        let fast = VelocityCommand::new(1.5, 0.0);
        for _ in 0..20 {
            s.step(&fast, None, 1.2, Some(6), 0, 20);
        }
        let cap = s.step(&fast, None, 1.2, Some(6), 0b1, 20);
        assert_eq!(s.requested(), Some(6), "too fast for the rung below yet");
        assert!((cap - (0.86 - SHORTER_SET_MARGIN)).abs() < 1e-12, "{cap}");
        s.step(&fast, None, 0.84, Some(6), 0b1, 20);
        assert_eq!(s.requested(), Some(5));
    }

    /// A body beside the path 1.2 m ahead of a robot's front is inside the top rung's
    /// protective field and outside the 0.86 m/s rung's.
    #[test]
    fn a_lower_rung_draws_a_shorter_protective_field() {
        use crate::field_outline::{Body, set_outline};
        use crate::types::Pose;
        let c = ladder();
        let body = Body {
            length_m: 1.45,
            width_m: 0.99,
        };
        let here = Pose {
            x: 0.0,
            y: 0.0,
            theta: 0.0,
        };
        let beside = body.at(&Pose {
            x: 0.5 * body.length_m + 1.2 + 0.5 * body.width_m,
            y: 0.6,
            theta: std::f64::consts::FRAC_PI_2,
        });
        let protective = |id| set_outline(&c, id, body, 0.3, &here).unwrap().protective;
        assert!(protective(4).iter().any(|r| r.overlaps(&beside)));
        assert!(!protective(5).iter().any(|r| r.overlaps(&beside)));
    }

    /// Slowing at 1.2 m/s² with the scanner taking its 200 ms to confirm, the seed
    /// ladder's 1.52 m/s rung is still drawn at 0.98 m/s, 0.40 m short of where the robot
    /// stands: 1.40 m past its body front, against the 0.3 m its sides are grown by.
    /// Slowing gently, the robot is farther back as each rung goes.
    #[test]
    fn a_robot_slowing_to_stand_reaches_ahead_by_the_rung_it_has_yet_to_leave() {
        let c = ladder();
        let hard = c.stand_reach_m(1.2).unwrap();
        let left: f64 = 1.23 - SHORTER_SET_MARGIN / 2.0 - 1.2 * 0.2;
        assert!((hard - (1.8 - left * left / 2.4)).abs() < 1e-12, "{hard}");
        assert!((hard - 1.40).abs() < 0.005, "{hard}");
        let gentle = c.stand_reach_m(0.5).unwrap();
        let left: f64 = 0.3 - SHORTER_SET_MARGIN / 2.0 - 0.5 * 0.2;
        assert!((gentle - (0.8 - left * left)).abs() < 1e-12, "{gentle}");
        // The reference seed tunes its robots to stand at 0.55 m/s², which keeps
        // the reach within its 0.81 m front margin; a touch harder would not.
        let tuned = c.stand_reach_m(0.55).unwrap();
        assert!(tuned <= 0.81 && tuned > 0.80, "{tuned}");
        assert!(c.stand_reach_m(0.56).unwrap() > 0.81);

        let two = creeping_and_fast().stand_reach_m(1.2).unwrap();
        assert!(
            two > 1.94 && two < 1.95,
            "a fast set over the creep set is kept nearly to standing: {two}"
        );

        let creep_only = FieldSetConfig::new(
            &[FieldSetSpec {
                set: FieldSet {
                    id: 1,
                    max_speed: 0.3,
                },
                situations: vec![
                    Situation::Standing,
                    Situation::Forward,
                    Situation::Reverse,
                    Situation::Rotate,
                ],
                protective_m: Some(0.25),
            }],
            None,
            None,
            None,
        )
        .unwrap();
        assert_eq!(
            creep_only.stand_reach_m(1.2),
            Some(0.25),
            "without a ladder, the forward set as drawn"
        );

        assert_eq!(config().stand_reach_m(1.2), None, "no protective lengths");
        for decel in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(c.stand_reach_m(decel), None, "{decel}");
        }
    }

    /// Driven tick by tick through the selector, slowing at 1.2 m/s² from 1.5 m/s to a
    /// stop while the scanner confirms each set as late as the confirm timeout allows,
    /// the protective field never reaches past where the robot comes to rest farther than
    /// [`FieldSetConfig::stand_reach_m`] says, and comes within a few ticks' slowing of it.
    #[test]
    fn the_stand_reach_bounds_what_the_selector_draws_slowing_to_stand() {
        const TICK_MS: u64 = 20;
        const TICK_S: f64 = 0.02;
        let decel = 1.2;
        let c = ladder();
        let bound = c.stand_reach_m(decel).unwrap();
        let mut s = FieldSetSelector::new(c.clone());
        let cruise = VelocityCommand::new(1.5, 0.0);
        let mut reported = Some(0);
        for _ in 0..100 {
            s.step(&cruise, None, 1.5, reported, 0, TICK_MS);
            reported = s.requested();
        }
        assert_eq!(reported, Some(7), "cruising on the 1.52 m/s rung");

        // The scanner reports each request this many ticks after it was made.
        let lag = usize::try_from(c.confirm_timeout_ms / TICK_MS).unwrap();
        let mut asked = std::collections::VecDeque::from(vec![reported; lag]);
        let (mut speed, mut at) = (1.5_f64, 0.0_f64);
        let mut drawn = Vec::new();
        while speed > 0.0 {
            let reported = asked.pop_front().flatten();
            s.step(
                &VelocityCommand::new(speed, 0.0),
                None,
                speed,
                reported,
                0,
                TICK_MS,
            );
            asked.push_back(s.requested());
            let protective = reported.and_then(|id| c.protective_of(id)).unwrap();
            drawn.push((at, protective));
            let next = decel.mul_add(-TICK_S, speed).max(0.0);
            at += 0.5 * (speed + next) * TICK_S;
            speed = next;
        }
        let reach = drawn
            .iter()
            .map(|&(x, protective)| protective - (at - x))
            .fold(f64::MIN, f64::max);
        assert!(reach <= bound + 1e-9, "{reach} past {bound}");
        assert!(reach > bound - 0.05, "{reach} well short of {bound}");
    }

    #[test]
    fn a_set_picked_by_speed_also_covers_what_the_robot_still_gains() {
        let c = ladder();
        let at = |linear, reach| {
            c.set_reaching(&VelocityCommand::new(linear, 0.0), None, reach)
                .map(|s| s.id)
        };
        assert_eq!(at(0.8, 0.8), Some(5));
        assert_eq!(at(0.8, 0.95), Some(6));
        assert_eq!(at(0.8, 1.55), Some(4));
        assert_eq!(at(0.8, 9.0), Some(4), "past the ladder: its top");
        assert_eq!(at(0.8, f64::NAN), Some(4), "no number: the top");
        assert_eq!(at(1.4, 0.5), Some(7), "never below the command's rung");
        assert_eq!(at(0.2, 0.25), Some(1));
        assert_eq!(at(0.2, 0.5), Some(5), "the creeping set climbs too");
        assert_eq!(at(-0.4, 0.9), Some(2), "off the ladder: unchanged");

        // Asked for while speeding up, the rung is left once the robot no longer gains.
        // The robot climbs from a rung it has settled in, its look-ahead clear.
        let mut s = FieldSetSelector::new(c);
        for _ in 0..50 {
            s.step(&VelocityCommand::new(0.8, 0.0), None, 0.75, Some(5), 0, 20);
        }
        assert_eq!(s.requested(), Some(5));
        s.set_still_gaining(0.2);
        s.step(&VelocityCommand::new(0.8, 0.0), None, 0.75, Some(5), 0, 20);
        assert_eq!(s.requested(), Some(6));
        s.set_still_gaining(0.0);
        s.step(&VelocityCommand::new(0.8, 0.0), None, 0.8, Some(6), 0, 20);
        assert_eq!(s.requested(), Some(5));
    }
}
