//! The settings a robot model's master data sets on its robots beside the deviation
//! limits and the drive settings: the values, the limits a fleet may send them
//! within, and the robot's report on them. See ADR-088.
//!
//! Whoever stores, hands over or takes these settings judges them by the one
//! function here ([`ModelSettings::take_refused`]), so a value one of them takes is
//! not one the next refuses. A robot refuses more than that: what does not fit the
//! values of its own file or the devices fitted.
//!
//! A value left `None` is one the fleet does not set: the robot runs on its model
//! file's.

use serde::{Deserialize, Serialize};

use crate::handover::DeviationLimits;
use crate::state::AlarmGrade;

pub mod names;

/// Why a setting is refused: the closed list of words a [`SettingRefused`] carries.
pub mod refusal {
    /// The device it needs is not fitted.
    pub const NOT_FITTED: &str = "not_fitted";
    /// The number is outside its [`SettingLimit`](super::SettingLimit), or the value
    /// is none the reader knows.
    pub const OUT_OF_RANGE: &str = "out_of_range";
    /// It does not go with another value: out of order, or one of a set missing.
    pub const CONFLICTS: &str = "conflicts";
    /// It would lower an alarm that stops the robot.
    pub const STOP_LOWERED: &str = "stop_lowered";
    /// It is bound to the safety sensors or the braking, which the fleet does not set.
    pub const SAFETY_BOUND: &str = "safety_bound";
    /// The robot's catalog has no such alarm.
    pub const UNKNOWN_ALARM: &str = "unknown_alarm";
    /// The software that reads it does not take it: a robot that does not run by it
    /// yet, or a server that has no such setting.
    pub const UNSUPPORTED: &str = "unsupported";

    /// Every word.
    pub const ALL: [&str; 7] = [
        NOT_FITTED,
        OUT_OF_RANGE,
        CONFLICTS,
        STOP_LOWERED,
        SAFETY_BOUND,
        UNKNOWN_ALARM,
        UNSUPPORTED,
    ];
}

/// The numbers a value may be set to by a fleet, both ends included. A robot's own
/// file may hold a value outside them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct SettingLimit {
    /// Where the value sits, as [`ModelSettings`] is written: `group.value`.
    #[cfg_attr(feature = "openapi", schema(value_type = names::SettingPath))]
    pub path: &'static str,
    pub min: i64,
    pub max: i64,
}

impl SettingLimit {
    #[must_use]
    pub const fn holds(&self, value: i64) -> bool {
        self.min <= value && value <= self.max
    }
}

/// The table of limits. A path's unit is the end of its name.
pub mod limits {
    use super::SettingLimit;

    const fn limit(path: &'static str, min: i64, max: i64) -> SettingLimit {
        SettingLimit { path, min, max }
    }

