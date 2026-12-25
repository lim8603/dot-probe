//! Drive limits a robot model keeps with what it carries.
//!
//! Every motion axis takes the lowest of its sources: the model's hardware
//! ceiling, the site's tuning of its empty profile, that profile scaled to the
//! gross mass, and what the carried payload declares. A payload never raises a
//! limit — a declaration looser than the robot's own does nothing.
//!
//! What a payload declares for an axis is, first found wins: the (robot model ×
//! payload) pair override, then a number a person pinned on the payload, then
//! the lowest of its tags' presets and of what physics allows it — tipping the
//! robot over with it, tipping it over on the deck, sliding it off. Tags are
//! site master data, not a closed vocabulary; each one's presets apply live to
//! every payload carrying it.
//!
//! Each limit names the source that set it, so a screen and the robot show the
//! same number for the same reason. The robot and the console run this one
//! function so they cannot disagree. Battery, localisation and safety-grade
//! limits are the robot's own and narrow the result further at run time.
//! See ADR-099.

use probe_math::float;
use serde::{Deserialize, Serialize};

/// Standard gravity, m/s².
const G_MPS2: f64 = 9.806_65;

/// The share of a theoretical tipping or sliding limit a robot model drives by
/// when its master data names none. Half: a load's centre of gravity is often
/// only taken as half its height, the largest error the margin has to cover,
/// and half still leaves an ordinary load's limit far above how hard a robot
/// turns — only a tall load is slowed by it. See ADR-099.
pub const DEFAULT_STABILITY_MARGIN: f64 = 0.5;

/// A motion axis a load can limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    Speed,
    Accel,
    Decel,
    AngularAccel,
    LateralAccel,
    Jerk,
    LateralJerk,
}

impl Axis {
    pub const ALL: [Self; 7] = [
        Self::Speed,
        Self::Accel,
        Self::Decel,
        Self::AngularAccel,
        Self::LateralAccel,
        Self::Jerk,
        Self::LateralJerk,
    ];

    /// Field name, as the JSON and an error carry it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Speed => "speed_mps",
            Self::Accel => "accel_mps2",
            Self::Decel => "decel_mps2",
            Self::AngularAccel => "angular_accel_radps2",
            Self::LateralAccel => "lateral_accel_mps2",
            Self::Jerk => "jerk_mps3",
            Self::LateralJerk => "lateral_jerk_mps3",
        }
    }

    /// Axes a drive's force or torque bounds, so a heavier robot gets less of
    /// them: `a = a_empty × M / (M + m)`. Top speed is the motors' turning
    /// rate; lateral acceleration and jerk are the load's to bound.
    #[must_use]
    pub const fn scales_with_mass(self) -> bool {
        matches!(self, Self::Accel | Self::Decel | Self::AngularAccel)
    }
}

/// One value per [`Axis`].
///
/// `decel_mps2` is normal deceleration only: emergency and safety stops are
/// never bounded by a load. `jerk_mps3` is along the path; `lateral_jerk_mps3`
/// has no envelope field of its own — the robot turns it into an angular
/// acceleration cap for the curve speed it drives.
///
/// Unknown keys are refused: a misspelt axis would otherwise read as no limit
/// and the number a person entered would silently do nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Axes<T> {
    pub speed_mps: T,
    pub accel_mps2: T,
    pub decel_mps2: T,
    pub angular_accel_radps2: T,
    pub lateral_accel_mps2: T,
    pub jerk_mps3: T,
    pub lateral_jerk_mps3: T,
}

impl<T> Axes<T> {
    #[must_use]
    pub fn from_fn(mut f: impl FnMut(Axis) -> T) -> Self {
        Self {
            speed_mps: f(Axis::Speed),
            accel_mps2: f(Axis::Accel),
            decel_mps2: f(Axis::Decel),
            angular_accel_radps2: f(Axis::AngularAccel),
            lateral_accel_mps2: f(Axis::LateralAccel),
            jerk_mps3: f(Axis::Jerk),
            lateral_jerk_mps3: f(Axis::LateralJerk),
        }
    }

    #[must_use]
    pub const fn get(&self, axis: Axis) -> &T {
        match axis {
            Axis::Speed => &self.speed_mps,
            Axis::Accel => &self.accel_mps2,
            Axis::Decel => &self.decel_mps2,
            Axis::AngularAccel => &self.angular_accel_radps2,
            Axis::LateralAccel => &self.lateral_accel_mps2,
            Axis::Jerk => &self.jerk_mps3,
            Axis::LateralJerk => &self.lateral_jerk_mps3,
        }
    }

    pub const fn get_mut(&mut self, axis: Axis) -> &mut T {
        match axis {
            Axis::Speed => &mut self.speed_mps,
            Axis::Accel => &mut self.accel_mps2,
            Axis::Decel => &mut self.decel_mps2,
            Axis::AngularAccel => &mut self.angular_accel_radps2,
            Axis::LateralAccel => &mut self.lateral_accel_mps2,
            Axis::Jerk => &mut self.jerk_mps3,
            Axis::LateralJerk => &mut self.lateral_jerk_mps3,
        }
    }
}

/// A speed range a payload shakes in when held there. The robot does not
/// cruise inside it and crosses it at no less than `min_accel_mps2`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VibrationBand {
    pub low_mps: f64,
    pub high_mps: f64,
    pub min_accel_mps2: f64,
}

/// Limits and vibration bands declared at one place: a pair override, a
/// payload's pinned numbers, or a tag's presets. `None` on an axis = this place
/// says nothing about it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Declared {
    pub limits: Axes<Option<f64>>,
    pub bands: Vec<VibrationBand>,
}

impl Declared {
    /// Refuses a limit that is not finite and above zero, or a band that is
    /// not `0 ≤ low < high` crossed above zero, naming it after `at`.
    ///
    /// # Errors
    /// The first value that is not a limit or a band.
    pub fn check(&self, at: &str) -> Result<(), DriveLimitsError> {
        check_limits(&self.limits, at)?;
        for band in &self.bands {
            let valid = band.low_mps.is_finite()
                && band.high_mps.is_finite()
                && band.min_accel_mps2.is_finite()
                && band.low_mps >= 0.0
                && band.low_mps < band.high_mps
                && band.min_accel_mps2 > 0.0;
            if !valid {
                return Err(DriveLimitsError::Band {
                    at: at.into(),
                    low_mps: band.low_mps,
                    high_mps: band.high_mps,
                    min_accel_mps2: band.min_accel_mps2,
                });
            }
        }
        Ok(())
    }
}

