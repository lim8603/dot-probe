//! What a robot reports of the limits it drives by: each axis's number and what
//! set it, so a screen shows the robot's own numbers rather than working them
//! out again. See ADR-099.

use probe_motion::drive_limits as motion;
use serde::{Deserialize, Serialize};

/// The limits a robot drives by now.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DriveLimitsReport {
    /// `None` on an axis nothing limits but the robot's own control.
    pub axes: motion::Axes<Option<ReportedLimit>>,
    /// The load mass gross-mass scaling used; `None` when the robot does not
    /// say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub load_mass: Option<motion::LoadMass>,
    /// The robot holds no drive settings from its fleet and drives by its
    /// hardware and site tuning alone. Not an alarm: a fleet hands none where
    /// nothing is declared, and settings sent but not taken are raised where the
    /// settings hash is compared. A robot that leaves it out reported only once
    /// settings were in.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub without_settings: bool,
}

/// One axis's limit and what set it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportedLimit {
    pub value: f64,
    pub source: LimitSource,
}

/// What set a limit: the motion kernel's sources, and those the robot adds as it
/// drives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LimitSource {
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
    /// Tipping or sliding, within the model's margin.
    Calculated {
        payload: String,
        rule: motion::Rule,
    },
    /// The battery: on the deceleration, how hard it takes braking back into it;
    /// on the speed, how fast its derate and the grade of the alarms the battery
    /// raises (its charge, its temperature, its protection) leave the robot. A
    /// robot from before [`Self::AlarmGrade`] names every alarm's grade here.
    Battery,
    /// The speed held down so normal deceleration still ends inside every
    /// warning field; the deceleration axis says what lowered it.
    SlowingHeld,
    /// The speed the grade of the robot's other raised alarms (its link, its
    /// sensors) leaves it, after its pack's derate. It lasts as long as the
    /// alarm does, so a fleet pacing a trip takes it as lasting the way: taken
    /// as passing, a lasting one would promise a fuller battery at the end.
    /// See ADR-099.
    AlarmGrade,
    /// The fleet's flow cap: the [`Interrupt::SpeedCap`](crate::Interrupt::SpeedCap)
    /// the robot holds. See ADR-103.
    FleetTraffic,
    /// A source a newer robot names that this build does not know.
    Unknown,
}

impl From<&motion::Source> for LimitSource {
    fn from(source: &motion::Source) -> Self {
        match source {
            motion::Source::Hardware => Self::Hardware,
            motion::Source::SiteTuning => Self::SiteTuning,
            motion::Source::GrossMass => Self::GrossMass,
            motion::Source::Pair { payload } => Self::Pair {
                payload: payload.clone(),
            },
            motion::Source::Pinned { payload } => Self::Pinned {
                payload: payload.clone(),
            },
            motion::Source::Tag { payload, tag } => Self::Tag {
                payload: payload.clone(),
                tag: tag.clone(),
            },
            motion::Source::Calculated { payload, rule } => Self::Calculated {
                payload: payload.clone(),
                rule: *rule,
            },
        }
    }
}

impl From<&motion::DriveLimits> for DriveLimitsReport {
    /// The kernel's limits as a robot reports them before it adds its own.
    fn from(limits: &motion::DriveLimits) -> Self {
        Self {
            axes: motion::Axes::from_fn(|axis| {
                limits.axes.get(axis).as_ref().map(|limit| ReportedLimit {
                    value: limit.value,
                    source: LimitSource::from(&limit.source),
                })
            }),
            load_mass: Some(limits.load_mass),
            without_settings: false,
        }
    }
}
