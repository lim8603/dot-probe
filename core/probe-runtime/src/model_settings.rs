//! What a fleet sets of a robot model, laid over the model's own file. See ADR-088.
//!
//! The robot runs by its file with the fleet's values over it, worked out from the file
//! afresh each time: a value the fleet takes back is the file's again, and a robot
//! started anew runs by what it ran by before. The parser's own accessors read the
//! result as they read a file.

use std::time::Duration;

use probe_fleet_interface::robot_settings::{
    AfterChargeSettings, AlarmSetting, AlarmSettings, AlarmStop, BatteryTemperature,
    BrakingSettings, DockingSettings, Faces, ForkLeave, ForkSettings, ModelSettings, PanelSettings,
    PreciseDriveSettings, SettingRefused, StartUpSettings, StartWarningSettings, refusal,
};
use probe_fleet_interface::state::AlarmGrade as FleetGrade;
use probe_robot::alarm::DEFAULT_RESUME_HOLD_MS;
use probe_robot::{AlarmCode, AlarmGrade, AlarmTable, StopMode};

use crate::config::{
    AfterChargeCheck, AlarmOverride, BehaviorCheckSection, DockingSection, ModelConfig,
    StartWarningSection, SystemPanelSection, TransferSideSection,
};

/// What is fitted on the robot that a setting may need.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fitted {
    /// A contactor bank that reports its charge contactor's auxiliary contact.
    pub charge_aux: bool,
}

/// Lays `group` on by `on`; one it refuses is left out of the settings, and the robot
/// runs by its file's values for all of it.
fn lay<T>(
    group: &mut Option<T>,
    refused: &mut Vec<SettingRefused>,
    on: impl FnOnce(&T) -> Result<(), SettingRefused>,
) {
    if let Some(Err(why)) = group.as_ref().map(on) {
        refused.push(why);
        *group = None;
    }
}

/// Refuses the value at `path` when it is `set`: this build does not take it yet.
fn not_taken(path: &str, set: bool) -> Result<(), SettingRefused> {
    if set {
        Err(SettingRefused::new(path, refusal::UNSUPPORTED))
    } else {
        Ok(())
    }
}

fn seconds(ms: u32) -> f64 {
    f64::from(ms) / 1_000.0
}

/// `value` as the settings write it, a whole number.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to the type's own range"
)]
fn whole(value: f64) -> u32 {
    value.round().clamp(0.0, f64::from(u32::MAX)) as u32
}

/// [`whole`] for a value that may lie below zero.
#[expect(
    clippy::cast_possible_truncation,
    reason = "clamped to the type's own range"
)]
fn signed(value: f64) -> i32 {
    value
        .round()
        .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
}

impl ModelConfig {
    /// This model with what the fleet `set` laid over it, and what of it the robot
    /// refuses. Refused groups are taken out of `set`; what is left is in force, or
    /// waits for the robot's next start.
    ///
    /// `set` has passed the limits every reader shares
    /// ([`ModelSettings::take_refused`]); what is refused here does not fit the file or
    /// the devices fitted, or is a value this build does not take.
    #[must_use]
    pub fn overlaid(&self, set: &mut ModelSettings, fitted: Fitted) -> (Self, Vec<SettingRefused>) {
        let mut model = self.clone();
        let mut refused = Vec::new();
        let r = &mut refused;
        lay(&mut set.start_warning, r, |s| {
            model.lay_start_warning(s);
            Ok(())
        });
        lay(&mut set.start_up, r, |s| model.lay_start_up(s));
        lay(&mut set.after_charge, r, |s| {
            model.lay_after_charge(s, fitted)
        });
        lay(&mut set.docking, r, |s| {
            model.docking = Some(DockingSection {
                tolerance_m: f64::from(s.position_um) / 1e6,
                tolerance_rad: f64::from(s.heading_urad) / 1e6,
            });
            Ok(())
        });
        lay(&mut set.fork, r, |s| model.lay_fork(s));
        lay(&mut set.panel, r, |s| {
            if let Some(ms) = s.long_press_ms {
                model.system_panel = Some(SystemPanelSection {
                    long_press_s: Some(seconds(ms)),
                });
            }
            Ok(())
        });
        lay(&mut set.battery_temperature, r, |_| {
            not_taken("battery_temperature", true)
        });
        lay(&mut set.alarms, r, |_| not_taken("alarms", true));
        lay(&mut set.faces, r, |_| not_taken("faces", true));
        lay(&mut set.braking, r, |_| not_taken("braking", true));
        lay(&mut set.precise_drive, r, |_| {
            not_taken("precise_drive", true)
        });
        (model, refused)
    }