/// A site-made tag with its presets.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Tag {
    pub name: String,
    pub declared: Declared,
    /// Static friction between a load carrying the tag and the deck: what
    /// sliding is worked out from. The lowest of a load's tags applies.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub friction: Option<f64>,
}

/// A payload type as one robot model carries it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LoadLimits {
    /// The payload type's name, carried into [`Source`] so a screen can say
    /// which of several loads set a limit.
    pub payload: String,
    /// `None` = not recorded: weighs as the model's rated payload.
    pub weight_kg: Option<f64>,
    /// The (robot model × payload) override. It is that model's own judgement
    /// of the load, so it also stands in for the gross-mass scaling on the axes
    /// it sets.
    pub pair: Declared,
    pub pinned: Declared,
    pub tags: Vec<Tag>,
    /// Outer size, mm. The load's own tipping and the reach of its farthest
    /// corner are worked out from them; `None` = not recorded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub length_mm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width_mm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height_mm: Option<f64>,
    /// Centre of gravity above the load's base, mm; `None` = half its height,
    /// an evenly filled load.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cog_height_mm: Option<f64>,
}

/// What a robot model brings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RobotModelLimits {
    /// What the model can do at all; tuning and loads cannot exceed it.
    pub hardware: Axes<Option<f64>>,
    /// The site's empty profile, tuned below the hardware.
    pub tuned: Axes<Option<f64>>,
    /// Body mass without a load. `None` = gross-mass scaling cannot be worked
    /// out and is left out.
    pub body_mass_kg: Option<f64>,
    pub max_payload_kg: Option<f64>,
    /// Track between the outermost supporting wheels, mm: how wide a base the
    /// robot and its load stand on sideways.
    pub support_width_mm: Option<f64>,
    /// Height of the surface a load sits on, mm.
    pub deck_height_mm: Option<f64>,
    /// Height of the empty body's centre of gravity, mm.
    pub body_cog_height_mm: Option<f64>,
    /// Share of the theoretical tipping and sliding limits to drive by, above
    /// zero and at most one; `None` = [`DEFAULT_STABILITY_MARGIN`]. It covers
    /// floor bumps and slope, a centre of gravity taken as half a load's
    /// height, and the peak a path's tracking adds to the planned value.
    pub stability_margin: Option<f64>,
}

/// What the robot carries.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "loads", rename_all = "snake_case")]
pub enum Carried {
    #[default]
    Empty,
    /// Known payloads, one entry per load on board.
    Loads(Vec<LoadLimits>),
    /// Something is on board but not which payload — every payload the robot
    /// may carry, of which the strictest value per axis applies at the rated
    /// payload mass.
    Unidentified(Vec<LoadLimits>),
}

/// Where a limit came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Source {
    Hardware,
    SiteTuning,
    GrossMass,
    Pair {
        payload: String,
    },
    Pinned {
        payload: String,
    },
    Tag {
        payload: String,
        tag: String,
    },
    /// What physics allows the load, already within the model's margin.
    Calculated {
        payload: String,
        rule: Rule,
    },
}

/// The physical rule a calculated limit comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rule {
    /// The robot tipping over sideways with its load.
    VehicleTipping,
    /// The load tipping over on the deck.
    LoadTipping,
    /// The load sliding on the deck.
    Sliding,
}

/// One axis's limit and what set it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Limit {
    pub value: f64,
    pub source: Source,
}

/// The load mass gross-mass scaling used.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "kg", rename_all = "snake_case")]
pub enum LoadMass {
    Known(f64),
    /// A load's weight is not recorded, or which load is not known, so the
    /// load counts as the rated payload — the heaviest it may truly be.
    AssumedRated(f64),
    /// A load's weight is not recorded and the model has no rated payload.
    Unknown,
}

/// The limits a robot model drives by with what it carries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DriveLimits {
    /// `None` = no source limits that axis.
    pub axes: Axes<Option<Limit>>,
    /// The bands of every load, overlapping ones merged, low to high.
    pub bands: Vec<VibrationBand>,
    pub load_mass: LoadMass,
}

/// A declared number that cannot be a limit, mass or band.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum DriveLimitsError {
    #[error("{at}: {value} is not a limit; it must be finite and above zero")]
    Limit { at: String, value: f64 },
    #[error("{at}: {value} kg is not a mass; it must be finite and not negative")]
    Mass { at: String, value: f64 },
    #[error("{at}: {value} mm is not a length; it must be finite and above zero")]
    Length { at: String, value: f64 },
    #[error("{at}: {value} is not a margin; it must be above zero and at most 1")]
    Margin { at: String, value: f64 },
    #[error("{at}: {value} is not a friction coefficient; it must be finite and above zero")]
    Friction { at: String, value: f64 },
    #[error(
        "{at}: {low_mps}–{high_mps} m/s crossed at {min_accel_mps2} m/s² is not a vibration band; \
         it needs 0 ≤ low < high and a crossing acceleration above zero"
    )]
    Band {
        at: String,
        low_mps: f64,
        high_mps: f64,
        min_accel_mps2: f64,
    },
}

/// The limits `robot` drives by carrying `carried`.
///
/// # Errors
/// Fails on the first declared value that is not a limit (finite, above zero),
/// a mass (finite, not negative) or a band, naming where it was declared.
///
/// Policy TP-16.
pub fn drive_limits(
    robot: &RobotModelLimits,
    carried: &Carried,
) -> Result<DriveLimits, DriveLimitsError> {
    check_robot(robot)?;
    let (loads, identified) = match carried {
        Carried::Empty => (&[][..], true),
        Carried::Loads(loads) => (loads.as_slice(), true),
        Carried::Unidentified(candidates) => (candidates.as_slice(), false),
    };
    for load in loads {
        check_load(load)?;
    }

    let load_mass = load_mass(robot, loads, identified);
    let gross_ratio = match (robot.body_mass_kg, load_mass) {
        (Some(body), LoadMass::Known(m) | LoadMass::AssumedRated(m)) if m > 0.0 => {
            Some(body / (body + m))
        }
        _ => None,
    };

    let calculated = calculated(robot, loads, identified);
    let axes = Axes::from_fn(|axis| {
        let hardware = *robot.hardware.get(axis);
        let tuned = *robot.tuned.get(axis);
        let from_load = loads
            .iter()
            .zip(&calculated)
            .filter_map(|(load, calculated)| load_limit(load, axis, calculated.get(axis).clone()))
            .reduce(|a, b| if b.value < a.value { b } else { a });
        let pair_set = from_load
            .as_ref()
            .is_some_and(|l| matches!(l.source, Source::Pair { .. }));
        let gross = gross_ratio
            .filter(|_| axis.scales_with_mass() && !pair_set)
            .and_then(|ratio| lowest([hardware, tuned]).map(|empty| empty * ratio));

        // Earlier sources win a tie, so an equal load number does not claim
        // a limit the robot already had.
        [
            hardware.map(|value| Limit {
                value,
                source: Source::Hardware,
            }),
            tuned.map(|value| Limit {
                value,
                source: Source::SiteTuning,
            }),
            gross.map(|value| Limit {
                value,
                source: Source::GrossMass,
            }),
            from_load,
        ]
        .into_iter()
        .flatten()
        .reduce(|a, b| if b.value < a.value { b } else { a })
    });

    let bands = merge_bands(loads.iter().flat_map(load_bands).collect());
    Ok(DriveLimits {
        axes,
        bands,
        load_mass,
    })
}

