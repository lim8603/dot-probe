//! The robot settings a model sets, and the robot's report on them, on the wire. See
//! ADR-088.
//!
//! Reading never fails as a whole: a group that cannot be read is left out and named
//! among the refused, so one wrong value does not cost a robot the rest of its
//! settings, or the handover that carries them.

use probe_fleet_interface::handover::DeviationLimits;
use probe_fleet_interface::robot_settings::{
    AfterChargeSettings, AlarmSetting, AlarmSettings, AlarmStop, BatteryTemperature,
    BrakingSettings, DockingSettings, Faces, ForkLeave, ForkSettings, ModelSettings, PanelSettings,
    PreciseDriveSettings, RobotSettingsReport, SettingRefused, SettingWait, SettingWaiting,
    StartUpSettings, StartWarningSettings, limits, refusal,
};
use probe_fleet_interface::state::AlarmGrade;
use uuid::Uuid;

use crate::{pb, tenant};

/// The topic the robot reports on the settings it was handed, retained: what it
/// refused stands until the settings change, and the fleet may subscribe after it
/// was said.
#[must_use]
pub fn settings_topic(robot_id: Uuid) -> String {
    format!("/tenants/{}/conduit/settings", tenant(robot_id))
}

/// Millionths of a unit as the wire carries it. `None` for what none of them says:
/// not a number, below zero or too large.
fn micro(value: f64) -> Option<u32> {
    let micro = (value * 1e6).round();
    // Range checked here.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    (micro >= 0.0 && micro <= f64::from(u32::MAX)).then_some(micro as u32)
}

fn out_of_range(path: impl Into<String>) -> SettingRefused {
    SettingRefused::new(path, refusal::OUT_OF_RANGE)
}

/// Both values, or why each cannot be read.
fn docking_from_pb(
    docking: pb::DockTolerance,
    refused: &mut Vec<SettingRefused>,
) -> Option<DockingSettings> {
    let mut read = |value: f64, path: &str| {
        let micro = micro(value);
        if micro.is_none() {
            refused.push(out_of_range(path));
        }
        micro
    };
    let position_um = read(docking.position_m, limits::DOCK_POSITION_UM.path);
    let heading_urad = read(docking.heading_rad, limits::DOCK_HEADING_URAD.path);
    Some(DockingSettings {
        position_um: position_um?,
        heading_urad: heading_urad?,
    })
}

fn fork_from_pb(fork: pb::ForkSettings, refused: &mut Vec<SettingRefused>) -> Option<ForkSettings> {
    use pb::fork_settings::Leave;
    let leave = match fork.leave {
        None => None,
        Some(Leave::LeaveWithinMm(mm)) => Some(ForkLeave::WithinMm(mm)),
        Some(Leave::LeaveAtOnce(true)) => Some(ForkLeave::AtOnce),
        // Neither at once nor how close: it does not say when to leave.
        Some(Leave::LeaveAtOnce(false)) => {
            refused.push(out_of_range("fork.leave"));
            return None;
        }
    };
    Some(ForkSettings {
        leave,
        wait_ms: fork.wait_ms,
        under_mm: fork.under_mm,
        over_mm: fork.over_mm,
    })
}

/// `None` for a code with a grade or a stop this build does not know: its other
/// values are not set beside a word left out.
fn alarm_from_pb(alarm: &pb::AlarmSetting) -> Result<AlarmSetting, SettingRefused> {
    let unread = |value: &str| out_of_range(format!("alarms.{}.{value}", alarm.code));
    let grade = match alarm.grade.as_str() {
        "" => None,
        "Caution" => Some(AlarmGrade::Caution),
        "Warning" => Some(AlarmGrade::Warning),
        "Danger" => Some(AlarmGrade::Danger),
        "Emergency" => Some(AlarmGrade::Emergency),
        "Critical" => Some(AlarmGrade::Critical),
        _ => return Err(unread("grade")),
    };
    let stop = match pb::AlarmStop::try_from(alarm.stop) {
        Ok(pb::AlarmStop::Unspecified) => None,
        Ok(pb::AlarmStop::Decelerate) => Some(AlarmStop::Decelerate),
        Ok(pb::AlarmStop::Immediate) => Some(AlarmStop::Immediate),
        Err(_) => return Err(unread("stop")),
    };
    Ok(AlarmSetting {
        code: alarm.code.clone(),
        grade,
        debounce_ms: alarm.debounce_ms,
        stop,
        resume_hold_ms: alarm.resume_hold_ms,
        slow_permille: alarm.slow_permille,
        blocks_work: alarm.blocks_work,
    })
}