    /// A robot that stood longer than 10 s warns before it moves, whatever a fleet sets.
    pub const STANDSTILL_MS: SettingLimit = limit("start_warning.standstill_ms", 0, 10_000);
    /// Never zero: only a robot's own file leaves the warning out, so that no one
    /// save takes it from every robot of a model.
    pub const WARNING_MS: SettingLimit = limit("start_warning.warning_ms", 1_000, 30_000);
    pub const FIRST_POSE_TIMEOUT_MS: SettingLimit =
        limit("start_up.first_pose_timeout_ms", 10_000, 3_600_000);
    pub const EVERY_CHARGES: SettingLimit = limit("after_charge.every_charges", 1, 1_000);
    pub const DOCK_POSITION_UM: SettingLimit = limit("docking.position_um", 1_000, 100_000);
    pub const DOCK_HEADING_URAD: SettingLimit = limit("docking.heading_urad", 1_000, 175_000);
    pub const FORK_LEAVE_WITHIN_MM: SettingLimit = limit("fork.leave.within_mm", 0, 5_000);
    pub const FORK_WAIT_MS: SettingLimit = limit("fork.wait_ms", 1_000, 600_000);
    pub const FORK_UNDER_MM: SettingLimit = limit("fork.under_mm", 0, 500);
    pub const FORK_OVER_MM: SettingLimit = limit("fork.over_mm", 0, 500);
    pub const LONG_PRESS_MS: SettingLimit = limit("panel.long_press_ms", 5_000, 60_000);
    /// The three high marks share a lower end above zero, so one left out of a
    /// message, which reads as zero, is refused.
    pub const BATTERY_WARNING_C: SettingLimit = limit("battery_temperature.warning_c", 30, 65);
    pub const BATTERY_DANGER_C: SettingLimit = limit("battery_temperature.danger_c", 30, 65);
    pub const BATTERY_EMERGENCY_C: SettingLimit = limit("battery_temperature.emergency_c", 30, 65);
    pub const BATTERY_LOW_C: SettingLimit = limit("battery_temperature.low_c", -20, 0);
    pub const ALARM_DEBOUNCE_MS: SettingLimit = limit("alarms.codes.debounce_ms", 0, 60_000);
    pub const ALARM_CODE_RESUME_HOLD_MS: SettingLimit =
        limit("alarms.codes.resume_hold_ms", 1_000, 60_000);
    pub const ALARM_SLOW_PERMILLE: SettingLimit = limit("alarms.codes.slow_permille", 1, 1_000);
    pub const ALARM_RESUME_HOLD_MS: SettingLimit = limit("alarms.resume_hold_ms", 1_000, 60_000);
    /// Any time but none. Neither in [`ALL`] nor among the [`names`](super::names): a site
    /// sets it for all its robots, and no model does.
    pub const BLOCKED_DANGER_MS: SettingLimit =
        limit("alarms.blocked_danger_ms", 1, u32::MAX as i64);
    /// Each angle, from the heading counter-clockwise: half a turn either way.
    pub const TRANSFER_FACE_MRAD: SettingLimit = limit("faces.transfer_mrad", -3_142, 3_142);
    pub const CHARGE_FACE_MRAD: SettingLimit = limit("faces.charge_mrad", -3_142, 3_142);
    pub const ALIGN_URAD: SettingLimit = limit("precise_drive.align_urad", 1_700, 87_000);
    pub const DEPART_URAD: SettingLimit = limit("precise_drive.depart_urad", 17_000, 524_000);
    pub const APPROACH_ZONE_MM: SettingLimit = limit("precise_drive.approach_zone_mm", 50, 2_000);
    pub const CREEP_MMPS: SettingLimit = limit("precise_drive.creep_mmps", 10, 300);
    pub const SETTLE_MMPS: SettingLimit = limit("precise_drive.settle_mmps", 5, 100);
    pub const STOP_UM: SettingLimit = limit("precise_drive.stop_um", 500, 20_000);
    pub const NODE_STOP_UM: SettingLimit = limit("precise_drive.node_stop_um", 500, 50_000);
    pub const ARRIVE_OFFSET_UM: SettingLimit =
        limit("precise_drive.arrive_offset_um", 1_000, 50_000);

    /// Every limit of what a model sets, in the order the settings are written.
    pub const ALL: [SettingLimit; 29] = [
        STANDSTILL_MS,
        WARNING_MS,
        FIRST_POSE_TIMEOUT_MS,
        EVERY_CHARGES,
        DOCK_POSITION_UM,
        DOCK_HEADING_URAD,
        FORK_LEAVE_WITHIN_MM,
        FORK_WAIT_MS,
        FORK_UNDER_MM,
        FORK_OVER_MM,
        LONG_PRESS_MS,
        BATTERY_WARNING_C,
        BATTERY_DANGER_C,
        BATTERY_EMERGENCY_C,
        BATTERY_LOW_C,
        ALARM_DEBOUNCE_MS,
        ALARM_CODE_RESUME_HOLD_MS,
        ALARM_SLOW_PERMILLE,
        ALARM_RESUME_HOLD_MS,
        TRANSFER_FACE_MRAD,
        CHARGE_FACE_MRAD,
        ALIGN_URAD,
        DEPART_URAD,
        APPROACH_ZONE_MM,
        CREEP_MMPS,
        SETTLE_MMPS,
        STOP_UM,
        NODE_STOP_UM,
        ARRIVE_OFFSET_UM,
    ];

    /// How far the danger mark stands above the warning one, °C: the robot falls
    /// back from danger to warning only this far below the danger mark.
    pub const BATTERY_DANGER_ABOVE_WARNING_C: i32 = 2;
    /// How many faces one kind of device works through.
    pub const FACES_MAX: usize = 8;
}