    fn lay_start_warning(&mut self, set: &StartWarningSettings) {
        let section = self.start_warning.get_or_insert(StartWarningSection {
            standstill_s: None,
            warning_s: None,
        });
        if let Some(ms) = set.standstill_ms {
            section.standstill_s = Some(seconds(ms));
        }
        if let Some(ms) = set.warning_ms {
            section.warning_s = Some(seconds(ms));
        }
    }

    fn lay_start_up(&mut self, set: &StartUpSettings) -> Result<(), SettingRefused> {
        not_taken(
            "start_up.block_work_until_tested",
            set.block_work_until_tested.is_some(),
        )?;
        if let Some(ms) = set.first_pose_timeout_ms {
            self.algorithms.localization.initial_pose_timeout_s = Some(seconds(ms));
        }
        Ok(())
    }

    fn lay_after_charge(
        &mut self,
        set: &AfterChargeSettings,
        fitted: Fitted,
    ) -> Result<(), SettingRefused> {
        not_taken("after_charge.steer", set.steer.is_some())?;
        if set.contactor == Some(true) && !fitted.charge_aux {
            return Err(SettingRefused::new(
                "after_charge.contactor",
                refusal::NOT_FITTED,
            ));
        }
        let checks = self
            .behavior_check
            .get_or_insert_with(BehaviorCheckSection::nothing);
        if let Some(contactor) = set.contactor {
            checks
                .after_charge
                .retain(|check| *check != AfterChargeCheck::Contactor);
            if contactor {
                checks.after_charge.push(AfterChargeCheck::Contactor);
            }
        }
        if let Some(every) = set.every_charges {
            checks.every_charges = every;
        }
        Ok(())
    }

    fn lay_fork(&mut self, set: &ForkSettings) -> Result<(), SettingRefused> {
        not_taken("fork.under_mm", set.under_mm.is_some())?;
        not_taken("fork.over_mm", set.over_mm.is_some())?;
        let Some(fork) = &mut self.fork else {
            return Err(SettingRefused::new("fork", refusal::NOT_FITTED));
        };
        match set.leave {
            Some(ForkLeave::WithinMm(mm)) => {
                fork.leave_within_mm = Some(i32::try_from(mm).unwrap_or(i32::MAX));
            }
            Some(ForkLeave::AtOnce) => fork.leave_within_mm = None,
            None => {}
        }
        if let Some(ms) = set.wait_ms {
            fork.wait_s = seconds(ms);
        }
        Ok(())
    }

