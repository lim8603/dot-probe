//! What a robot model sets on its robots, as the fleet is told it. See ADR-088.
//!
//! The roster carries it as a typed message, for the reason
//! [`fleet_drive`](crate::fleet_drive) gives. The types are taken apart field by field
//! below, so one that gains a value does not compile until the value is sent.

use probe_fleet_interface::robot_settings::{
    AfterChargeSettings, AlarmSetting, AlarmSettings, AlarmStop, BatteryTemperature,
    BrakingSettings, DockingSettings, Faces, ForkLeave, ForkSettings, ModelSettings, PanelSettings,
    PreciseDriveSettings, StartUpSettings, StartWarningSettings,
};
use probe_proto::fleet as pb;

/// `settings` as `RobotConfig` carries them; `None` for a model that sets none, whose
/// roster then reads as it did before a model could set any.
#[must_use]
pub fn to_pb(settings: &ModelSettings) -> Option<pb::RobotModelSettings> {
    if settings.is_empty() {
        return None;
    }
    let ModelSettings {
        start_warning,
        start_up,
        after_charge,
        docking,
        fork,
        panel,
        battery_temperature,
        alarms,
        faces,
        braking,
        precise_drive,
    } = settings;
    Some(pb::RobotModelSettings {
        start_warning: start_warning.map(
            |StartWarningSettings {
                 standstill_ms,
                 warning_ms,
             }| pb::StartWarningSettings {
                standstill_ms,
                warning_ms,
            },
        ),
        start_up: start_up.map(
            |StartUpSettings {
                 block_work_until_tested,
                 first_pose_timeout_ms,
             }| pb::StartUpSettings {
                block_work_until_tested,
                first_pose_timeout_ms,
            },
        ),
        after_charge: after_charge.map(
            |AfterChargeSettings {
                 contactor,
                 steer,
                 every_charges,
             }| pb::AfterChargeSettings {
                contactor,
                steer,
                every_charges,
            },
        ),
        docking: docking.map(
            |DockingSettings {
                 position_um,
                 heading_urad,
             }| pb::DockTolerance {
                position_m: f64::from(position_um) / 1e6,
                heading_rad: f64::from(heading_urad) / 1e6,
            },
        ),
        fork: fork.map(fork_to_pb),
        panel: panel.map(|PanelSettings { long_press_ms }| pb::PanelSettings { long_press_ms }),
        battery_temperature: battery_temperature.map(
            |BatteryTemperature {
                 warning_c,
                 danger_c,
                 emergency_c,
                 low_c,
             }| pb::BatteryTemperature {
                warning_c,
                danger_c,
                emergency_c,
                low_c,
            },
        ),
        alarms: alarms.as_ref().map(
            |AlarmSettings {
                 codes,
                 resume_hold_ms,
                 // The fleet's own to fill in: no model sets it.
                 blocked_danger_ms: _,
             }| pb::AlarmSettings {
                codes: codes.iter().map(alarm_to_pb).collect(),
                resume_hold_ms: *resume_hold_ms,
            },
        ),
        faces: faces.as_ref().map(
            |Faces {
                 transfer_mrad,
                 charge_mrad,
             }| pb::Faces {
                transfer: face_set(transfer_mrad.as_deref()),
                charge: face_set(charge_mrad.as_deref()),
            },
        ),
        braking: braking
            .map(|BrakingSettings { without_regen }| pb::BrakingSettings { without_regen }),
        precise_drive: precise_drive.map(precise_drive_to_pb),
    })
}

fn fork_to_pb(fork: ForkSettings) -> pb::ForkSettings {
    use pb::fork_settings::Leave;

    let ForkSettings {
        leave,
        wait_ms,
        under_mm,
        over_mm,
    } = fork;
    pb::ForkSettings {
        leave: leave.map(|leave| match leave {
            ForkLeave::WithinMm(mm) => Leave::LeaveWithinMm(mm),
            ForkLeave::AtOnce => Leave::LeaveAtOnce(true),
        }),
        wait_ms,
        under_mm,
        over_mm,
    }
}

fn face_set(angles: Option<&[i32]>) -> Option<pb::FaceSet> {
    angles.map(|angles| pb::FaceSet {
        angle_mrad: angles.to_vec(),
    })
}

fn precise_drive_to_pb(drive: PreciseDriveSettings) -> pb::PreciseDriveSettings {
    let PreciseDriveSettings {
        align_urad,
        depart_urad,
        approach_zone_mm,
        creep_mmps,
        settle_mmps,
        stop_um,
        node_stop_um,
        arrive_offset_um,
    } = drive;
    pb::PreciseDriveSettings {
        align_urad,
        depart_urad,
        approach_zone_mm,
        creep_mmps,
        settle_mmps,
        stop_um,
        node_stop_um,
        arrive_offset_um,
    }
}

fn alarm_to_pb(alarm: &AlarmSetting) -> pb::AlarmSetting {
    let AlarmSetting {
        code,
        grade,
        debounce_ms,
        stop,
        resume_hold_ms,
        slow_permille,
        blocks_work,
    } = alarm;
    pb::AlarmSetting {
        code: code.clone(),
        // Named as `Alarm.grade` is.
        grade: grade.map(|grade| format!("{grade:?}")).unwrap_or_default(),
        debounce_ms: *debounce_ms,
        stop: match stop {
            None => pb::AlarmStop::Unspecified,
            Some(AlarmStop::Decelerate) => pb::AlarmStop::Decelerate,
            Some(AlarmStop::Immediate) => pb::AlarmStop::Immediate,
        }
        .into(),
        resume_hold_ms: *resume_hold_ms,
        slow_permille: *slow_permille,
        blocks_work: *blocks_work,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_that_sets_nothing_sends_nothing() {
        assert_eq!(to_pb(&ModelSettings::default()), None);
    }
}