fn lowest(values: impl IntoIterator<Item = Option<f64>>) -> Option<f64> {
    values.into_iter().flatten().reduce(f64::min)
}

/// The load mass: the sum of known weights, raised to the rated payload when a
/// weight or the load itself is not known. A load past the rating is refused
/// elsewhere, so the rating is the most an unknown load can truly weigh.
///
/// An unidentified load with no candidates is still a load: the robot's settings
/// may declare no payload it can carry, and the rating then stands for it all
/// the same.
fn load_mass(robot: &RobotModelLimits, loads: &[LoadLimits], identified: bool) -> LoadMass {
    if identified && loads.is_empty() {
        return LoadMass::Known(0.0);
    }
    let known: f64 = loads.iter().filter_map(|l| l.weight_kg).sum();
    let all_known = loads.iter().all(|l| l.weight_kg.is_some());
    if identified && all_known {
        return LoadMass::Known(known);
    }
    if identified {
        return robot.max_payload_kg.map_or(LoadMass::Unknown, |rated| {
            LoadMass::AssumedRated(rated.max(known))
        });
    }
    // Unidentified: the rating, or without one the heaviest candidate when
    // every candidate's weight is known.
    match robot.max_payload_kg {
        Some(rated) => LoadMass::AssumedRated(rated),
        None if all_known && !loads.is_empty() => {
            LoadMass::AssumedRated(loads.iter().filter_map(|l| l.weight_kg).fold(0.0, f64::max))
        }
        None => LoadMass::Unknown,
    }
}

/// What one load declares for `axis`: the pair override, else the pinned
/// number, else the lowest of its tag presets and `calculated`.
fn load_limit(load: &LoadLimits, axis: Axis, calculated: Option<Limit>) -> Option<Limit> {
    if let Some(value) = *load.pair.limits.get(axis) {
        return Some(Limit {
            value,
            source: Source::Pair {
                payload: load.payload.clone(),
            },
        });
    }
    if let Some(value) = *load.pinned.limits.get(axis) {
        return Some(Limit {
            value,
            source: Source::Pinned {
                payload: load.payload.clone(),
            },
        });
    }
    load.tags
        .iter()
        .filter_map(|tag| {
            tag.declared.limits.get(axis).map(|value| Limit {
                value,
                source: Source::Tag {
                    payload: load.payload.clone(),
                    tag: tag.name.clone(),
                },
            })
        })
        .chain(calculated)
        .reduce(|a, b| if b.value < a.value { b } else { a })
}

/// A horizontal acceleration a physical rule allows a load.
#[derive(Debug, Clone)]
struct Bound {
    accel_mps2: f64,
    rule: Rule,
    payload: String,
}

/// What physics allows each load, per axis, already within the model's margin.
///
/// The load's own tipping and sliding bound acceleration, braking and lateral
/// acceleration; tipping the robot over bounds lateral acceleration. Each also
/// bounds angular acceleration so the load's farthest corner keeps to it, the
/// load taken as sitting at the middle of the deck. Identified loads tip the
/// robot together; an unidentified load's candidates are each judged as the one
/// aboard.
fn calculated(
    robot: &RobotModelLimits,
    loads: &[LoadLimits],
    identified: bool,
) -> Vec<Axes<Option<Limit>>> {
    let margin = robot.stability_margin.unwrap_or(DEFAULT_STABILITY_MARGIN);
    let together = if identified {
        vehicle_tipping(robot, loads, margin, true)
    } else {
        None
    };
    loads
        .iter()
        .map(|load| {
            let vehicle = if identified {
                together.clone()
            } else {
                vehicle_tipping(robot, std::slice::from_ref(load), margin, false)
            };
            let corner_m = load
                .length_mm
                .zip(load.width_mm)
                .map(|(length, width)| float::hypot(length, width) / 2.0 / 1000.0);
            let mut axes = Axes::<Option<Limit>>::default();
            let mut keep = |axis: Axis, value: f64, bound: &Bound| {
                let slot = axes.get_mut(axis);
                if slot.as_ref().is_none_or(|held| value < held.value) {
                    *slot = Some(Limit {
                        value,
                        source: Source::Calculated {
                            payload: bound.payload.clone(),
                            rule: bound.rule,
                        },
                    });
                }
            };
            for bound in [load_tipping(load, margin), sliding(load, margin)]
                .into_iter()
                .flatten()
            {
                for axis in [Axis::Accel, Axis::Decel, Axis::LateralAccel] {
                    keep(axis, bound.accel_mps2, &bound);
                }
                if let Some(corner_m) = corner_m {
                    keep(Axis::AngularAccel, bound.accel_mps2 / corner_m, &bound);
                }
            }
            if let Some(bound) = vehicle {
                keep(Axis::LateralAccel, bound.accel_mps2, &bound);
                if let Some(corner_m) = corner_m {
                    keep(Axis::AngularAccel, bound.accel_mps2 / corner_m, &bound);
                }
            }
            axes
        })
        .collect()
}

/// A load's centre of gravity above its base, mm.
fn load_cog_mm(load: &LoadLimits) -> Option<f64> {
    load.cog_height_mm.or(load.height_mm.map(|h| h / 2.0))
}