    /// The values this model runs by, as a robot reports them to its fleet: every one
    /// it has, whether the fleet set it or its file did. `first_pose` is how long the
    /// robot's start looked for its first pose, which nothing changes until the next.
    ///
    /// A file is freer than a fleet: its values may lie outside the limits a fleet
    /// sets them within, and are rounded to the whole units settings are written in.
    /// A section that does not parse is left out; a robot does not start on one.
    #[must_use]
    pub fn in_force(&self, first_pose: Duration) -> ModelSettings {
        let checks = self.behavior_check.as_ref();
        ModelSettings {
            start_warning: self.start_warning().ok().map(|w| StartWarningSettings {
                standstill_ms: u32::try_from(w.standstill_ms).ok(),
                warning_ms: u32::try_from(w.warning_ms).ok(),
            }),
            start_up: Some(StartUpSettings {
                block_work_until_tested: Some(self.self_test.block_work_until_tested),
                first_pose_timeout_ms: Some(
                    u32::try_from(first_pose.as_millis()).unwrap_or(u32::MAX),
                ),
            }),
            after_charge: Some(AfterChargeSettings {
                contactor: Some(checks.is_some_and(BehaviorCheckSection::checks_contactor)),
                steer: Some(checks.is_some_and(|c| c.steer_check().is_some())),
                every_charges: Some(checks.map_or(1, |c| c.every_charges)),
            }),
            docking: self.docking.as_ref().map(|d| DockingSettings {
                position_um: whole(d.tolerance_m * 1e6),
                heading_urad: whole(d.tolerance_rad * 1e6),
            }),
            fork: self.fork.as_ref().map(|f| ForkSettings {
                leave: Some(f.leave_within_mm.map_or(ForkLeave::AtOnce, |mm| {
                    ForkLeave::WithinMm(mm.unsigned_abs())
                })),
                wait_ms: Some(whole(f.wait_s * 1_000.0)),
                under_mm: Some(f.under_mm.unsigned_abs()),
                over_mm: Some(f.over_mm.unsigned_abs()),
            }),
            panel: self.long_press_ms().ok().map(|ms| PanelSettings {
                long_press_ms: u32::try_from(ms).ok(),
            }),
            battery_temperature: self.battery_temperature().ok().map(|t| BatteryTemperature {
                warning_c: signed(t.warning_c()),
                danger_c: signed(t.danger_c()),
                emergency_c: signed(t.emergency_c()),
                low_c: signed(t.low_c()),
            }),
            alarms: Some(AlarmSettings {
                codes: self.alarms.iter().filter_map(changed_alarm).collect(),
                resume_hold_ms: Some(DEFAULT_RESUME_HOLD_MS),
            }),
            faces: Some(Faces {
                transfer_mrad: Some(angles(&self.transfer_sides)),
                charge_mrad: Some(angles(&self.charge_sides)),
            }),
            braking: Some(BrakingSettings {
                without_regen: Some(self.brakes_without_regen()),
            }),
            precise_drive: self.leg_tuning().ok().map(|t| PreciseDriveSettings {
                align_urad: Some(whole(t.align_rad * 1e6)),
                depart_urad: Some(whole(t.depart_rad * 1e6)),
                approach_zone_mm: Some(whole(t.approach_zone_m * 1e3)),
                creep_mmps: Some(whole(t.creep_mps * 1e3)),
                settle_mmps: Some(whole(t.settle_mps * 1e3)),
                stop_um: Some(whole(t.stop_m * 1e6)),
                node_stop_um: Some(whole(t.node_stop_m * 1e6)),
                arrive_offset_um: Some(whole(t.arrive_offset_m * 1e6)),
            }),
        }
    }
}

/// The faces of one kind of device, mrad; none named is one at the front.
fn angles(sides: &[TransferSideSection]) -> Vec<i32> {
    if sides.is_empty() {
        return vec![0];
    }
    sides.iter().map(|s| signed(s.angle_rad * 1e3)).collect()
}

/// What the file sets of one alarm apart from the catalog; `None` when nothing.
fn changed_alarm((name, over): (&String, &AlarmOverride)) -> Option<AlarmSetting> {
    let code = AlarmCode::from_name(name)?;
    let catalog = AlarmTable::catalog();
    let changed = AlarmSetting {
        code: name.clone(),
        grade: over
            .grade
            .filter(|grade| *grade != catalog.grade(code))
            .map(fleet_grade),
        debounce_ms: over
            .debounce_ms
            .filter(|ms| *ms != catalog.debounce_ms(code)),
        stop: over.stop.map(|mode| match mode {
            StopMode::Decelerate => AlarmStop::Decelerate,
            StopMode::Immediate => AlarmStop::Immediate,
        }),
        resume_hold_ms: over
            .resume_hold_ms
            .filter(|ms| *ms != DEFAULT_RESUME_HOLD_MS),
        slow_permille: over.slow_factor.map(|factor| whole(factor * 1e3)),
        blocks_work: over
            .blocks_work
            .filter(|blocks| *blocks != catalog.blocks_work(code)),
    };
    let same = AlarmSetting {
        code: name.clone(),
        ..AlarmSetting::default()
    };
    (changed != same).then_some(changed)
}