/// What a robot runs by for each value its model's file leaves out, in the settings'
/// own shape. Left `None`: the docking tolerance, for which no value is no check, and
/// the fork's waiting time and room at the load, which the file always holds. The
/// alarms' values are each code's own in the robot's catalog, but for the resume hold
/// they share. Left `None` too: how long a robot is blocked before its alarm rises,
/// which is a site's to set and no model's.
#[must_use]
pub fn defaults() -> ModelSettings {
    ModelSettings {
        start_warning: Some(StartWarningSettings {
            standstill_ms: Some(10_000),
            warning_ms: Some(2_000),
        }),
        start_up: Some(StartUpSettings {
            block_work_until_tested: Some(false),
            first_pose_timeout_ms: Some(180_000),
        }),
        after_charge: Some(AfterChargeSettings {
            contactor: Some(false),
            steer: Some(false),
            every_charges: Some(1),
        }),
        docking: None,
        fork: Some(ForkSettings {
            leave: Some(ForkLeave::AtOnce),
            wait_ms: None,
            under_mm: None,
            over_mm: None,
        }),
        panel: Some(PanelSettings {
            long_press_ms: Some(10_000),
        }),
        battery_temperature: Some(BatteryTemperature {
            warning_c: 50,
            danger_c: 55,
            emergency_c: 60,
            low_c: -10,
        }),
        alarms: Some(AlarmSettings {
            codes: Vec::new(),
            resume_hold_ms: Some(3_000),
            blocked_danger_ms: None,
        }),
        faces: Some(Faces {
            transfer_mrad: Some(vec![0]),
            charge_mrad: Some(vec![0]),
        }),
        braking: Some(BrakingSettings {
            without_regen: Some(false),
        }),
        precise_drive: Some(PreciseDriveSettings {
            align_urad: Some(8_727),
            depart_urad: Some(87_266),
            approach_zone_mm: Some(250),
            creep_mmps: Some(50),
            settle_mmps: Some(10),
            stop_um: Some(2_000),
            node_stop_um: Some(10_000),
            arrive_offset_um: Some(5_000),
        }),
    }
}

/// The settings by group. A group is taken or refused whole; of the alarms, each
/// code is a group of its own.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ModelSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_warning: Option<StartWarningSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_up: Option<StartUpSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after_charge: Option<AfterChargeSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub docking: Option<DockingSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fork: Option<ForkSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub panel: Option<PanelSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub battery_temperature: Option<BatteryTemperature>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alarms: Option<AlarmSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub faces: Option<Faces>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub braking: Option<BrakingSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub precise_drive: Option<PreciseDriveSettings>,
}

/// The warning before an automatic start.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct StartWarningSettings {
    /// A standstill longer than this is warned before the start.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub standstill_ms: Option<u32>,
    /// How long the robot warns and holds still.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning_ms: Option<u32>,
}

/// What a robot does as it starts up.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct StartUpSettings {
    /// Refuse new work until the brake release test is confirmed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub block_work_until_tested: Option<bool>,
    /// How long it may look for its first pose before it raises an alarm.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_pose_timeout_ms: Option<u32>,
}

/// What a robot checks of itself after a charge.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct AfterChargeSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contactor: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steer: Option<bool>,
    /// The check runs after every this many charges.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub every_charges: Option<u32>,
}

/// How far off its docking pose a robot may stand and still work the port, where
/// the port sets no tolerance of its own. One pair: neither is set alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct DockingSettings {
    pub position_um: u32,
    pub heading_urad: u32,
}

/// When a fork robot drives in from the entry node, and its room at the load.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ForkSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leave: Option<ForkLeave>,
    /// How long it waits for that height before it raises an alarm.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait_ms: Option<u32>,
    /// Room below the load's bearing face as the forks go in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub under_mm: Option<u32>,
    /// How far above it the forks lift.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub over_mm: Option<u32>,
}

/// When a fork robot leaves the entry node. "At once" is a value to set: `None` in
/// [`ForkSettings::leave`] is the file's word, which may be to wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum ForkLeave {
    /// Once the lift is this close to its height, mm.
    WithinMm(u32),
    /// Without waiting: the lift rises on the way in.
    AtOnce,
}

/// The robot's own panel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct PanelSettings {
    /// A press of the reset button this long asks for a system reset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub long_press_ms: Option<u32>,
}

