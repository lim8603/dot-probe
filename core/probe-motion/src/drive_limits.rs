//! Drive limits a robot model keeps with what it carries.
//!
//! Every motion axis takes the lowest of its sources: the model's hardware
//! ceiling, the site's tuning of its empty profile, that profile scaled to the
//! gross mass, and what the carried payload declares. A payload never raises a
//! limit — a declaration looser than the robot's own does nothing.
//!
//! What a payload declares for an axis is, first found wins: the (robot model ×
//! payload) pair override, then a number a person pinned on the payload, then
//! the lowest of its tags' presets. Tags are site master data, not a closed
//! vocabulary; each one's presets apply live to every payload carrying it.
//!
//! Each limit names the source that set it, so a screen and the robot show the
//! same number for the same reason. The robot and the console run this one
//! function so they cannot disagree. Battery, localisation and safety-grade
//! limits are the robot's own and narrow the result further at run time.
//! See ADR-099.

use serde::{Deserialize, Serialize};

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
    Pair { payload: String },
    Pinned { payload: String },
    Tag { payload: String, tag: String },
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

    let axes = Axes::from_fn(|axis| {
        let hardware = *robot.hardware.get(axis);
        let tuned = *robot.tuned.get(axis);
        let from_load = loads
            .iter()
            .filter_map(|load| load_limit(load, axis))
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
fn load_mass(robot: &RobotModelLimits, loads: &[LoadLimits], identified: bool) -> LoadMass {
    if loads.is_empty() {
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
        None if all_known => {
            LoadMass::AssumedRated(loads.iter().filter_map(|l| l.weight_kg).fold(0.0, f64::max))
        }
        None => LoadMass::Unknown,
    }
}

/// What one load declares for `axis`: the pair override, else the pinned
/// number, else the lowest tag preset.
fn load_limit(load: &LoadLimits, axis: Axis) -> Option<Limit> {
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
        .reduce(|a, b| if b.value < a.value { b } else { a })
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
fn merge_bands(mut bands: Vec<VibrationBand>) -> Vec<VibrationBand> {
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
    load.pair.check(&format!("{at} pair"))?;
    load.pinned.check(&format!("{at} pinned"))?;
    for tag in &load.tags {
        tag.declared.check(&format!("{at} tag '{}'", tag.name))?;
    }
    Ok(())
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

    #[test]
    fn bands_follow_the_limit_precedence_and_merge_across_loads() {
        let mut a = load("a", Some(0.0));
        a.tags = vec![Tag {
            name: "glass".into(),
            declared: Declared {
                limits: Axes::default(),
                bands: vec![band(0.4, 0.6, 0.3)],
            },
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
}
