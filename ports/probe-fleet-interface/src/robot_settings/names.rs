//! The names a setting is called by where a person reads it: a closed list, so a
//! console words every one, and the alarm code apart from it.
//!
//! A [`SettingRefused`](super::SettingRefused) names an alarm's value with the code in
//! its path (`alarms.MOTOR_STALL.grade`), and the codes are the robot's to know. Here
//! the same value is `alarms.codes.grade` of the code `MOTOR_STALL`, as [`limits`]
//! names it.

use super::{SettingRefused, SettingWait, SettingWaiting, limits, refusal};

/// A name or a reason this build does not know, as a newer robot may send.
pub const UNKNOWN: &str = "unknown";

/// Every name: what [`limits`] bounds, the values with no limit, the groups, and what
/// is refused as a whole.
pub const ALL: [&str; 52] = [
    limits::STANDSTILL_MS.path,
    limits::WARNING_MS.path,
    "start_up.block_work_until_tested",
    limits::FIRST_POSE_TIMEOUT_MS.path,
    "after_charge.contactor",
    "after_charge.steer",
    limits::EVERY_CHARGES.path,
    limits::DOCK_POSITION_UM.path,
    limits::DOCK_HEADING_URAD.path,
    "fork.leave",
    limits::FORK_LEAVE_WITHIN_MM.path,
    limits::FORK_WAIT_MS.path,
    limits::FORK_UNDER_MM.path,
    limits::FORK_OVER_MM.path,
    limits::LONG_PRESS_MS.path,
    limits::BATTERY_WARNING_C.path,
    limits::BATTERY_DANGER_C.path,
    limits::BATTERY_EMERGENCY_C.path,
    limits::BATTERY_LOW_C.path,
    // One code's settings as a whole.
    "alarms.codes",
    "alarms.codes.grade",
    limits::ALARM_DEBOUNCE_MS.path,
    "alarms.codes.stop",
    limits::ALARM_CODE_RESUME_HOLD_MS.path,
    limits::ALARM_SLOW_PERMILLE.path,
    "alarms.codes.blocks_work",
    limits::ALARM_RESUME_HOLD_MS.path,
    limits::TRANSFER_FACE_MRAD.path,
    limits::CHARGE_FACE_MRAD.path,
    "braking.without_regen",
    limits::ALIGN_URAD.path,
    limits::DEPART_URAD.path,
    limits::APPROACH_ZONE_MM.path,
    limits::CREEP_MMPS.path,
    limits::SETTLE_MMPS.path,
    limits::STOP_UM.path,
    limits::NODE_STOP_UM.path,
    limits::ARRIVE_OFFSET_UM.path,
    "start_warning",
    "start_up",
    "after_charge",
    "docking",
    "fork",
    "panel",
    "battery_temperature",
    "alarms",
    "faces",
    "braking",
    "precise_drive",
    // The drive settings, handed over beside the model's.
    "drive",
    // All of them: they could not be read.
    "settings",
    UNKNOWN,
];

/// The name of `path`, and the alarm code it is of.
#[must_use]
pub fn named(path: &str) -> (&'static str, Option<&str>) {
    let known = |path: &str| ALL.into_iter().find(|name| *name == path);
    if let Some(name) = known(path) {
        return (name, None);
    }
    let Some(rest) = path.strip_prefix("alarms.").filter(|rest| !rest.is_empty()) else {
        return (UNKNOWN, None);
    };
    match rest.rsplit_once('.') {
        None => ("alarms.codes", Some(rest)),
        Some((code, value)) => known(&format!("alarms.codes.{value}"))
            .filter(|_| !code.is_empty())
            .map_or((UNKNOWN, None), |name| (name, Some(code))),
    }
}

/// The word of [`refusal::ALL`] that `reason` is, else [`UNKNOWN`].
fn reason_named(reason: &str) -> &'static str {
    refusal::ALL
        .into_iter()
        .find(|word| *word == reason)
        .unwrap_or(UNKNOWN)
}

/// Where a setting sits: one name of a closed list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(transparent)]
pub struct SettingPath(&'static str);

/// Why a setting is refused: one word of a closed list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(transparent)]
pub struct SettingRefusalReason(&'static str);

/// One setting refused, as a console words it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct NamedRefusal {
    pub path: SettingPath,
    /// The alarm code, for a value of one code's.
    pub code: Option<String>,
    /// The setting as whoever refused it wrote it: what to show for `unknown`.
    pub name: String,
    pub reason: SettingRefusalReason,
}

impl From<&SettingRefused> for NamedRefusal {
    fn from(refused: &SettingRefused) -> Self {
        let (path, code) = named(&refused.path);
        Self {
            path: SettingPath(path),
            code: code.map(str::to_owned),
            name: refused.path.clone(),
            reason: SettingRefusalReason(reason_named(&refused.reason)),
        }
    }
}

/// One setting the robot holds and does not run by yet, as a console words it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct NamedWait {
    pub path: SettingPath,
    /// The alarm code, for a value of one code's.
    pub code: Option<String>,
    /// The setting as the robot wrote it: what to show for `unknown`.
    pub name: String,
    pub until: SettingWait,
}

impl From<&SettingWaiting> for NamedWait {
    fn from(waiting: &SettingWaiting) -> Self {
        let (path, code) = named(&waiting.path);
        Self {
            path: SettingPath(path),
            code: code.map(str::to_owned),
            name: waiting.path.clone(),
            until: waiting.until,
        }
    }
}

#[cfg(feature = "openapi")]
mod schema {
    use utoipa::openapi::schema::{ObjectBuilder, Type};
    use utoipa::openapi::{RefOr, Schema};

    use super::{ALL, SettingPath, SettingRefusalReason, UNKNOWN, refusal};

    impl utoipa::PartialSchema for SettingPath {
        fn schema() -> RefOr<Schema> {
            ObjectBuilder::new()
                .schema_type(Type::String)
                .description(Some(
                    "Where a robot model's setting sits: `group.value`, a group, `drive` for \
                     the drive settings, `settings` for all of them, `unknown` for one this \
                     server does not know. A value of one alarm code's is under `alarms.codes`.",
                ))
                .enum_values(Some(ALL))
                .into()
        }
    }

    impl utoipa::ToSchema for SettingPath {}

    impl utoipa::PartialSchema for SettingRefusalReason {
        fn schema() -> RefOr<Schema> {
            ObjectBuilder::new()
                .schema_type(Type::String)
                .description(Some(
                    "Why a setting is refused; `unknown` for a reason this server does not know.",
                ))
                .enum_values(Some(refusal::ALL.into_iter().chain([UNKNOWN])))
                .into()
        }
    }

    impl utoipa::ToSchema for SettingRefusalReason {}
}