/// The battery temperatures the robot grades by, °C. All four together: they are
/// held in order, and one alone would be ordered against the file's others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct BatteryTemperature {
    pub warning_c: i32,
    pub danger_c: i32,
    pub emergency_c: i32,
    pub low_c: i32,
}

/// How a robot grades its alarms.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct AlarmSettings {
    /// Sorted by code, each code once.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub codes: Vec<AlarmSetting>,
    /// How long the cause of a pause must stay clear before the robot moves on, for
    /// every pausing code that names none of its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resume_hold_ms: Option<u32>,
    /// How long a robot stopped by its software protective field gets no farther before
    /// that alarm rises to a danger. The site's, filled in by the fleet for every robot:
    /// it is written, so a robot takes it as a change of its settings, but never read
    /// from what a model sets.
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub blocked_danger_ms: Option<u32>,
}

/// One alarm code's settings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct AlarmSetting {
    pub code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grade: Option<AlarmGrade>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub debounce_ms: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop: Option<AlarmStop>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resume_hold_ms: Option<u32>,
    /// The share of its speed the robot slows to, thousandths.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slow_permille: Option<u32>,
    /// Whether the robot refuses new work while the alarm stands.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocks_work: Option<bool>,
}

/// How a pausing alarm brings the robot to rest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum AlarmStop {
    Decelerate,
    Immediate,
}

/// The sides the model's devices are fitted on, each as an angle from the robot's
/// heading, counter-clockwise, mrad. The front alone is one angle of 0; a list with
/// no angle is refused.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Faces {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transfer_mrad: Option<Vec<i32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub charge_mrad: Option<Vec<i32>>,
}

/// One slot of the payload deck, for a robot that works by slots. See ADR-115.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckSlot {
    /// Its id, as the robot model names it.
    pub slot: String,
    /// The faces its payload passes through, as [`Faces::transfer_mrad`] gives the model's.
    /// Empty = every one of the model's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transfer_mrad: Vec<i32>,
}

/// Why `transfer_mrad` cannot be the faces of a slot, judged as the model's own are; `None`
/// for faces that can, and for a slot that sets none.
#[must_use]
pub fn slot_faces_refused(transfer_mrad: &[i32]) -> Option<SettingRefused> {
    if transfer_mrad.is_empty() {
        return None;
    }
    let mut refused = Vec::new();
    let faces = Faces {
        transfer_mrad: Some(transfer_mrad.to_vec()),
        charge_mrad: None,
    };
    faces.judge(&mut refused);
    refused.pop()
}

/// `slots` as a deck is handed over, in the one form it has: every slot where one of them
/// sets faces of its own, none where none does, as that says nothing.
///
/// # Errors
/// The deck is refused whole, as a group of [`ModelSettings`] is: faces that cannot be
/// set, a slot without a name, or one named twice.
pub fn deck(slots: Vec<DeckSlot>) -> Result<Vec<DeckSlot>, SettingRefused> {
    let mut named = std::collections::BTreeSet::new();
    for slot in &slots {
        let reason = if !named.insert(slot.slot.as_str()) {
            refusal::CONFLICTS
        } else if slot.slot.is_empty() || slot_faces_refused(&slot.transfer_mrad).is_some() {
            refusal::OUT_OF_RANGE
        } else {
            continue;
        };
        return Err(SettingRefused::new("deck", reason));
    }
    if slots.iter().all(|slot| slot.transfer_mrad.is_empty()) {
        return Ok(Vec::new());
    }
    Ok(slots)
}

/// How the model brakes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct BrakingSettings {
    /// It slows without giving power back to the battery.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub without_regen: Option<bool>,
}

/// How the robot drives a leg with a held heading. See ADR-089.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct PreciseDriveSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub align_urad: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub depart_urad: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approach_zone_mm: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub creep_mmps: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settle_mmps: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop_um: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node_stop_um: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arrive_offset_um: Option<u32>,
}

/// One setting refused, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingRefused {
    /// The value or the group: `after_charge.contactor`, `alarms.MOTOR_STALL.grade`.
    pub path: String,
    /// A word of [`refusal`]; one this build does not know is kept as it came.
    pub reason: String,
}

