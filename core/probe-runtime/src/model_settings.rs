//! What a fleet sets of a robot model, laid over the model's own file. See ADR-088.
//!
//! The robot runs by its file with the fleet's values over it, worked out from the file
//! afresh each time: a value the fleet takes back is the file's again, and a robot
//! started anew runs by what it ran by before. The parser's own accessors read the
//! result as they read a file.

use std::collections::BTreeSet;
use std::time::Duration;

use probe_fleet_interface::DeviationLimits;
use probe_fleet_interface::robot_settings::{
    AfterChargeSettings, AlarmSetting, AlarmSettings, AlarmStop, BatteryTemperature,
    BrakingSettings, DockingSettings, Faces, ForkLeave, ForkSettings, ModelSettings, PanelSettings,
    PreciseDriveSettings, SettingLimit, SettingRefused, StartUpSettings, StartWarningSettings,
    limits, refusal,
};
use probe_robot::alarm::{CATALOG, DEFAULT_RESUME_HOLD_MS};
use probe_robot::{AlarmCode, AlarmGrade, AlarmTable, LegTuning, StopMode, fleet_alarms};

use crate::config::{
    AfterChargeCheck, AlarmOverride, BatteryTemperatureSection, BehaviorCheckSection,
    DockingSection, DriveSection, ModelConfig, StartWarningSection, SystemPanelSection,
    TransferSideSection, resume_hold,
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
    /// waits: for the robot to stand with no work, or for its next start.
    ///
    /// `set` has passed the limits every reader shares
    /// ([`ModelSettings::take_refused`]); what is refused here does not fit the file, the
    /// devices fitted or what a fleet may set of the robot's alarms
    /// ([`fleet_alarms::refused`]), each alarm code on its own.
    ///
    /// `deviation` is the limits the robot watches beside them, which its departure
    /// angle must stay under. An angle of the file's own that does not is refused as one
    /// set is, so somebody hears of it: the robot goes on by it and by the limits, and
    /// may stop with `PATH_DEVIATION` where it departs.
    #[must_use]
    pub fn overlaid(
        &self,
        set: &mut ModelSettings,
        deviation: Option<DeviationLimits>,
        fitted: Fitted,
    ) -> (Self, Vec<SettingRefused>) {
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
        lay(&mut set.battery_temperature, r, |s| {
            model.battery_temperature = Some(BatteryTemperatureSection {
                warning_c: Some(s.warning_c.into()),
                danger_c: Some(s.danger_c.into()),
                emergency_c: Some(s.emergency_c.into()),
                low_c: Some(s.low_c.into()),
            });
            model
                .battery_temperature()
                .map(|_| ())
                .map_err(|_| SettingRefused::new("battery_temperature", refusal::CONFLICTS))
        });
        if set.battery_temperature.is_none() {
            model
                .battery_temperature
                .clone_from(&self.battery_temperature);
        }
        if let Some(alarms) = &mut set.alarms {
            model.lay_alarms(alarms, r);
            if *alarms == AlarmSettings::default() {
                set.alarms = None;
            }
        }
        lay(&mut set.faces, r, |s| {
            for (sides, angles) in [
                (&mut model.transfer_sides, &s.transfer_mrad),
                (&mut model.charge_sides, &s.charge_mrad),
            ] {
                if let Some(angles) = angles {
                    *sides = angles
                        .iter()
                        .map(|mrad| TransferSideSection {
                            angle_rad: f64::from(*mrad) / 1e3,
                        })
                        .collect();
                }
            }
            Ok(())
        });
        lay(&mut set.braking, r, |s| {
            if let Some(without) = s.without_regen {
                // A file that names no drive runs the one these stand for.
                let drive = model.drive.get_or_insert(DriveSection {
                    kinematics: probe_robot::KinematicsModel::Differential,
                    wheelbase_m: None,
                    max_steer_deg: None,
                    brakes_without_regen: false,
                });
                drive.brakes_without_regen = without;
            }
            Ok(())
        });
        lay(&mut set.precise_drive, r, |s| model.lay_precise_drive(s));
        if model
            .depart_urad()
            .zip(deviation)
            .is_some_and(|(urad, limits)| !limits.allow_departure(urad))
        {
            set.precise_drive = None;
            model.precise_drive.clone_from(&self.precise_drive);
            let why = SettingRefused::new(limits::DEPART_URAD.path, refusal::CONFLICTS);
            if !r.contains(&why) {
                r.push(why);
            }
        }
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
        if let Some(block) = set.block_work_until_tested {
            if block && !self.self_test.brake_release_test {
                return Err(SettingRefused::new(
                    "start_up.block_work_until_tested",
                    refusal::NOT_FITTED,
                ));
            }
            self.self_test.block_work_until_tested = block;
        }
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
        if set.steer == Some(true) {
            self.fitting_steer_check().map_err(|_| {
                let wheels = self
                    .kinematics()
                    .map_or(0, |(model, _)| probe_robot::drive::steering_wheels(model));
                let why = if wheels == 0 {
                    refusal::NOT_FITTED
                } else {
                    refusal::CONFLICTS
                };
                SettingRefused::new("after_charge.steer", why)
            })?;
        }
        if set.contactor == Some(true) && !fitted.charge_aux {
            return Err(SettingRefused::new(
                "after_charge.contactor",
                refusal::NOT_FITTED,
            ));
        }
        let checks = self
            .behavior_check
            .get_or_insert_with(BehaviorCheckSection::nothing);
        for (check, wanted) in [
            (AfterChargeCheck::Contactor, set.contactor),
            (AfterChargeCheck::Steer, set.steer),
        ] {
            let Some(wanted) = wanted else { continue };
            checks.after_charge.retain(|held| *held != check);
            if wanted {
                checks.after_charge.push(check);
            }
        }
        if let Some(every) = set.every_charges {
            checks.every_charges = every;
        }
        Ok(())
    }

    fn lay_fork(&mut self, set: &ForkSettings) -> Result<(), SettingRefused> {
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
        let mm = |mm: u32| i32::try_from(mm).unwrap_or(i32::MAX);
        fork.under_mm = set.under_mm.map_or(fork.under_mm, mm);
        fork.over_mm = set.over_mm.map_or(fork.over_mm, mm);
        Ok(())
    }

    fn lay_precise_drive(&mut self, set: &PreciseDriveSettings) -> Result<(), SettingRefused> {
        let before = self.precise_drive.clone();
        let laid = self.precise_drive.get_or_insert_default();
        for (value, set, unit) in [
            (&mut laid.align_rad, set.align_urad, 1e6),
            (&mut laid.depart_rad, set.depart_urad, 1e6),
            (&mut laid.approach_zone_m, set.approach_zone_mm, 1e3),
            (&mut laid.creep_mps, set.creep_mmps, 1e3),
            (&mut laid.settle_mps, set.settle_mmps, 1e3),
            (&mut laid.stop_m, set.stop_um, 1e6),
            (&mut laid.node_stop_m, set.node_stop_um, 1e6),
            (&mut laid.arrive_offset_m, set.arrive_offset_um, 1e6),
        ] {
            if let Some(set) = set {
                *value = Some(f64::from(set) / unit);
            }
        }
        let Err(why) = self.leg_tuning() else {
            return Ok(());
        };
        tracing::warn!("precise_drive does not go with the model file: {why}");
        // Each value is in its range, so what does not hold is one of the two orders,
        // against a value of the file.
        let base = LegTuning::default();
        let turns = self.precise_drive.as_ref().is_some_and(|laid| {
            laid.align_rad.unwrap_or(base.align_rad) > laid.depart_rad.unwrap_or(base.depart_rad)
        });
        self.precise_drive = before;
        let path = match (turns, set.align_urad, set.settle_mmps) {
            (true, Some(_), _) => limits::ALIGN_URAD.path,
            (true, None, _) => limits::DEPART_URAD.path,
            (false, _, Some(_)) => limits::SETTLE_MMPS.path,
            (false, _, None) => limits::CREEP_MMPS.path,
        };
        Err(SettingRefused::new(path, refusal::CONFLICTS))
    }

    /// Lays the alarms' settings over the file's, each code on its own, and takes out of
    /// `set` the codes it refuses. A hold set for every pausing code stands in for the
    /// holds the file gives single ones too, except where that would shorten a safety
    /// sensor's or the brake's.
    fn lay_alarms(&mut self, set: &mut AlarmSettings, refused: &mut Vec<SettingRefused>) {
        // The file's own, which parsed as the robot started.
        let own = self.alarm_table().unwrap_or_default();
        set.codes.retain(|code| {
            let why = fleet_alarms::refused(&own, code);
            let taken = why.is_empty();
            refused.extend(why);
            taken
        });
        self.blocked_danger_ms = set.blocked_danger_ms;
        if let Some(common) = set.resume_hold_ms {
            self.alarm_resume_hold_ms = Some(common);
            for (name, over) in &mut self.alarms {
                let own = over.resume_hold_ms.take();
                over.resume_hold_ms = AlarmCode::from_name(name)
                    .filter(|code| own.is_some() && fleet_alarms::is_safety_bound(*code))
                    .map(|code| resume_hold(code, own, common));
            }
        }
        for code in &set.codes {
            let over = self.alarms.entry(code.code.clone()).or_default();
            over.grade = code.grade.map(fleet_alarms::robot_grade).or(over.grade);
            over.debounce_ms = code.debounce_ms.or(over.debounce_ms);
            over.stop = match code.stop {
                Some(AlarmStop::Decelerate) => Some(StopMode::Decelerate),
                Some(AlarmStop::Immediate) => Some(StopMode::Immediate),
                None => over.stop,
            };
            over.resume_hold_ms = code.resume_hold_ms.or(over.resume_hold_ms);
            let slow = code.slow_permille.map(|share| f64::from(share) / 1e3);
            over.slow_factor = slow.or(over.slow_factor);
            over.blocks_work = code.blocks_work.or(over.blocks_work);
            // A stop takes none of a pause's values, those of the file included.
            if over.grade.is_some_and(AlarmGrade::is_full_stop) {
                *over = AlarmOverride {
                    grade: over.grade,
                    ..AlarmOverride::default()
                };
            }
        }
    }

    /// Takes over from `runs` the values a robot changes only while it stands with no
    /// work: how it works at a dock and what its loops judge it by. The task under way
    /// was judged by them.
    pub fn hold_back_from(&mut self, runs: &Self) {
        self.hold_docking_back_from(runs);
        self.alarms.clone_from(&runs.alarms);
        self.alarm_resume_hold_ms = runs.alarm_resume_hold_ms;
        self.self_test.block_work_until_tested = runs.self_test.block_work_until_tested;
        self.battery_temperature
            .clone_from(&runs.battery_temperature);
        self.drive.clone_from(&runs.drive);
    }

    /// Takes over from `runs` how it works at a dock: the faces it works through, the
    /// fork's room at the load and how it drives its precise legs. A payload aboard was
    /// taken in by them, and may not be set down by others.
    pub fn hold_docking_back_from(&mut self, runs: &Self) {
        self.transfer_sides.clone_from(&runs.transfer_sides);
        self.charge_sides.clone_from(&runs.charge_sides);
        self.precise_drive.clone_from(&runs.precise_drive);
        if let (Some(fork), Some(runs)) = (&mut self.fork, &runs.fork) {
            fork.under_mm = runs.under_mm;
            fork.over_mm = runs.over_mm;
        }
    }

    /// Takes over from `runs` all that the alarm `code` is judged by, how long it must
    /// stay clear included where `runs` holds every alarm alike and this model otherwise.
    pub fn hold_alarm_back_from(&mut self, runs: &Self, code: AlarmCode) {
        let mut over = runs.alarms.get(code.name()).cloned();
        if self.alarm_resume_hold_ms != runs.alarm_resume_hold_ms {
            // Parsed already.
            let table = runs.alarm_table().unwrap_or_default();
            if !table.stops(code) {
                let own = &mut over.get_or_insert_default().resume_hold_ms;
                own.get_or_insert(table.resume_hold_ms(code));
            }
        }
        match over {
            Some(over) => self.alarms.insert(code.name().to_owned(), over),
            None => self.alarms.remove(code.name()),
        };
    }

    /// The largest heading error the robot departs with, µrad; `None` when the model's
    /// precise drive does not parse, on which no robot starts.
    #[must_use]
    pub fn depart_urad(&self) -> Option<u32> {
        self.leg_tuning().ok().map(|t| whole(t.depart_rad * 1e6))
    }

    /// The paths of the settings [`hold_back_from`](Self::hold_back_from) holds back
    /// while the robot, running by `runs`, is to run by this model.
    #[must_use]
    pub fn held_back(&self, runs: &Self) -> Vec<String> {
        /// The path of `limit` where the two differ.
        fn differs<T: PartialEq>(limit: SettingLimit, a: &T, b: &T) -> Option<&'static str> {
            (a != b).then_some(limit.path)
        }
        let blocks = |model: &Self| model.self_test.block_work_until_tested;
        // Both parsed already.
        let temperature = |model: &Self| model.battery_temperature().unwrap_or_default();
        let (hot, was_hot) = (temperature(self), temperature(runs));
        let fork = |model: &Self| model.fork.as_ref().map(|f| (f.under_mm, f.over_mm));
        let (a, b) = (fork(self).unzip(), fork(runs).unzip());
        // As driven, the defaults of what neither names among them. Both parsed already.
        let drive = |model: &Self| model.leg_tuning().unwrap_or_default();
        let (p, q) = (drive(self), drive(runs));
        let faces = |sides: &[TransferSideSection]| angles(sides);
        [
            (blocks(self) != blocks(runs)).then_some("start_up.block_work_until_tested"),
            differs(
                limits::BATTERY_WARNING_C,
                &hot.warning_c(),
                &was_hot.warning_c(),
            ),
            differs(
                limits::BATTERY_DANGER_C,
                &hot.danger_c(),
                &was_hot.danger_c(),
            ),
            differs(
                limits::BATTERY_EMERGENCY_C,
                &hot.emergency_c(),
                &was_hot.emergency_c(),
            ),
            differs(limits::BATTERY_LOW_C, &hot.low_c(), &was_hot.low_c()),
            (self.brakes_without_regen() != runs.brakes_without_regen())
                .then_some("braking.without_regen"),
            differs(limits::FORK_UNDER_MM, &a.0, &b.0),
            differs(limits::FORK_OVER_MM, &a.1, &b.1),
            differs(
                limits::TRANSFER_FACE_MRAD,
                &faces(&self.transfer_sides),
                &faces(&runs.transfer_sides),
            ),
            differs(
                limits::CHARGE_FACE_MRAD,
                &faces(&self.charge_sides),
                &faces(&runs.charge_sides),
            ),
            differs(limits::ALIGN_URAD, &p.align_rad, &q.align_rad),
            differs(limits::DEPART_URAD, &p.depart_rad, &q.depart_rad),
            differs(
                limits::APPROACH_ZONE_MM,
                &p.approach_zone_m,
                &q.approach_zone_m,
            ),
            differs(limits::CREEP_MMPS, &p.creep_mps, &q.creep_mps),
            differs(limits::SETTLE_MMPS, &p.settle_mps, &q.settle_mps),
            differs(limits::STOP_UM, &p.stop_m, &q.stop_m),
            differs(limits::NODE_STOP_UM, &p.node_stop_m, &q.node_stop_m),
            differs(
                limits::ARRIVE_OFFSET_UM,
                &p.arrive_offset_m,
                &q.arrive_offset_m,
            ),
        ]
        .into_iter()
        .flatten()
        .map(str::to_owned)
        .chain(differing_alarms(&self.alarms_set(), &runs.alarms_set()))
        .collect()
    }

    /// How this model grades its alarms, where that differs from the catalog. The codes
    /// that hold longer than the hold set for every pausing code are among them.
    fn alarms_in_force(&self) -> AlarmSettings {
        let mut alarms = self.alarms_set();
        let common = alarms.resume_hold_ms.unwrap_or(DEFAULT_RESUME_HOLD_MS);
        let table = self.alarm_table().unwrap_or_default();
        for spec in CATALOG {
            let held = table.resume_hold_ms(spec.code);
            if !table.pauses(spec.code) || held == common {
                continue;
            }
            match alarms.codes.iter_mut().find(|c| c.code == spec.name) {
                Some(code) => code.resume_hold_ms = Some(held),
                None => alarms.codes.push(AlarmSetting {
                    code: spec.name.to_owned(),
                    resume_hold_ms: Some(held),
                    ..AlarmSetting::default()
                }),
            }
        }
        alarms.codes.sort_by(|a, b| a.code.cmp(&b.code));
        alarms
    }

    /// What is set of the alarms apart from the catalog, by the file and by the fleet.
    fn alarms_set(&self) -> AlarmSettings {
        let catalog = AlarmTable::catalog();
        let common = self.alarm_resume_hold_ms.unwrap_or(DEFAULT_RESUME_HOLD_MS);
        AlarmSettings {
            codes: self
                .alarms
                .iter()
                .filter_map(|alarm| changed_alarm(&catalog, common, alarm))
                .collect(),
            resume_hold_ms: Some(common),
            blocked_danger_ms: Some(self.blocked_danger_ms()),
        }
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
            alarms: Some(self.alarms_in_force()),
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

/// The paths of the alarm values that differ between `a` and `b`, codes sorted.
fn differing_alarms(a: &AlarmSettings, b: &AlarmSettings) -> Vec<String> {
    let mut paths = Vec::new();
    if a.resume_hold_ms != b.resume_hold_ms {
        paths.push(limits::ALARM_RESUME_HOLD_MS.path.to_owned());
    }
    let codes: BTreeSet<&str> = [a, b]
        .into_iter()
        .flat_map(|set| set.codes.iter().map(|c| c.code.as_str()))
        .collect();
    let of = |set: &AlarmSettings, code: &str| {
        set.codes
            .iter()
            .find(|c| c.code == code)
            .cloned()
            .unwrap_or_default()
    };
    for code in codes {
        let (p, q) = (of(a, code), of(b, code));
        paths.extend(
            [
                ("grade", p.grade != q.grade),
                ("debounce_ms", p.debounce_ms != q.debounce_ms),
                ("stop", p.stop != q.stop),
                ("resume_hold_ms", p.resume_hold_ms != q.resume_hold_ms),
                ("slow_permille", p.slow_permille != q.slow_permille),
                ("blocks_work", p.blocks_work != q.blocks_work),
            ]
            .into_iter()
            .filter(|(_, differs)| *differs)
            .map(|(value, _)| format!("alarms.{code}.{value}")),
        );
    }
    paths
}

/// What is set of one alarm apart from the catalog and the hold `common` to every pausing
/// code; `None` when nothing.
fn changed_alarm(
    catalog: &AlarmTable,
    common: u32,
    (name, over): (&String, &AlarmOverride),
) -> Option<AlarmSetting> {
    let code = AlarmCode::from_name(name)?;
    let changed = AlarmSetting {
        code: name.clone(),
        grade: over
            .grade
            .filter(|grade| *grade != catalog.grade(code))
            .map(fleet_alarms::fleet_grade),
        debounce_ms: over
            .debounce_ms
            .filter(|ms| *ms != catalog.debounce_ms(code)),
        stop: over.stop.map(|mode| match mode {
            StopMode::Decelerate => AlarmStop::Decelerate,
            StopMode::Immediate => AlarmStop::Immediate,
        }),
        resume_hold_ms: over.resume_hold_ms.filter(|ms| *ms != common),
        slow_permille: over.slow_factor.map(|factor| whole(factor * 1e3)),
        // Left out where it is what the catalog's grade says, and the one set too.
        blocks_work: over.blocks_work.filter(|blocks| {
            let graded = over.grade.map_or_else(
                || catalog.blocks_work(code),
                |grade| grade >= AlarmGrade::Danger,
            );
            *blocks != catalog.blocks_work(code) || *blocks != graded
        }),
    };
    let same = AlarmSetting {
        code: name.clone(),
        ..AlarmSetting::default()
    };
    (changed != same).then_some(changed)
}

#[cfg(test)]
mod tests {
    use probe_fleet_interface::state::AlarmGrade as FleetGrade;
    use probe_robot::alarm::codes;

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

    /// The departure angle the robot ends up with stays under the deviation limits set
    /// beside it, whoever set it. The file's own that does not is named, with the group
    /// set beside it left out, and one set under the limits puts it right.
    #[test]
    fn the_files_departure_angle_is_judged_by_the_deviation_limits_set() {
        let limits = |heading_mrad| {
            Some(DeviationLimits {
                path_mm: 300,
                heading_mrad,
            })
        };
        let conflicts = [("precise_drive.depart_urad", "conflicts")];
        // The default, 87,266 µrad.
        let file = model("");
        let none = &mut ModelSettings::default();
        assert_eq!(file.overlaid(none, limits(88), FITTED).1, []);
        let (_, refused) = file.overlaid(none, limits(87), FITTED);
        assert_eq!(paths(&refused), conflicts);

        let mut sent = set(serde_json::json!({ "precise_drive": { "creep_mmps": 60 } }));
        let (now, refused) = file.overlaid(&mut sent, limits(87), FITTED);
        assert_eq!(paths(&refused), conflicts);
        assert!(sent.precise_drive.is_none() && now.precise_drive.is_none());

        let mut sent = set(serde_json::json!({ "precise_drive": { "depart_urad": 50_000 } }));
        let (now, refused) = file.overlaid(&mut sent, limits(87), FITTED);
        assert_eq!(refused, []);
        assert!((now.leg_tuning().unwrap().depart_rad - 0.05).abs() < 1e-9);
    }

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
        let (now, refused) = file.overlaid(&mut sent, None, FITTED);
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

        let (back, _) = file.overlaid(&mut ModelSettings::default(), None, FITTED);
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
        let (now, refused) = file.overlaid(&mut sent, None, Fitted { charge_aux: false });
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
        let (now, refused) = file.overlaid(&mut off, None, FITTED);
        assert_eq!(refused, []);
        let checks = now.behavior_check.expect("the file's");
        assert!(!checks.checks_contactor());
        assert!(checks.steer_check().is_some());
    }

    #[test]
    fn the_steering_check_goes_on_where_the_drive_has_a_wheel_to_check() {
        let turn = |file: &ModelConfig, on: bool| {
            let mut sent = set(serde_json::json!({ "after_charge": { "steer": on } }));
            let (now, refused) = file.overlaid(&mut sent, None, FITTED);
            let checks = now.behavior_check.and_then(|c| c.steer_check());
            (
                checks,
                paths(&refused).first().map(|(_, why)| why.to_string()),
            )
        };
        // The switches are the file's, whether or not it checks after a charge.
        let switched = model(&format!(
            "{STEERED}[behavior_check]\nafter_charge = []\n[behavior_check.steer]\n\
             sweep_deg = 8\n"
        ));
        let (spec, refused) = turn(&switched, true);
        assert_eq!(refused, None);
        assert!((spec.expect("checks").sweep_rad - 8_f64.to_radians()).abs() < 1e-9);
        assert_eq!(turn(&model(""), true), (None, Some("not_fitted".into())));
        assert_eq!(turn(&model(""), false), (None, None), "off needs nothing");
        let stiff = model("[drive]\nkinematics = \"DoubleSteer\"\nmax_steer_deg = 2\n");
        assert_eq!(turn(&stiff, true), (None, Some("conflicts".into())));
    }

    #[test]
    fn a_precise_leg_is_driven_by_the_values_set_and_an_order_the_file_breaks_is_refused() {
        let file = model("[precise_drive]\ndepart_rad = 0.05\ncreep_mps = 0.04\nline_gain = 0.7\n");
        let lay = |json: serde_json::Value| {
            let mut sent = set(serde_json::json!({ "precise_drive": json }));
            file.overlaid(&mut sent, None, FITTED)
        };
        let (now, refused) = lay(serde_json::json!({
            "align_urad": 5_000, "approach_zone_mm": 300, "stop_um": 1_500,
            "node_stop_um": 50_000, "arrive_offset_um": 4_000,
        }));
        assert_eq!(refused, []);
        let tuning = now.leg_tuning().unwrap();
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-12, "{a} {b}");
        near(tuning.align_rad, 0.005);
        near(tuning.approach_zone_m, 0.3);
        near(tuning.stop_m, 0.001_5);
        near(tuning.node_stop_m, 0.05);
        near(tuning.arrive_offset_m, 0.004);
        near(tuning.depart_rad, 0.05);
        near(tuning.creep_mps, 0.04);
        near(tuning.line_gain, 0.7);

        for (json, path) in [
            (serde_json::json!({ "align_urad": 60_000 }), "align_urad"),
            (serde_json::json!({ "settle_mmps": 45 }), "settle_mmps"),
        ] {
            let (now, refused) = lay(json);
            let path = format!("precise_drive.{path}");
            assert_eq!(paths(&refused), [(path.as_str(), "conflicts")]);
            assert_eq!(now.in_force(LOOKED), file.in_force(LOOKED));
        }
        let aligned = model("[precise_drive]\nalign_rad = 0.04\n");
        let mut sent = set(serde_json::json!({ "precise_drive": { "depart_urad": 30_000 } }));
        let (_, refused) = aligned.overlaid(&mut sent, None, FITTED);
        assert_eq!(
            paths(&refused),
            [("precise_drive.depart_urad", "conflicts")]
        );
    }

    #[test]
    fn what_a_task_was_judged_by_is_held_back_and_named_until_the_robot_stands() {
        let file = model(FORK);
        let mut sent = set(serde_json::json!({
            "fork": { "under_mm": 10, "wait_ms": 5_000 },
            "faces": { "transfer_mrad": [3_142] },
            "precise_drive": { "creep_mmps": 60 },
        }));
        let (want, refused) = file.overlaid(&mut sent, None, FITTED);
        assert_eq!(refused, []);
        let mut runs = want.clone();
        runs.hold_back_from(&file);
        let fork = runs.fork.as_ref().expect("a fork");
        assert_eq!(fork.under_mm, 20, "the file's yet");
        assert!((fork.wait_s - 5.0).abs() < 1e-9, "at once");
        assert_eq!(
            want.held_back(&runs),
            [
                "fork.under_mm",
                "faces.transfer_mrad",
                "precise_drive.creep_mmps",
            ]
        );
        assert_eq!(want.held_back(&want), Vec::<&str>::new());

        let mut same = set(serde_json::json!({ "precise_drive": { "creep_mmps": 50 } }));
        let (want, _) = file.overlaid(&mut same, None, FITTED);
        assert_eq!(
            want.held_back(&file),
            Vec::<&str>::new(),
            "the default named is no change"
        );
    }

    /// What both loops judge the robot by goes from the fleet's settings to the value the
    /// loops read, waits with the rest of what a task was judged by, and is the file's
    /// again once taken back.
    #[test]
    fn what_the_loops_judge_by_is_set_and_taken_back() {
        let file = model("[alarms.IMU_COMM_LOSS]\ndebounce_ms = 40\n");
        let own = file.judged_by().unwrap();
        let mut sent = set(serde_json::json!({
            "battery_temperature": {
                "warning_c": 55, "danger_c": 60, "emergency_c": 65, "low_c": -20
            },
            "alarms": {
                "codes": [
                    { "code": "BATTERY_SOC_WARNING", "grade": "Danger", "blocks_work": false },
                    { "code": "LOCALIZATION_LOST", "resume_hold_ms": 9_000 },
                    { "code": "NO_SUCH_ALARM", "grade": "Danger" },
                ],
                "resume_hold_ms": 5_000,
            },
            "braking": { "without_regen": true },
        }));
        let (now, refused) = file.overlaid(&mut sent, None, FITTED);
        assert_eq!(
            paths(&refused),
            [("alarms.NO_SUCH_ALARM", "unknown_alarm")],
            "each code on its own"
        );
        let by = now.judged_by().unwrap();
        assert!((by.battery_temperature.low_c() + 20.0).abs() < 1e-9);
        assert!(by.brakes_without_regen && !own.brakes_without_regen);
        let warned = codes::BATTERY_SOC_WARNING;
        assert_eq!(by.alarm_table.grade(warned), AlarmGrade::Danger);
        assert!(!by.alarm_table.blocks_work(warned));
        let hold = |code| {
            let raised = probe_robot::ActiveAlarms::of(&[code]);
            by.alarm_table.pause(&raised).unwrap().resume_hold_ms
        };
        assert_eq!(hold(warned), 5_000, "the common hold");
        assert_eq!(hold(codes::LOCALIZATION_LOST), 9_000);

        let mut runs = now.clone();
        runs.hold_back_from(&file);
        assert_eq!(runs.judged_by().unwrap(), own);
        assert_eq!(
            now.held_back(&runs),
            [
                "battery_temperature.warning_c",
                "battery_temperature.danger_c",
                "battery_temperature.emergency_c",
                "battery_temperature.low_c",
                "braking.without_regen",
                "alarms.resume_hold_ms",
                "alarms.BATTERY_SOC_WARNING.grade",
                "alarms.BATTERY_SOC_WARNING.blocks_work",
                "alarms.LOCALIZATION_LOST.resume_hold_ms",
            ]
        );
        let (back, _) = file.overlaid(&mut ModelSettings::default(), None, FITTED);
        assert_eq!(back.judged_by().unwrap(), own);
    }

    /// The common hold takes the place of what the file gives single codes, but shortens
    /// neither the safety sensors' nor the brake's.
    #[test]
    fn a_common_hold_never_shortens_a_safety_sensors() {
        let file = model(
            "[alarms.LOCALIZATION_LOST]\nresume_hold_ms = 8000\n\
             [alarms.BRAKE_FAULT]\nresume_hold_ms = 8000\n",
        );
        let holds = |common: u32| {
            let mut sent = set(serde_json::json!({ "alarms": { "resume_hold_ms": common } }));
            let (now, refused) = file.overlaid(&mut sent, None, FITTED);
            assert_eq!(refused, []);
            let table = now.judged_by().unwrap().alarm_table;
            [
                codes::LOCALIZATION_LOST,
                codes::BRAKE_FAULT,
                codes::SAFETY_FIELD_SW_PROTECTIVE,
            ]
            .map(|code| {
                let raised = probe_robot::ActiveAlarms::of(&[code]);
                table.pause(&raised).unwrap().resume_hold_ms
            })
        };
        assert_eq!(holds(1_000), [1_000, 8_000, 3_000]);
        let mut sent = set(serde_json::json!({ "alarms": { "resume_hold_ms": 1_000 } }));
        let told = file.overlaid(&mut sent, None, FITTED).0.in_force(LOOKED);
        let told = told.alarms.expect("the alarms");
        let of = |code: &str| {
            let found = told.codes.iter().find(|c| c.code == code);
            found.and_then(|c| c.resume_hold_ms)
        };
        assert_eq!(of("BRAKE_FAULT"), Some(8_000));
        assert_eq!(
            of("SAFETY_FIELD_SW_PROTECTIVE"),
            Some(3_000),
            "said as it is"
        );
        assert_eq!(of("LOCALIZATION_LOST"), None, "the common one");
        assert_eq!(holds(10_000), [10_000; 3]);
    }

    /// Whatever a fleet may set of any code leaves a table the robot can build: a code
    /// raised to a stop drops what the file gave it as a warning.
    #[test]
    fn every_setting_a_code_takes_leaves_a_table_that_parses() {
        use probe_fleet_interface::state::AlarmGrade::{Critical, Danger, Emergency, Warning};
        let mut file = model("");
        for spec in probe_robot::alarm::CATALOG {
            if !spec.grade.is_full_stop() {
                let over = AlarmOverride {
                    debounce_ms: Some(50),
                    resume_hold_ms: Some(4_000),
                    slow_factor: Some(0.5),
                    blocks_work: Some(false),
                    ..AlarmOverride::default()
                };
                file.alarms.insert(spec.name.to_owned(), over);
            }
        }
        for grade in [
            None,
            Some(Warning),
            Some(Danger),
            Some(Emergency),
            Some(Critical),
        ] {
            let codes = probe_robot::alarm::CATALOG.iter().map(|spec| AlarmSetting {
                code: spec.name.to_owned(),
                grade,
                ..AlarmSetting::default()
            });
            let mut sent = ModelSettings {
                alarms: Some(AlarmSettings {
                    codes: codes.collect(),
                    resume_hold_ms: Some(2_000),
                    blocked_danger_ms: None,
                }),
                ..ModelSettings::default()
            };
            let (now, _) = file.overlaid(&mut sent, None, FITTED);
            let table = now.alarm_table().expect("it parses");
            for code in sent.alarms.unwrap().codes {
                let known = AlarmCode::from_name(&code.code).unwrap();
                if let Some(grade) = grade {
                    assert_eq!(
                        table.grade(known),
                        fleet_alarms::robot_grade(grade),
                        "{known:?}"
                    );
                }
            }
        }
    }

    /// Holding work back until the brake's release is tested needs a model that tests it.
    #[test]
    fn work_waits_for_the_brake_test_only_where_there_is_one() {
        let file = model("");
        let block = serde_json::json!({ "start_up": { "block_work_until_tested": true } });
        let (_, refused) = file.overlaid(&mut set(block.clone()), None, FITTED);
        assert_eq!(
            paths(&refused),
            [("start_up.block_work_until_tested", "not_fitted")]
        );
        let mut tested = file;
        tested.self_test.brake_release_test = true;
        let (now, refused) = tested.overlaid(&mut set(block), None, FITTED);
        assert_eq!(refused, []);
        let unconfirmed = codes::BRAKE_REENGAGE_UNCONFIRMED;
        assert!(now.alarm_table().unwrap().blocks_work(unconfirmed));
        assert_eq!(now.held_back(&tested), ["start_up.block_work_until_tested"]);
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