const fn fleet_grade(grade: AlarmGrade) -> FleetGrade {
    match grade {
        AlarmGrade::Caution => FleetGrade::Caution,
        AlarmGrade::Warning => FleetGrade::Warning,
        AlarmGrade::Danger => FleetGrade::Danger,
        AlarmGrade::Emergency => FleetGrade::Emergency,
        AlarmGrade::Critical => FleetGrade::Critical,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FITTED: Fitted = Fitted { charge_aux: true };
    const LOOKED: Duration = Duration::from_mins(3);

    fn model(sections: &str) -> ModelConfig {
        ModelConfig::from_toml_str(&format!(
            "[robot]\nname = \"r\"\n[self_test]\nbrake = \"none\"\nbrake_release_test = false\n\
             main_contactor = \"none\"\nlocalization_motion = \"none\"\n{sections}"
        ))
        .expect("the model parses")
    }

    fn set(json: serde_json::Value) -> ModelSettings {
        let mut set: ModelSettings = serde_json::from_value(json).expect("settings");
        assert_eq!(set.take_refused(None), [], "a fleet may send these");
        set
    }

    fn paths(refused: &[SettingRefused]) -> Vec<(&str, &str)> {
        refused
            .iter()
            .map(|r| (r.path.as_str(), r.reason.as_str()))
            .collect()
    }

    const STEERED: &str = "[drive]\nkinematics = \"DoubleSteer\"\nwheelbase_m = 1.0\n";

    const FORK: &str = "[fork]\nlowered_mm = 50\nraised_mm = 900\nunder_mm = 20\nover_mm = 30\n\
                        tolerance_mm = 5\nleave_within_mm = 40\nwait_s = 20\n";

    #[test]
    fn a_value_set_is_in_force_and_one_not_set_is_the_files() {
        let file = model(&format!(
            "[start_warning]\nstandstill_s = 30\nwarning_s = 3\n[docking]\ntolerance_m = 0.01\n\
             tolerance_rad = 0.02\n[system_panel]\nlong_press_s = 8\n{FORK}"
        ));
        let mut sent = set(serde_json::json!({
            "start_warning": { "warning_ms": 4_500 },
            "start_up": { "first_pose_timeout_ms": 12_500 },
            "after_charge": { "contactor": true, "every_charges": 5 },
            "docking": { "position_um": 7_000, "heading_urad": 9_000 },
            "fork": { "leave": "at_once" },
            "panel": { "long_press_ms": 5_500 },
        }));
        let kept = sent.clone();
        let (now, refused) = file.overlaid(&mut sent, FITTED);
        assert_eq!(refused, []);
        assert_eq!(sent, kept);

        let runs = now.in_force(LOOKED);
        assert_eq!(
            runs.start_warning,
            Some(StartWarningSettings {
                standstill_ms: Some(30_000),
                warning_ms: Some(4_500),
            })
        );
        assert_eq!(
            now.first_pose_timeout().unwrap(),
            Some(Duration::from_millis(12_500)),
            "for the next start"
        );
        assert_eq!(
            runs.start_up.unwrap().first_pose_timeout_ms,
            Some(180_000),
            "as this start looked"
        );
        assert_eq!(
            runs.after_charge,
            Some(AfterChargeSettings {
                contactor: Some(true),
                steer: Some(false),
                every_charges: Some(5),
            })
        );
        assert_eq!(runs.docking, kept.docking);
        assert_eq!(
            runs.fork,
            Some(ForkSettings {
                leave: Some(ForkLeave::AtOnce),
                wait_ms: Some(20_000),
                under_mm: Some(20),
                over_mm: Some(30),
            })
        );
        assert_eq!(runs.panel, kept.panel);

        let (back, _) = file.overlaid(&mut ModelSettings::default(), FITTED);
        assert_eq!(
            back.in_force(LOOKED),
            file.in_force(LOOKED),
            "taken back, the file's again"
        );
    }

    #[test]
    fn a_group_that_does_not_fit_is_left_to_the_file_whole() {
        let file = model(&format!(
            "{STEERED}[behavior_check]\nafter_charge = [\"steer\"]\nevery_charges = 3\n"
        ));
        let mut sent = set(serde_json::json!({
            "after_charge": { "contactor": true, "every_charges": 9 },
            "fork": { "wait_ms": 5_000 },
            "panel": { "long_press_ms": 6_000 },
        }));
        let (now, refused) = file.overlaid(&mut sent, Fitted { charge_aux: false });
        assert_eq!(
            paths(&refused),
            [
                ("after_charge.contactor", "not_fitted"),
                ("fork", "not_fitted"),
            ]
        );
        assert_eq!(sent.groups(), ["panel"]);
        assert_eq!(
            now.in_force(LOOKED).after_charge,
            file.in_force(LOOKED).after_charge
        );
        assert_eq!(now.long_press_ms().unwrap(), 6_000);
    }

    #[test]
    fn the_contactor_check_goes_on_and_off_beside_the_steering_one() {
        let file = model(&format!(
            "{STEERED}[behavior_check]\nafter_charge = [\"steer\", \"contactor\"]\n"
        ));
        let mut off = set(serde_json::json!({ "after_charge": { "contactor": false } }));
        let (now, refused) = file.overlaid(&mut off, FITTED);
        assert_eq!(refused, []);
        let checks = now.behavior_check.expect("the file's");
        assert!(!checks.checks_contactor());
        assert!(checks.steer_check().is_some());
    }

    #[test]
    fn values_this_build_does_not_take_are_refused_by_name() {
        let file = model(FORK);
        let mut sent = set(serde_json::json!({
            "start_up": { "block_work_until_tested": true },
            "after_charge": { "steer": true },
            "fork": { "under_mm": 10 },
            "battery_temperature": {
                "warning_c": 55, "danger_c": 60, "emergency_c": 65, "low_c": -20
            },
            "alarms": { "resume_hold_ms": 5_000 },
            "faces": { "transfer_mrad": [0] },
            "braking": { "without_regen": true },
            "precise_drive": { "creep_mmps": 60 },
        }));
        let (now, refused) = file.overlaid(&mut sent, FITTED);
        assert!(refused.iter().all(|r| r.reason == refusal::UNSUPPORTED));
        assert_eq!(
            paths(&refused).iter().map(|(p, _)| *p).collect::<Vec<_>>(),
            [
                "start_up.block_work_until_tested",
                "after_charge.steer",
                "fork.under_mm",
                "battery_temperature",
                "alarms",
                "faces",
                "braking",
                "precise_drive",
            ]
        );
        assert!(sent.is_empty());
        assert_eq!(now.in_force(LOOKED), file.in_force(LOOKED));
    }

    /// What a robot reports covers every group it has, so the fleet can show the
    /// file's value beside a setting left open.
    #[test]
    fn the_report_names_the_files_values_and_the_alarms_it_changes() {
        let runs = model(
            "[alarms.BATTERY_SOC_WARNING]\ngrade = \"Danger\"\nstop = \"immediate\"\n\
             [alarms.BATTERY_SOC_CAUTION]\ngrade = \"Caution\"\n\
             [[transfer_sides]]\nangle_rad = 1.5708\n\
             [battery_temperature]\nwarning_c = 48\n",
        )
        .in_force(LOOKED);
        let alarms = runs.alarms.unwrap();
        assert_eq!(alarms.resume_hold_ms, Some(3_000));
        assert_eq!(
            alarms.codes,
            [AlarmSetting {
                code: "BATTERY_SOC_WARNING".into(),
                grade: Some(FleetGrade::Danger),
                stop: Some(AlarmStop::Immediate),
                ..AlarmSetting::default()
            }],
            "only what differs from the catalog"
        );
        assert_eq!(
            runs.faces,
            Some(Faces {
                transfer_mrad: Some(vec![1_571]),
                charge_mrad: Some(vec![0]),
            })
        );
        assert_eq!(runs.battery_temperature.unwrap().warning_c, 48);
        assert_eq!(runs.docking, None, "a docking it does not judge");
        assert_eq!(runs.fork, None, "a conveyor");
        assert_eq!(runs.precise_drive.unwrap().depart_urad, Some(87_266));
    }
}