impl SettingRefused {
    #[must_use]
    pub fn new(path: impl Into<String>, reason: &str) -> Self {
        Self {
            path: path.into(),
            reason: reason.to_owned(),
        }
    }
}

/// One setting the robot holds and does not run by yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingWaiting {
    pub path: String,
    pub until: SettingWait,
}

/// What a setting waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum SettingWait {
    /// The robot stands with no work.
    Standing,
    /// The robot's next start.
    NextStart,
}

/// What a robot makes of the settings it was handed: sent on every connection and
/// whenever it changes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RobotSettingsReport {
    /// The boot that reports.
    pub boot_id: String,
    /// The fleet's hash of the settings this answers; empty for settings that set
    /// nothing, and before any.
    pub hash: String,
    /// What the robot runs by now, its file's values among them; of the alarms only
    /// the codes that differ from its catalog. `None` from a robot that does not say.
    pub in_force: Option<ModelSettings>,
    pub refused: Vec<SettingRefused>,
    pub waiting: Vec<SettingWaiting>,
}

/// A group that is taken or refused whole.
trait Group {
    /// Adds what in it is refused.
    fn judge(&self, refused: &mut Vec<SettingRefused>);

    /// It says nothing, as a group not sent does.
    fn sets_nothing(&self) -> bool;
}

/// Adds `value` when it is outside `limit`.
fn within(limit: SettingLimit, value: Option<impl Into<i64>>, refused: &mut Vec<SettingRefused>) {
    if value.is_some_and(|value| !limit.holds(value.into())) {
        refused.push(SettingRefused::new(limit.path, refusal::OUT_OF_RANGE));
    }
}

/// Leaves `group` out when anything in it is refused or it sets nothing.
fn keep<T: Group>(group: &mut Option<T>, refused: &mut Vec<SettingRefused>) {
    let Some(value) = group else {
        return;
    };
    let before = refused.len();
    value.judge(refused);
    if refused.len() > before || value.sets_nothing() {
        *group = None;
    }
}

impl ModelSettings {
    /// Whether the fleet sets none of them.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The names of the groups that are set.
    #[must_use]
    pub fn groups(&self) -> Vec<&'static str> {
        [
            ("start_warning", self.start_warning.is_some()),
            ("start_up", self.start_up.is_some()),
            ("after_charge", self.after_charge.is_some()),
            ("docking", self.docking.is_some()),
            ("fork", self.fork.is_some()),
            ("panel", self.panel.is_some()),
            ("battery_temperature", self.battery_temperature.is_some()),
            ("alarms", self.alarms.is_some()),
            ("faces", self.faces.is_some()),
            ("braking", self.braking.is_some()),
            ("precise_drive", self.precise_drive.is_some()),
        ]
        .into_iter()
        .filter_map(|(name, set)| set.then_some(name))
        .collect()
    }

    /// Takes out every group that cannot be set and returns why, leaving the rest: a
    /// number outside its [`limits`], values out of order, one of a set missing.
    /// `deviation` is the limits set beside them, which the departure angle stays
    /// under.
    ///
    /// Brings what it leaves into one form as well, so equal settings are equal: the
    /// alarm codes sorted, groups that set nothing left out.
    pub fn take_refused(&mut self, deviation: Option<DeviationLimits>) -> Vec<SettingRefused> {
        let mut refused = Vec::new();
        let r = &mut refused;
        keep(&mut self.start_warning, r);
        keep(&mut self.start_up, r);
        keep(&mut self.after_charge, r);
        keep(&mut self.docking, r);
        keep(&mut self.fork, r);
        keep(&mut self.panel, r);
        keep(&mut self.battery_temperature, r);
        if let Some(alarms) = &mut self.alarms {
            alarms.take_refused(r);
            if *alarms == AlarmSettings::default() {
                self.alarms = None;
            }
        }
        keep(&mut self.faces, r);
        keep(&mut self.braking, r);
        keep(&mut self.precise_drive, r);
        let departs = self.precise_drive.and_then(|p| p.depart_urad);
        if departs
            .zip(deviation)
            .is_some_and(|(urad, limits)| !limits.allow_departure(urad))
        {
            self.precise_drive = None;
            r.push(SettingRefused::new(
                limits::DEPART_URAD.path,
                refusal::CONFLICTS,
            ));
        }
        refused
    }
}