/// The lateral acceleration the robot takes `loads` round at before it tips
/// over sideways: `g × (support width / 2) ÷ combined centre of gravity height ×
/// margin`.
///
/// `weighed` combines the centres of gravity by mass when every mass is known.
/// Otherwise the higher of the body's and the highest load's is taken: assuming
/// a heavier load is not always the safe side, since a load sitting lower than
/// the body lowers the combined height the heavier it is. `None` when the model
/// or a load lacks a height this needs.
fn vehicle_tipping(
    robot: &RobotModelLimits,
    loads: &[LoadLimits],
    margin: f64,
    weighed: bool,
) -> Option<Bound> {
    let width = robot.support_width_mm?;
    let deck = robot.deck_height_mm?;
    let body = robot.body_cog_height_mm?;
    let heights: Vec<f64> = loads
        .iter()
        .map(|load| load_cog_mm(load).map(|h| deck + h))
        .collect::<Option<_>>()?;
    let (top, highest) = heights
        .iter()
        .copied()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(&b.1))?;
    let weights: Option<Vec<f64>> = loads.iter().map(|l| l.weight_kg).collect();
    let combined = match (weighed, robot.body_mass_kg, weights) {
        (true, Some(body_mass), Some(weights)) => {
            let total: f64 = body_mass + weights.iter().sum::<f64>();
            let moment: f64 = body_mass * body
                + weights
                    .iter()
                    .zip(&heights)
                    .map(|(m, h)| m * h)
                    .sum::<f64>();
            moment / total
        }
        _ => body.max(highest),
    };
    Some(Bound {
        accel_mps2: G_MPS2 * (width / 2.0) / combined * margin,
        rule: Rule::VehicleTipping,
        payload: loads[top].payload.clone(),
    })
}

/// The acceleration a load takes before it tips over on the deck:
/// `g × (base / 2) ÷ its centre of gravity height × margin`, its base the
/// narrower of its length and width — which way it sits on the deck is not
/// known.
fn load_tipping(load: &LoadLimits, margin: f64) -> Option<Bound> {
    let base = load.length_mm?.min(load.width_mm?);
    let cog = load_cog_mm(load)?;
    Some(Bound {
        accel_mps2: G_MPS2 * (base / 2.0) / cog * margin,
        rule: Rule::LoadTipping,
        payload: load.payload.clone(),
    })
}

/// The acceleration a load takes before it slides on the deck: `μ × g ×
/// margin`, μ the lowest friction its tags give.
fn sliding(load: &LoadLimits, margin: f64) -> Option<Bound> {
    let friction = load
        .tags
        .iter()
        .filter_map(|tag| tag.friction)
        .reduce(f64::min)?;
    Some(Bound {
        accel_mps2: friction * G_MPS2 * margin,
        rule: Rule::Sliding,
        payload: load.payload.clone(),
    })
}

/// One load's bands, by the same precedence as its limits: the pair's, else the
/// pinned ones, else every tag's.
fn load_bands(load: &LoadLimits) -> Vec<VibrationBand> {
    if !load.pair.bands.is_empty() {
        return load.pair.bands.clone();
    }
    if !load.pinned.bands.is_empty() {
        return load.pinned.bands.clone();
    }
    load.tags
        .iter()
        .flat_map(|t| t.declared.bands.iter().copied())
        .collect()
}

/// Overlapping or touching bands become one, crossed at the higher of their
/// crossing accelerations.
#[must_use]
pub fn merge_bands(mut bands: Vec<VibrationBand>) -> Vec<VibrationBand> {
    bands.sort_by(|a, b| a.low_mps.total_cmp(&b.low_mps));
    let mut merged: Vec<VibrationBand> = Vec::with_capacity(bands.len());
    for band in bands {
        match merged.last_mut() {
            Some(last) if band.low_mps <= last.high_mps => {
                last.high_mps = last.high_mps.max(band.high_mps);
                last.min_accel_mps2 = last.min_accel_mps2.max(band.min_accel_mps2);
            }
            _ => merged.push(band),
        }
    }
    merged
}

fn check_robot(robot: &RobotModelLimits) -> Result<(), DriveLimitsError> {
    check_limits(&robot.hardware, "robot hardware")?;
    check_limits(&robot.tuned, "robot tuning")?;
    check_length(robot.support_width_mm, "robot support_width_mm")?;
    check_length(robot.body_cog_height_mm, "robot body_cog_height_mm")?;
    if let Some(value) = robot.deck_height_mm
        && !(value.is_finite() && value >= 0.0)
    {
        return Err(DriveLimitsError::Length {
            at: "robot deck_height_mm".into(),
            value,
        });
    }
    if let Some(value) = robot.stability_margin
        && !(value > 0.0 && value <= 1.0)
    {
        return Err(DriveLimitsError::Margin {
            at: "robot stability_margin".into(),
            value,
        });
    }
    if let Some(value) = robot.body_mass_kg
        && !(value.is_finite() && value > 0.0)
    {
        return Err(DriveLimitsError::Mass {
            at: "robot body_mass_kg".into(),
            value,
        });
    }
    check_mass(robot.max_payload_kg, "robot max_payload_kg")
}

fn check_load(load: &LoadLimits) -> Result<(), DriveLimitsError> {
    let at = format!("payload '{}'", load.payload);
    check_mass(load.weight_kg, &format!("{at} weight_kg"))?;
    check_length(load.length_mm, &format!("{at} length_mm"))?;
    check_length(load.width_mm, &format!("{at} width_mm"))?;
    check_length(load.height_mm, &format!("{at} height_mm"))?;
    check_length(load.cog_height_mm, &format!("{at} cog_height_mm"))?;
    load.pair.check(&format!("{at} pair"))?;
    load.pinned.check(&format!("{at} pinned"))?;
    for tag in &load.tags {
        let at = format!("{at} tag '{}'", tag.name);
        tag.declared.check(&at)?;
        if let Some(value) = tag.friction
            && !(value.is_finite() && value > 0.0)
        {
            return Err(DriveLimitsError::Friction {
                at: format!("{at} friction"),
                value,
            });
        }
    }
    Ok(())
}

fn check_length(value: Option<f64>, at: &str) -> Result<(), DriveLimitsError> {
    match value {
        Some(value) if !(value.is_finite() && value > 0.0) => Err(DriveLimitsError::Length {
            at: at.into(),
            value,
        }),
        _ => Ok(()),
    }
}

fn check_mass(value: Option<f64>, at: &str) -> Result<(), DriveLimitsError> {
    match value {
        Some(value) if !(value.is_finite() && value >= 0.0) => Err(DriveLimitsError::Mass {
            at: at.into(),
            value,
        }),
        _ => Ok(()),
    }
}