/// The groups as they were sent, with those that cannot be read left out and why.
/// Their limits and order are not looked at: a robot reports what its own file
/// holds, which may be outside what a fleet sends.
fn groups_from_pb(settings: &pb::RobotSettings) -> (ModelSettings, Vec<SettingRefused>) {
    let mut refused = Vec::new();
    let model = ModelSettings {
        start_warning: settings.start_warning.map(|s| StartWarningSettings {
            standstill_ms: s.standstill_ms,
            warning_ms: s.warning_ms,
        }),
        start_up: settings.start_up.map(|s| StartUpSettings {
            block_work_until_tested: s.block_work_until_tested,
            first_pose_timeout_ms: s.first_pose_timeout_ms,
        }),
        after_charge: settings.after_charge.map(|s| AfterChargeSettings {
            contactor: s.contactor,
            steer: s.steer,
            every_charges: s.every_charges,
        }),
        docking: settings
            .docking
            .and_then(|docking| docking_from_pb(docking, &mut refused)),
        fork: settings
            .fork
            .and_then(|fork| fork_from_pb(fork, &mut refused)),
        panel: settings.panel.map(|s| PanelSettings {
            long_press_ms: s.long_press_ms,
        }),
        battery_temperature: settings.battery_temperature.map(|s| BatteryTemperature {
            warning_c: s.warning_c,
            danger_c: s.danger_c,
            emergency_c: s.emergency_c,
            low_c: s.low_c,
        }),
        alarms: settings.alarms.as_ref().map(|alarms| AlarmSettings {
            codes: alarms
                .codes
                .iter()
                .filter_map(|alarm| match alarm_from_pb(alarm) {
                    Ok(alarm) => Some(alarm),
                    Err(why) => {
                        refused.push(why);
                        None
                    }
                })
                .collect(),
            resume_hold_ms: alarms.resume_hold_ms,
            blocked_danger_ms: alarms.blocked_danger_ms,
        }),
        faces: settings.faces.as_ref().map(|faces| Faces {
            transfer_mrad: faces.transfer.as_ref().map(|f| f.angle_mrad.clone()),
            charge_mrad: faces.charge.as_ref().map(|f| f.angle_mrad.clone()),
        }),
        braking: settings.braking.map(|s| BrakingSettings {
            without_regen: s.without_regen,
        }),
        precise_drive: settings.precise_drive.map(|s| PreciseDriveSettings {
            align_urad: s.align_urad,
            depart_urad: s.depart_urad,
            approach_zone_mm: s.approach_zone_mm,
            creep_mmps: s.creep_mmps,
            settle_mmps: s.settle_mmps,
            stop_um: s.stop_um,
            node_stop_um: s.node_stop_um,
            arrive_offset_um: s.arrive_offset_um,
        }),
    };
    (model, refused)
}

/// The model's settings `settings` carries beside `deviation`, and what of them is
/// refused: a group that cannot be read or set is left out, and the others stand.
#[must_use]
pub fn model_settings_from_pb(
    settings: &pb::RobotSettings,
    deviation: Option<DeviationLimits>,
) -> (ModelSettings, Vec<SettingRefused>) {
    let (mut model, mut refused) = groups_from_pb(settings);
    refused.extend(model.take_refused(deviation));
    (model, refused)
}

/// `model` on the wire, with no deviation limits, no drive settings and no deck.
#[must_use]
pub fn model_settings_to_pb(model: &ModelSettings) -> pb::RobotSettings {
    use pb::fork_settings::Leave;
    let faces = |angles: &Option<Vec<i32>>| {
        angles.as_ref().map(|angles| pb::FaceSet {
            angle_mrad: angles.clone(),
        })
    };
    pb::RobotSettings {
        deviation: None,
        drive: None,
        start_warning: model.start_warning.map(|s| pb::StartWarningSettings {
            standstill_ms: s.standstill_ms,
            warning_ms: s.warning_ms,
        }),
        start_up: model.start_up.map(|s| pb::StartUpSettings {
            block_work_until_tested: s.block_work_until_tested,
            first_pose_timeout_ms: s.first_pose_timeout_ms,
        }),
        after_charge: model.after_charge.map(|s| pb::AfterChargeSettings {
            contactor: s.contactor,
            steer: s.steer,
            every_charges: s.every_charges,
        }),
        docking: model.docking.map(|s| pb::DockTolerance {
            position_m: f64::from(s.position_um) / 1e6,
            heading_rad: f64::from(s.heading_urad) / 1e6,
        }),
        fork: model.fork.map(|s| pb::ForkSettings {
            leave: s.leave.map(|leave| match leave {
                ForkLeave::WithinMm(mm) => Leave::LeaveWithinMm(mm),
                ForkLeave::AtOnce => Leave::LeaveAtOnce(true),
            }),
            wait_ms: s.wait_ms,
            under_mm: s.under_mm,
            over_mm: s.over_mm,
        }),
        panel: model.panel.map(|s| pb::PanelSettings {
            long_press_ms: s.long_press_ms,
        }),
        battery_temperature: model.battery_temperature.map(|s| pb::BatteryTemperature {
            warning_c: s.warning_c,
            danger_c: s.danger_c,
            emergency_c: s.emergency_c,
            low_c: s.low_c,
        }),
        alarms: model.alarms.as_ref().map(|alarms| pb::AlarmSettings {
            codes: alarms.codes.iter().map(alarm_to_pb).collect(),
            resume_hold_ms: alarms.resume_hold_ms,
            blocked_danger_ms: alarms.blocked_danger_ms,
        }),
        faces: model.faces.as_ref().map(|s| pb::Faces {
            transfer: faces(&s.transfer_mrad),
            charge: faces(&s.charge_mrad),
        }),
        braking: model.braking.map(|s| pb::BrakingSettings {
            without_regen: s.without_regen,
        }),
        precise_drive: model.precise_drive.map(|s| pb::PreciseDriveSettings {
            align_urad: s.align_urad,
            depart_urad: s.depart_urad,
            approach_zone_mm: s.approach_zone_mm,
            creep_mmps: s.creep_mmps,
            settle_mmps: s.settle_mmps,
            stop_um: s.stop_um,
            node_stop_um: s.node_stop_um,
            arrive_offset_um: s.arrive_offset_um,
        }),
        deck: Vec::new(),
    }
}