impl Group for StartWarningSettings {
    fn judge(&self, refused: &mut Vec<SettingRefused>) {
        within(limits::STANDSTILL_MS, self.standstill_ms, refused);
        within(limits::WARNING_MS, self.warning_ms, refused);
    }

    fn sets_nothing(&self) -> bool {
        *self == Self::default()
    }
}

impl Group for StartUpSettings {
    fn judge(&self, refused: &mut Vec<SettingRefused>) {
        within(
            limits::FIRST_POSE_TIMEOUT_MS,
            self.first_pose_timeout_ms,
            refused,
        );
    }

    fn sets_nothing(&self) -> bool {
        *self == Self::default()
    }
}

impl Group for AfterChargeSettings {
    fn judge(&self, refused: &mut Vec<SettingRefused>) {
        within(limits::EVERY_CHARGES, self.every_charges, refused);
    }

    fn sets_nothing(&self) -> bool {
        *self == Self::default()
    }
}

impl Group for DockingSettings {
    fn judge(&self, refused: &mut Vec<SettingRefused>) {
        within(limits::DOCK_POSITION_UM, Some(self.position_um), refused);
        within(limits::DOCK_HEADING_URAD, Some(self.heading_urad), refused);
    }

    fn sets_nothing(&self) -> bool {
        false
    }
}

impl Group for ForkSettings {
    fn judge(&self, refused: &mut Vec<SettingRefused>) {
        let leaves = match self.leave {
            Some(ForkLeave::WithinMm(mm)) => Some(mm),
            Some(ForkLeave::AtOnce) | None => None,
        };
        within(limits::FORK_LEAVE_WITHIN_MM, leaves, refused);
        within(limits::FORK_WAIT_MS, self.wait_ms, refused);
        within(limits::FORK_UNDER_MM, self.under_mm, refused);
        within(limits::FORK_OVER_MM, self.over_mm, refused);
    }

    fn sets_nothing(&self) -> bool {
        *self == Self::default()
    }
}

impl Group for PanelSettings {
    fn judge(&self, refused: &mut Vec<SettingRefused>) {
        within(limits::LONG_PRESS_MS, self.long_press_ms, refused);
    }

    fn sets_nothing(&self) -> bool {
        *self == Self::default()
    }
}

impl Group for BatteryTemperature {
    fn judge(&self, refused: &mut Vec<SettingRefused>) {
        let before = refused.len();
        within(limits::BATTERY_WARNING_C, Some(self.warning_c), refused);
        within(limits::BATTERY_DANGER_C, Some(self.danger_c), refused);
        within(limits::BATTERY_EMERGENCY_C, Some(self.emergency_c), refused);
        within(limits::BATTERY_LOW_C, Some(self.low_c), refused);
        if refused.len() > before {
            return;
        }
        // The low mark is below the others by the limits alone.
        for (path, ordered) in [
            (
                limits::BATTERY_DANGER_C.path,
                self.danger_c - self.warning_c >= limits::BATTERY_DANGER_ABOVE_WARNING_C,
            ),
            (
                limits::BATTERY_EMERGENCY_C.path,
                self.danger_c < self.emergency_c,
            ),
        ] {
            if !ordered {
                refused.push(SettingRefused::new(path, refusal::CONFLICTS));
            }
        }
    }

    fn sets_nothing(&self) -> bool {
        false
    }
}

impl Group for Faces {
    fn judge(&self, refused: &mut Vec<SettingRefused>) {
        for (limit, angles) in [
            (limits::TRANSFER_FACE_MRAD, &self.transfer_mrad),
            (limits::CHARGE_FACE_MRAD, &self.charge_mrad),
        ] {
            let Some(angles) = angles else {
                continue;
            };
            if angles.is_empty()
                || angles.len() > limits::FACES_MAX
                || angles.iter().any(|angle| !limit.holds((*angle).into()))
            {
                refused.push(SettingRefused::new(limit.path, refusal::OUT_OF_RANGE));
            }
        }
    }

    fn sets_nothing(&self) -> bool {
        *self == Self::default()
    }
}

impl Group for BrakingSettings {
    fn judge(&self, _refused: &mut Vec<SettingRefused>) {}

    fn sets_nothing(&self) -> bool {
        *self == Self::default()
    }
}