/// Refuses a limit that is not finite and above zero, naming it after `at`.
///
/// # Errors
/// The first axis whose value is not a limit.
pub fn check_limits(axes: &Axes<Option<f64>>, at: &str) -> Result<(), DriveLimitsError> {
    for axis in Axis::ALL {
        if let Some(value) = *axes.get(axis)
            && !(value.is_finite() && value > 0.0)
        {
            return Err(DriveLimitsError::Limit {
                at: format!("{at} {}", axis.name()),
                value,
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn axes(f: impl Fn(Axis) -> Option<f64>) -> Axes<Option<f64>> {
        Axes::from_fn(f)
    }

    fn only(axis: Axis, value: f64) -> Axes<Option<f64>> {
        axes(|a| (a == axis).then_some(value))
    }

    fn robot() -> RobotModelLimits {
        RobotModelLimits {
            hardware: axes(|a| match a {
                Axis::Speed => Some(2.0),
                Axis::Accel => Some(1.2),
                Axis::Decel => Some(1.5),
                Axis::AngularAccel => Some(2.4),
                _ => None,
            }),
            tuned: axes(|a| match a {
                Axis::Speed => Some(1.5),
                Axis::Accel => Some(0.9),
                _ => None,
            }),
            body_mass_kg: Some(100.0),
            max_payload_kg: Some(200.0),
            ..RobotModelLimits::default()
        }
    }

    fn load(name: &str, weight_kg: Option<f64>) -> LoadLimits {
        LoadLimits {
            payload: name.into(),
            weight_kg,
            ..LoadLimits::default()
        }
    }

    fn tag(name: &str, limits: Axes<Option<f64>>) -> Tag {
        Tag {
            name: name.into(),
            declared: Declared {
                limits,
                bands: vec![],
            },
            friction: None,
        }
    }

    fn band(low_mps: f64, high_mps: f64, min_accel_mps2: f64) -> VibrationBand {
        VibrationBand {
            low_mps,
            high_mps,
            min_accel_mps2,
        }
    }

    fn limit(limits: &DriveLimits, axis: Axis) -> (f64, Source) {
        let l = limits.axes.get(axis).clone().expect("axis is limited");
        (l.value, l.source)
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-12
    }

    #[test]
    fn empty_robot_drives_by_its_tuning_under_its_hardware() {
        let limits = drive_limits(&robot(), &Carried::Empty).unwrap();
        assert_eq!(limit(&limits, Axis::Speed), (1.5, Source::SiteTuning));
        assert_eq!(limit(&limits, Axis::Accel), (0.9, Source::SiteTuning));
        assert_eq!(limit(&limits, Axis::Decel), (1.5, Source::Hardware));
        assert!(limits.axes.lateral_accel_mps2.is_none());
        assert_eq!(limits.load_mass, LoadMass::Known(0.0));
    }

    #[test]
    fn tuning_above_the_hardware_does_nothing() {
        let mut r = robot();
        r.tuned.speed_mps = Some(3.0);
        let limits = drive_limits(&r, &Carried::Empty).unwrap();
        assert_eq!(limit(&limits, Axis::Speed), (2.0, Source::Hardware));
    }

    #[test]
    fn gross_mass_scales_force_axes_only() {
        // M 100 kg + m 50 kg: a force axis keeps 100 / 150 of its empty value.
        let carried = Carried::Loads(vec![load("box", Some(50.0))]);
        let limits = drive_limits(&robot(), &carried).unwrap();
        let (accel, source) = limit(&limits, Axis::Accel);
        assert!(close(accel, 0.9 * 100.0 / 150.0));
        assert_eq!(source, Source::GrossMass);
        assert!(close(limit(&limits, Axis::Decel).0, 1.0));
        assert!(close(
            limit(&limits, Axis::AngularAccel).0,
            2.4 * 100.0 / 150.0
        ));
        assert_eq!(limit(&limits, Axis::Speed), (1.5, Source::SiteTuning));
        assert_eq!(limits.load_mass, LoadMass::Known(50.0));
    }

    #[test]
    fn a_looser_payload_number_never_raises_a_limit() {
        let mut l = load("box", Some(0.0));
        l.pinned.limits = only(Axis::Speed, 1.8);
        let limits = drive_limits(&robot(), &Carried::Loads(vec![l])).unwrap();
        assert_eq!(limit(&limits, Axis::Speed), (1.5, Source::SiteTuning));
    }

    #[test]
    fn pair_beats_pinned_beats_the_lowest_tag() {
        let mut l = load("glass", Some(0.0));
        l.tags = vec![
            tag("fragile", only(Axis::Speed, 1.0)),
            tag("liquid", only(Axis::Speed, 0.8)),
        ];
        let tags_only = drive_limits(&robot(), &Carried::Loads(vec![l.clone()])).unwrap();
        assert_eq!(
            limit(&tags_only, Axis::Speed),
            (
                0.8,
                Source::Tag {
                    payload: "glass".into(),
                    tag: "liquid".into()
                }
            )
        );

        // A pinned number stands even above a tag preset: a person fixed it.
        l.pinned.limits = only(Axis::Speed, 1.2);
        let pinned = drive_limits(&robot(), &Carried::Loads(vec![l.clone()])).unwrap();
        assert_eq!(
            limit(&pinned, Axis::Speed),
            (
                1.2,
                Source::Pinned {
                    payload: "glass".into()
                }
            )
        );

        l.pair.limits = only(Axis::Speed, 1.1);
        let pair = drive_limits(&robot(), &Carried::Loads(vec![l])).unwrap();
        assert_eq!(
            limit(&pair, Axis::Speed),
            (
                1.1,
                Source::Pair {
                    payload: "glass".into()
                }
            )
        );
    }

    #[test]
    fn a_pair_number_replaces_gross_mass_scaling_but_not_the_hardware() {
        // Gross mass alone would hold accel to 0.6; the model's own number for
        // this load is 0.8 and stands, still under hardware 1.2 and tuning 0.9.
        let mut l = load("box", Some(50.0));
        l.pair.limits = only(Axis::Accel, 0.8);
        let limits = drive_limits(&robot(), &Carried::Loads(vec![l.clone()])).unwrap();
        assert_eq!(
            limit(&limits, Axis::Accel),
            (
                0.8,
                Source::Pair {
                    payload: "box".into()
                }
            )
        );
        // Axes the pair leaves alone still scale.
        assert!(close(limit(&limits, Axis::Decel).0, 1.0));

        l.pair.limits = only(Axis::Accel, 1.1);
        let limits = drive_limits(&robot(), &Carried::Loads(vec![l])).unwrap();
        assert_eq!(limit(&limits, Axis::Accel), (0.9, Source::SiteTuning));
    }

    #[test]
    fn several_loads_add_their_mass_and_take_the_lowest_number() {
        let mut a = load("a", Some(30.0));
        a.pinned.limits = only(Axis::LateralAccel, 1.0);
        let mut b = load("b", Some(20.0));
        b.pinned.limits = only(Axis::LateralAccel, 0.7);
        let limits = drive_limits(&robot(), &Carried::Loads(vec![a, b])).unwrap();
        assert_eq!(limits.load_mass, LoadMass::Known(50.0));
        assert_eq!(
            limit(&limits, Axis::LateralAccel),
            (
                0.7,
                Source::Pinned {
                    payload: "b".into()
                }
            )
        );
    }

    #[test]
    fn an_unweighed_load_weighs_as_the_rated_payload() {
        let carried = Carried::Loads(vec![load("a", Some(30.0)), load("b", None)]);
        let limits = drive_limits(&robot(), &carried).unwrap();
        assert_eq!(limits.load_mass, LoadMass::AssumedRated(200.0));
        assert!(close(limit(&limits, Axis::Accel).0, 0.9 * 100.0 / 300.0));

        // Known weights past the rating are not lowered to it.
        let carried = Carried::Loads(vec![load("a", Some(250.0)), load("b", None)]);
        let limits = drive_limits(&robot(), &carried).unwrap();
        assert_eq!(limits.load_mass, LoadMass::AssumedRated(250.0));

        let mut unrated = robot();
        unrated.max_payload_kg = None;
        let limits = drive_limits(&unrated, &Carried::Loads(vec![load("b", None)])).unwrap();
        assert_eq!(limits.load_mass, LoadMass::Unknown);
        assert_eq!(limit(&limits, Axis::Accel), (0.9, Source::SiteTuning));
    }

    #[test]
    fn an_unidentified_load_takes_the_strictest_candidate_at_the_rating() {
        let mut a = load("a", Some(10.0));
        a.pinned.limits = only(Axis::Speed, 1.0);
        let mut b = load("b", Some(5.0));
        b.tags = vec![tag("liquid", only(Axis::Speed, 0.6))];
        b.pinned.bands = vec![band(0.3, 0.5, 0.4)];
        let limits = drive_limits(&robot(), &Carried::Unidentified(vec![a.clone(), b])).unwrap();
        assert_eq!(limits.load_mass, LoadMass::AssumedRated(200.0));
        assert_eq!(
            limit(&limits, Axis::Speed),
            (
                0.6,
                Source::Tag {
                    payload: "b".into(),
                    tag: "liquid".into()
                }
            )
        );
        assert_eq!(limits.bands, vec![band(0.3, 0.5, 0.4)]);

        let mut unrated = robot();
        unrated.max_payload_kg = None;
        let limits = drive_limits(
            &unrated,
            &Carried::Unidentified(vec![a, load("c", Some(40.0))]),
        )
        .unwrap();
        assert_eq!(limits.load_mass, LoadMass::AssumedRated(40.0));
    }

    /// No payload declared for the robot leaves an unidentified load at the
    /// rating, slowing what the gross mass scales, not at no mass at all.
    #[test]
    fn an_unidentified_load_with_no_candidates_still_weighs_the_rating() {
        let rated = robot();
        let rating = rated.max_payload_kg.expect("rated");
        let limits = drive_limits(&rated, &Carried::Unidentified(vec![])).unwrap();
        assert_eq!(limits.load_mass, LoadMass::AssumedRated(rating));
        let empty = drive_limits(&rated, &Carried::Empty).unwrap();
        assert_eq!(empty.load_mass, LoadMass::Known(0.0));
        let (laden, _) = limit(&limits, Axis::Accel);
        let (bare, _) = limit(&empty, Axis::Accel);
        assert!(laden < bare, "{laden} {bare}");

        let mut unrated = robot();
        unrated.max_payload_kg = None;
        let limits = drive_limits(&unrated, &Carried::Unidentified(vec![])).unwrap();
        assert_eq!(limits.load_mass, LoadMass::Unknown);
    }

    #[test]
    fn bands_follow_the_limit_precedence_and_merge_across_loads() {
        let mut a = load("a", Some(0.0));
        a.tags = vec![Tag {
            name: "glass".into(),
            declared: Declared {
                limits: Axes::default(),
                bands: vec![band(0.4, 0.6, 0.3)],
            },
            friction: None,
        }];
        // Pinned bands replace the tag's for this load.
        a.pinned.bands = vec![band(0.2, 0.3, 0.5)];
        let mut b = load("b", Some(0.0));
        b.tags = vec![Tag {
            name: "panel".into(),
            declared: Declared {
                limits: Axes::default(),
                bands: vec![band(0.25, 0.35, 0.2), band(0.8, 0.9, 0.1)],
            },
            friction: None,
        }];
        let limits = drive_limits(&robot(), &Carried::Loads(vec![a, b])).unwrap();
        assert_eq!(
            limits.bands,
            vec![band(0.2, 0.35, 0.5), band(0.8, 0.9, 0.1)]
        );
    }

    #[test]
    fn without_a_body_mass_nothing_scales() {
        let mut r = robot();
        r.body_mass_kg = None;
        let limits = drive_limits(&r, &Carried::Loads(vec![load("box", Some(50.0))])).unwrap();
        assert_eq!(limit(&limits, Axis::Accel), (0.9, Source::SiteTuning));
    }

    #[test]
    fn a_value_that_is_not_a_limit_is_refused_by_where_it_was_declared() {
        let mut l = load("box", Some(1.0));
        l.tags = vec![tag("liquid", only(Axis::Jerk, 0.0))];
        let err = drive_limits(&robot(), &Carried::Loads(vec![l])).unwrap_err();
        assert_eq!(
            err,
            DriveLimitsError::Limit {
                at: "payload 'box' tag 'liquid' jerk_mps3".into(),
                value: 0.0
            }
        );

        let mut r = robot();
        r.tuned.decel_mps2 = Some(f64::NAN);
        assert!(matches!(
            drive_limits(&r, &Carried::Empty),
            Err(DriveLimitsError::Limit { .. })
        ));

        let err = drive_limits(&robot(), &Carried::Loads(vec![load("box", Some(-1.0))]));
        assert!(matches!(err, Err(DriveLimitsError::Mass { .. })));

        let mut l = load("box", Some(1.0));
        l.pair.bands = vec![band(0.5, 0.5, 0.2)];
        assert!(matches!(
            drive_limits(&robot(), &Carried::Loads(vec![l])),
            Err(DriveLimitsError::Band { .. })
        ));
    }

    #[test]
    fn json_round_trips_with_sparse_axes() {
        #[derive(Deserialize)]
        struct Input {
            robot: RobotModelLimits,
            carried: Carried,
        }
        let json = r#"{
            "robot": { "tuned": { "speed_mps": 1.2 }, "body_mass_kg": 80 },
            "carried": { "kind": "loads", "loads": [
                { "payload": "tote", "weight_kg": 20, "tags": [
                    { "name": "liquid", "declared": { "limits": { "accel_mps2": 0.3 },
                      "bands": [{ "low_mps": 0.4, "high_mps": 0.6, "min_accel_mps2": 0.5 }] } }
                ] }
            ] }
        }"#;
        let input: Input = serde_json::from_str(json).unwrap();
        let limits = drive_limits(&input.robot, &input.carried).unwrap();
        assert_eq!(
            limit(&limits, Axis::Accel),
            (
                0.3,
                Source::Tag {
                    payload: "tote".into(),
                    tag: "liquid".into()
                }
            )
        );
        let out = serde_json::to_value(&limits).unwrap();
        assert_eq!(out["axes"]["speed_mps"]["source"]["kind"], "site_tuning");
        assert_eq!(out["axes"]["decel_mps2"], serde_json::Value::Null);
        assert_eq!(
            out["load_mass"],
            serde_json::json!({ "kind": "known", "kg": 20.0 })
        );
    }

    #[test]
    fn a_misspelt_axis_or_band_field_is_refused_not_ignored() {
        for json in [
            r#"{ "limits": { "speed": 0.5 } }"#,
            r#"{ "bands": [{ "low_mps": 0.1, "high_mps": 0.2, "min_accel": 0.3 }] }"#,
            r#"{ "limit": { "speed_mps": 0.5 } }"#,
        ] {
            assert!(serde_json::from_str::<Declared>(json).is_err(), "{json}");
        }
        for json in [
            r#"{ "name": "liquid", "limits": { "speed_mps": 0.5 } }"#,
            r#"{ "name": "liquid", "declared": { "limits": { "speed": 0.5 } } }"#,
        ] {
            assert!(serde_json::from_str::<Tag>(json).is_err(), "{json}");
        }
        let nested = r#"{ "payload": "tote", "pinned": { "limit": { "speed_mps": 0.5 } } }"#;
        assert!(serde_json::from_str::<LoadLimits>(nested).is_err());
    }

    /// A robot standing on a 500 mm track, its deck at 300 mm and its body's
    /// centre of gravity at 250 mm.
    fn standing() -> RobotModelLimits {
        RobotModelLimits {
            support_width_mm: Some(500.0),
            deck_height_mm: Some(300.0),
            body_cog_height_mm: Some(250.0),
            ..robot()
        }
    }

    fn sized(name: &str, weight_kg: Option<f64>, size_mm: (f64, f64, f64)) -> LoadLimits {
        LoadLimits {
            length_mm: Some(size_mm.0),
            width_mm: Some(size_mm.1),
            height_mm: Some(size_mm.2),
            ..load(name, weight_kg)
        }
    }

    fn calculated(payload: &str, rule: Rule) -> Source {
        Source::Calculated {
            payload: payload.into(),
            rule,
        }
    }

    /// A wide tall load does not tip by itself but raises the robot's centre
    /// of gravity: the robot's own tipping bounds lateral acceleration, and the
    /// farthest corner bounds angular acceleration by the same rule.
    #[test]
    fn a_tall_load_tips_the_robot_over_sideways_first() {
        // 1 m square, 1.2 m tall, 50 kg: its centre at 300 + 600 = 900 mm,
        // combined with the 100 kg body at 250 mm = 70 000 / 150 mm.
        let rack = sized("rack", Some(50.0), (1000.0, 1000.0, 1200.0));
        let limits = drive_limits(&standing(), &Carried::Loads(vec![rack])).unwrap();
        let combined = (100.0 * 250.0 + 50.0 * 900.0) / 150.0;
        let tip = G_MPS2 * 250.0 / combined * DEFAULT_STABILITY_MARGIN;
        let (lateral, source) = limit(&limits, Axis::LateralAccel);
        assert!(close(lateral, tip), "{lateral} vs {tip}");
        assert_eq!(source, calculated("rack", Rule::VehicleTipping));
        // Angular acceleration: the force axis scaled by gross mass is lower
        // here than the corner's 2.63 / 0.707.
        assert_eq!(limit(&limits, Axis::AngularAccel).1, Source::GrossMass);
    }

    /// A narrow tall load tips over on the deck before anything else; its own
    /// tipping bounds acceleration, braking and lateral acceleration alike,
    /// within the model's margin.
    #[test]
    fn a_narrow_tall_load_tips_over_on_the_deck() {
        let mut r = standing();
        r.body_mass_kg = None;
        r.hardware.angular_accel_radps2 = Some(5.0);
        // 100 mm base, centre of gravity taken as half of 1 m.
        let bottle = sized("bottle", Some(10.0), (300.0, 100.0, 1000.0));
        let limits = drive_limits(&r, &Carried::Loads(vec![bottle.clone()])).unwrap();
        let tip = G_MPS2 * 50.0 / 500.0 * DEFAULT_STABILITY_MARGIN;
        for axis in [Axis::Accel, Axis::Decel, Axis::LateralAccel] {
            let (value, source) = limit(&limits, axis);
            assert!(close(value, tip), "{axis:?}: {value}");
            assert_eq!(source, calculated("bottle", Rule::LoadTipping));
        }
        let corner = float::hypot(300.0_f64, 100.0) / 2.0 / 1000.0;
        let (angular, source) = limit(&limits, Axis::AngularAccel);
        assert!(close(angular, tip / corner));
        assert_eq!(source, calculated("bottle", Rule::LoadTipping));

        // The margin is the model's: a whole one drives to the theory.
        r.stability_margin = Some(1.0);
        let limits = drive_limits(&r, &Carried::Loads(vec![bottle])).unwrap();
        assert!(close(limit(&limits, Axis::Decel).0, tip * 2.0));
    }

    /// A known centre of gravity replaces half the height.
    #[test]
    fn a_known_centre_of_gravity_replaces_half_the_height() {
        let mut r = standing();
        r.body_mass_kg = None;
        let mut bottle = sized("bottle", Some(10.0), (300.0, 100.0, 1000.0));
        bottle.cog_height_mm = Some(250.0);
        let limits = drive_limits(&r, &Carried::Loads(vec![bottle])).unwrap();
        let tip = G_MPS2 * 50.0 / 250.0 * DEFAULT_STABILITY_MARGIN;
        assert!(close(limit(&limits, Axis::Decel).0, tip));
    }

    /// Sliding takes the lowest friction among the load's tags, within the
    /// margin; a load whose tags give none does not slide by this rule.
    #[test]
    fn a_load_slides_at_its_lowest_tag_friction() {
        let mut r = robot();
        r.body_mass_kg = None;
        let mut tray = load("tray", Some(5.0));
        tray.tags = vec![tag("loose", Axes::default()), tag("wet", Axes::default())];
        let none = drive_limits(&r, &Carried::Loads(vec![tray.clone()])).unwrap();
        assert!(none.axes.lateral_accel_mps2.is_none());

        tray.tags[0].friction = Some(0.3);
        tray.tags[1].friction = Some(0.1);
        let limits = drive_limits(&r, &Carried::Loads(vec![tray])).unwrap();
        let slide = 0.1 * G_MPS2 * DEFAULT_STABILITY_MARGIN;
        for axis in [Axis::Accel, Axis::Decel, Axis::LateralAccel] {
            let (value, source) = limit(&limits, axis);
            assert!(close(value, slide), "{axis:?}: {value}");
            assert_eq!(source, calculated("tray", Rule::Sliding));
        }
        assert!(
            limits.axes.angular_accel_radps2.as_ref().unwrap().source == Source::Hardware,
            "no size, no corner to bound"
        );
    }

    /// A number a person pinned, or the model's own pair number, stands above
    /// the calculation: a clamped jig does not tip by itself.
    #[test]
    fn a_pinned_number_stands_above_the_calculation() {
        let mut r = standing();
        r.body_mass_kg = None;
        let mut jig = sized("jig", Some(10.0), (300.0, 100.0, 1000.0));
        jig.pinned.limits = only(Axis::Decel, 1.4);
        let limits = drive_limits(&r, &Carried::Loads(vec![jig])).unwrap();
        assert_eq!(
            limit(&limits, Axis::Decel),
            (
                1.4,
                Source::Pinned {
                    payload: "jig".into()
                }
            )
        );
        assert_eq!(
            limit(&limits, Axis::Accel).1,
            calculated("jig", Rule::LoadTipping),
            "an axis the pin leaves open keeps the calculation"
        );
    }

    /// Without every mass the combined height is the higher of the body's and
    /// the load's: a heavier guess is not the safe side when the load sits
    /// lower than the body.
    #[test]
    fn without_masses_the_higher_centre_of_gravity_is_taken() {
        let rack = sized("rack", None, (1000.0, 1000.0, 1200.0));
        let limits = drive_limits(&standing(), &Carried::Loads(vec![rack])).unwrap();
        let tip = G_MPS2 * 250.0 / 900.0 * DEFAULT_STABILITY_MARGIN;
        assert!(close(limit(&limits, Axis::LateralAccel).0, tip));

        // A low flat load under a high body: the body's height stands.
        let mut high = standing();
        high.body_cog_height_mm = Some(800.0);
        let plate = sized("plate", None, (1000.0, 1000.0, 20.0));
        let limits = drive_limits(&high, &Carried::Loads(vec![plate])).unwrap();
        let tip = G_MPS2 * 250.0 / 800.0 * DEFAULT_STABILITY_MARGIN;
        assert!(close(limit(&limits, Axis::LateralAccel).0, tip));
    }

    /// Each candidate of an unidentified load is judged as the one aboard, and
    /// the strictest stands.
    #[test]
    fn an_unidentified_load_takes_its_tallest_candidate() {
        let low = sized("low", Some(20.0), (1000.0, 1000.0, 200.0));
        let tall = sized("tall", Some(20.0), (1000.0, 1000.0, 1600.0));
        let limits = drive_limits(&standing(), &Carried::Unidentified(vec![low, tall])).unwrap();
        let tip = G_MPS2 * 250.0 / (300.0 + 800.0) * DEFAULT_STABILITY_MARGIN;
        let (lateral, source) = limit(&limits, Axis::LateralAccel);
        assert!(close(lateral, tip));
        assert_eq!(source, calculated("tall", Rule::VehicleTipping));
    }

    /// Without a size nothing tips by calculation; without the model's heights
    /// the robot's own tipping is not worked out.
    #[test]
    fn what_is_not_recorded_is_not_calculated() {
        let limits =
            drive_limits(&standing(), &Carried::Loads(vec![load("box", Some(5.0))])).unwrap();
        assert!(limits.axes.lateral_accel_mps2.is_none());

        let rack = sized("rack", Some(50.0), (1000.0, 1000.0, 1200.0));
        let limits = drive_limits(&robot(), &Carried::Loads(vec![rack])).unwrap();
        assert_eq!(
            limit(&limits, Axis::LateralAccel).1,
            calculated("rack", Rule::LoadTipping),
            "the load's own tipping needs only its size"
        );
    }

    #[test]
    fn a_margin_length_or_friction_out_of_bounds_is_refused() {
        for margin in [0.0, 1.5, f64::NAN] {
            let mut r = standing();
            r.stability_margin = Some(margin);
            assert!(matches!(
                drive_limits(&r, &Carried::Empty),
                Err(DriveLimitsError::Margin { .. })
            ));
        }
        let mut r = standing();
        r.deck_height_mm = Some(0.0);
        assert!(
            drive_limits(&r, &Carried::Empty).is_ok(),
            "a deck at the floor"
        );
        r.support_width_mm = Some(0.0);
        assert!(matches!(
            drive_limits(&r, &Carried::Empty),
            Err(DriveLimitsError::Length { .. })
        ));

        let mut tray = sized("tray", Some(1.0), (100.0, 100.0, -1.0));
        let refused = drive_limits(&robot(), &Carried::Loads(vec![tray.clone()])).unwrap_err();
        assert!(refused.to_string().contains("tray"), "{refused}");
        tray.height_mm = Some(10.0);
        tray.tags = vec![Tag {
            friction: Some(0.0),
            ..tag("wet", Axes::default())
        }];
        assert!(matches!(
            drive_limits(&robot(), &Carried::Loads(vec![tray])),
            Err(DriveLimitsError::Friction { .. })
        ));
    }
}