fn alarm_to_pb(alarm: &AlarmSetting) -> pb::AlarmSetting {
    pb::AlarmSetting {
        code: alarm.code.clone(),
        grade: alarm
            .grade
            .map(|grade| format!("{grade:?}"))
            .unwrap_or_default(),
        debounce_ms: alarm.debounce_ms,
        stop: match alarm.stop {
            None => pb::AlarmStop::Unspecified,
            Some(AlarmStop::Decelerate) => pb::AlarmStop::Decelerate,
            Some(AlarmStop::Immediate) => pb::AlarmStop::Immediate,
        }
        .into(),
        resume_hold_ms: alarm.resume_hold_ms,
        slow_permille: alarm.slow_permille,
        blocks_work: alarm.blocks_work,
    }
}

/// `report` as `robot_id` sends it.
#[must_use]
pub fn settings_report_to_pb(
    robot_id: Uuid,
    report: &RobotSettingsReport,
) -> pb::RobotSettingsReport {
    pb::RobotSettingsReport {
        robot_id: robot_id.to_string(),
        boot_id: report.boot_id.clone(),
        hash: report.hash.clone(),
        in_force: report.in_force.as_ref().map(model_settings_to_pb),
        refused: report
            .refused
            .iter()
            .map(|refused| pb::SettingRefused {
                path: refused.path.clone(),
                reason: refused.reason.clone(),
            })
            .collect(),
        waiting: report
            .waiting
            .iter()
            .map(|waiting| pb::SettingWaiting {
                path: waiting.path.clone(),
                until: match waiting.until {
                    SettingWait::Standing => pb::SettingWait::Standing,
                    SettingWait::NextStart => pb::SettingWait::NextStart,
                }
                .into(),
            })
            .collect(),
    }
}