impl Group for PreciseDriveSettings {
    fn judge(&self, refused: &mut Vec<SettingRefused>) {
        for (limit, value) in [
            (limits::ALIGN_URAD, self.align_urad),
            (limits::DEPART_URAD, self.depart_urad),
            (limits::APPROACH_ZONE_MM, self.approach_zone_mm),
            (limits::CREEP_MMPS, self.creep_mmps),
            (limits::SETTLE_MMPS, self.settle_mmps),
            (limits::STOP_UM, self.stop_um),
            (limits::NODE_STOP_UM, self.node_stop_um),
            (limits::ARRIVE_OFFSET_UM, self.arrive_offset_um),
        ] {
            within(limit, value, refused);
        }
        for (path, low, high) in [
            (limits::ALIGN_URAD.path, self.align_urad, self.depart_urad),
            (limits::SETTLE_MMPS.path, self.settle_mmps, self.creep_mmps),
        ] {
            if low.zip(high).is_some_and(|(low, high)| low > high) {
                refused.push(SettingRefused::new(path, refusal::CONFLICTS));
            }
        }
    }

    fn sets_nothing(&self) -> bool {
        *self == Self::default()
    }
}

impl AlarmSettings {
    /// As [`ModelSettings::take_refused`], each code on its own: one refused leaves
    /// the others. A code named twice is refused, since nothing says which of the two
    /// is meant.
    fn take_refused(&mut self, refused: &mut Vec<SettingRefused>) {
        let before = refused.len();
        within(limits::ALARM_RESUME_HOLD_MS, self.resume_hold_ms, refused);
        if refused.len() > before {
            self.resume_hold_ms = None;
        }
        let before = refused.len();
        within(limits::BLOCKED_DANGER_MS, self.blocked_danger_ms, refused);
        if refused.len() > before {
            self.blocked_danger_ms = None;
        }
        self.codes.sort_by(|a, b| a.code.cmp(&b.code));
        let mut kept: Vec<AlarmSetting> = Vec::with_capacity(self.codes.len());
        for named in self.codes.chunk_by(|a, b| a.code == b.code) {
            let [setting] = named else {
                refused.push(SettingRefused::new(
                    format!("alarms.{}", named[0].code),
                    refusal::CONFLICTS,
                ));
                continue;
            };
            let before = refused.len();
            setting.judge(refused);
            let bare = AlarmSetting {
                code: setting.code.clone(),
                ..AlarmSetting::default()
            };
            if refused.len() == before && *setting != bare {
                kept.push(setting.clone());
            }
        }
        self.codes = kept;
    }
}

impl AlarmSetting {
    /// Adds what is refused whatever the robot's catalog says of the code: a number
    /// outside its limits, and with a grade that stops the robot what a stop does not
    /// take, a debounce, a pause's own values, or letting new work in.
    fn judge(&self, refused: &mut Vec<SettingRefused>) {
        if self.code.is_empty() {
            refused.push(SettingRefused::new("alarms.codes", refusal::OUT_OF_RANGE));
            return;
        }
        let mut refuse = |value: &str, reason| {
            refused.push(SettingRefused::new(
                format!("alarms.{}.{value}", self.code),
                reason,
            ));
        };
        for (name, limit, value) in [
            ("debounce_ms", limits::ALARM_DEBOUNCE_MS, self.debounce_ms),
            (
                "resume_hold_ms",
                limits::ALARM_CODE_RESUME_HOLD_MS,
                self.resume_hold_ms,
            ),
            (
                "slow_permille",
                limits::ALARM_SLOW_PERMILLE,
                self.slow_permille,
            ),
        ] {
            if value.is_some_and(|value| !limit.holds(value.into())) {
                refuse(name, refusal::OUT_OF_RANGE);
            }
        }
        if self.grade < Some(AlarmGrade::Emergency) {
            return;
        }
        for (name, given) in [
            ("debounce_ms", self.debounce_ms.is_some_and(|ms| ms > 0)),
            ("stop", self.stop.is_some()),
            ("resume_hold_ms", self.resume_hold_ms.is_some()),
            ("slow_permille", self.slow_permille.is_some()),
            ("blocks_work", self.blocks_work == Some(false)),
        ] {
            if given {
                refuse(name, refusal::CONFLICTS);
            }
        }
    }
}

#[cfg(test)]
mod tests;