/// `None` for a report that names no boot: nothing says which settings it answers.
/// What it holds in force that this build cannot read is left out, as is a wait for
/// something this build does not know.
#[must_use]
pub fn settings_report_from_pb(msg: &pb::RobotSettingsReport) -> Option<RobotSettingsReport> {
    (!msg.boot_id.is_empty()).then(|| RobotSettingsReport {
        boot_id: msg.boot_id.clone(),
        hash: msg.hash.clone(),
        in_force: msg.in_force.as_ref().map(|held| groups_from_pb(held).0),
        refused: msg
            .refused
            .iter()
            .map(|refused| SettingRefused::new(&*refused.path, &refused.reason))
            .collect(),
        waiting: msg
            .waiting
            .iter()
            .filter_map(|waiting| {
                let until = match pb::SettingWait::try_from(waiting.until) {
                    Ok(pb::SettingWait::Standing) => SettingWait::Standing,
                    Ok(pb::SettingWait::NextStart) => SettingWait::NextStart,
                    Ok(pb::SettingWait::Unspecified) | Err(_) => return None,
                };
                Some(SettingWaiting {
                    path: waiting.path.clone(),
                    until,
                })
            })
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use prost::Message as _;

    use super::*;

    /// Every value set, each within its limits.
    fn full() -> ModelSettings {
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
                contactor: Some(true),
                steer: Some(false),
                every_charges: Some(3),
            }),
            docking: Some(DockingSettings {
                position_um: 12_345,
                heading_urad: 17_453,
            }),
            fork: Some(ForkSettings {
                leave: Some(ForkLeave::WithinMm(0)),
                wait_ms: Some(30_000),
                under_mm: Some(0),
                over_mm: Some(30),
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
                codes: vec![
                    AlarmSetting {
                        code: "A".into(),
                        grade: Some(AlarmGrade::Danger),
                        debounce_ms: Some(500),
                        stop: Some(AlarmStop::Immediate),
                        resume_hold_ms: Some(4_000),
                        slow_permille: Some(400),
                        blocks_work: Some(false),
                    },
                    AlarmSetting {
                        code: "B".into(),
                        stop: Some(AlarmStop::Decelerate),
                        ..AlarmSetting::default()
                    },
                ],
                resume_hold_ms: Some(3_000),
                blocked_danger_ms: Some(240_000),
            }),
            faces: Some(Faces {
                transfer_mrad: Some(vec![0, -1_571]),
                charge_mrad: Some(vec![3_142]),
            }),
            braking: Some(BrakingSettings {
                without_regen: Some(true),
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

    #[test]
    fn the_models_settings_cross_the_wire_whole() {
        let wire = model_settings_to_pb(&full()).encode_to_vec();
        let read = pb::RobotSettings::decode(wire.as_slice()).unwrap();
        assert_eq!(model_settings_from_pb(&read, None), (full(), Vec::new()));

        let at_once = ModelSettings {
            fork: Some(ForkSettings {
                leave: Some(ForkLeave::AtOnce),
                ..ForkSettings::default()
            }),
            ..ModelSettings::default()
        };
        assert_eq!(
            model_settings_from_pb(&model_settings_to_pb(&at_once), None),
            (at_once, Vec::new())
        );
    }

    /// Each group that cannot be read or set is left out and named; the rest stand.
    #[test]
    fn a_group_that_cannot_be_read_is_refused_alone() {
        type Damage = fn(&mut pb::RobotSettings);
        let cases: [(&str, Damage); 7] = [
            ("docking.position_um", |s| {
                s.docking.as_mut().unwrap().position_m = f64::NAN;
            }),
            ("docking.heading_urad", |s| {
                s.docking.as_mut().unwrap().heading_rad = -0.01;
            }),
            ("docking.heading_urad", |s| {
                s.docking.as_mut().unwrap().heading_rad = 0.0;
            }),
            ("fork.leave", |s| {
                s.fork.as_mut().unwrap().leave = Some(pb::fork_settings::Leave::LeaveAtOnce(false));
            }),
            ("alarms.A.grade", |s| {
                s.alarms.as_mut().unwrap().codes[0].grade = "danger".into();
            }),
            ("alarms.A.stop", |s| {
                s.alarms.as_mut().unwrap().codes[0].stop = 9;
            }),
            ("start_warning.warning_ms", |s| {
                s.start_warning.as_mut().unwrap().warning_ms = Some(0);
            }),
        ];
        for (path, damage) in cases {
            let mut msg = model_settings_to_pb(&full());
            damage(&mut msg);
            let (read, refused) = model_settings_from_pb(&msg, None);
            assert_eq!(refused, [out_of_range(path)], "{path}");
            let mut rest = full();
            match path.split('.').next().unwrap() {
                "docking" => rest.docking = None,
                "fork" => rest.fork = None,
                "start_warning" => rest.start_warning = None,
                _ => {
                    rest.alarms.as_mut().unwrap().codes.remove(0);
                }
            }
            assert_eq!(read, rest, "{path}");
        }
    }

    /// The report crosses the wire as it was made, and what a robot runs by outside
    /// the limits a fleet sends within is read as it is.
    #[test]
    fn the_robots_report_crosses_the_wire_whole() {
        let mut report = RobotSettingsReport {
            boot_id: "boot-1".into(),
            hash: "h".into(),
            in_force: Some(full()),
            refused: vec![SettingRefused::new("fork", refusal::NOT_FITTED)],
            waiting: vec![
                SettingWaiting {
                    path: "faces".into(),
                    until: SettingWait::Standing,
                },
                SettingWaiting {
                    path: "start_up.first_pose_timeout_ms".into(),
                    until: SettingWait::NextStart,
                },
            ],
        };
        report
            .in_force
            .as_mut()
            .and_then(|held| held.start_warning.as_mut())
            .unwrap()
            .warning_ms = Some(0);
        let robot_id = Uuid::new_v4();
        let wire = settings_report_to_pb(robot_id, &report).encode_to_vec();
        let mut msg = pb::RobotSettingsReport::decode(wire.as_slice()).unwrap();
        assert_eq!(settings_report_from_pb(&msg), Some(report.clone()));

        msg.waiting[0].until = 9;
        report.waiting.remove(0);
        assert_eq!(settings_report_from_pb(&msg), Some(report));
        msg.boot_id.clear();
        assert_eq!(settings_report_from_pb(&msg), None);
    }
}
