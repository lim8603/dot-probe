//! What the fleet sets of the robot model, on a robot that runs by a model file: what
//! it orders the robot, what it reports back, and what of it a start after a stop runs
//! by before the fleet is heard. See ADR-088.

use std::time::Duration;

use probe_fleet_interface::robot_settings::{
    AlarmSettings, SettingRefused, SettingWait, SettingWaiting,
};
use probe_fleet_interface::{
    DRIVE_SETTINGS_REFUSED, DeviationLimits, DriveSettings, RobotSettings, RobotSettingsReport,
};
use probe_fleet_interface_conduit::{settings_report_from_pb, settings_to_pb};
use probe_robot::{AlarmGrade, StartWarningConfig};
use probe_runtime::config::ModelConfig;
use probe_runtime::model_settings::Fitted;

use super::*;
use crate::fleet_link::{FirstPose, ModelInForce};

const FILE: &str = r#"
[robot]
name = "forklift"
[self_test]
brake = "none"
brake_release_test = false
main_contactor = "none"
localization_motion = "none"
[start_warning]
warning_s = 3
[docking]
tolerance_m = 0.02
tolerance_rad = 0.03
[fork]
lowered_mm = 50
raised_mm = 900
under_mm = 20
over_mm = 30
tolerance_mm = 5
leave_within_mm = 40
wait_s = 20
"#;

/// How long the algorithm looks for the first pose where nothing says, as this start did.
const ALGORITHM: Duration = Duration::from_mins(3);

/// A link of a robot that runs by [`FILE`].
fn on_a_model() -> Link {
    let first_pose = FirstPose {
        now: ALGORITHM,
        algorithm: ALGORITHM,
    };
    let file = ModelConfig::from_toml_str(FILE).unwrap();
    link().with_model(ModelInForce::new(
        file,
        Fitted { charge_aux: true },
        first_pose,
    ))
}

fn model_set(json: serde_json::Value) -> RobotSettings {
    RobotSettings {
        model: serde_json::from_value(json).unwrap(),
        ..RobotSettings::default()
    }
}

/// Hands `settings` over as the fleet's update of `generation`, after a handover that
/// left them open.
fn update(link: &mut Link, settings: &RobotSettings, generation: u64) -> Orders {
    if generation == 1 {
        taken(link.take_init(&this_boot()));
    }
    link.take_sync(&pb::SyncRobot {
        hash: settings.hash(),
        scope: Some(pb::sync_robot::Scope::RobotSettings(settings_to_pb(
            settings,
        ))),
        ..sync("e1", generation)
    })
    .expect("applied")
}

fn report(link: &Link) -> RobotSettingsReport {
    settings_report_from_pb(&link.settings_report()).expect("a report the fleet reads")
}

#[test]
fn a_value_set_runs_from_now_on_and_one_taken_back_is_the_files_again() {
    let mut link = on_a_model();
    let own = report(&link).in_force.expect("the file's values");
    assert_eq!(own.start_warning.unwrap().warning_ms, Some(3_000));

    let sent = model_set(serde_json::json!({
        "start_warning": { "warning_ms": 5_000 },
        "after_charge": { "contactor": true, "every_charges": 2 },
        "docking": { "position_um": 8_000, "heading_urad": 9_000 },
        "fork": { "leave": "at_once", "wait_ms": 7_000 },
        "panel": { "long_press_ms": 6_000 },
    }));
    let orders = update(&mut link, &sent, 1);
    assert_eq!(
        orders.robot,
        [
            RobotOrder::SetStartWarning(StartWarningConfig {
                standstill_ms: 10_000,
                warning_ms: 5_000,
            }),
            RobotOrder::SetLongPress(6_000),
            RobotOrder::SetBlockedDanger(180_000),
        ]
    );
    let tolerance = link.docking_of(None).tolerance.expect("judged");
    assert!((tolerance.position_m - 0.008).abs() < 1e-9);
    let fork = link.docking_of(None).fork.expect("a fork");
    assert_eq!((fork.leave_within_mm, fork.wait_ms), (None, 7_000));
    let checks = link.behavior_check().expect("checks after a charge");
    assert!(checks.checks_contactor() && checks.due_after(Some(4)));
    assert!(!checks.due_after(Some(3)));

    let answered = report(&link);
    assert_eq!(answered.hash, sent.hash());
    assert_eq!((answered.refused, answered.waiting), (vec![], vec![]));
    let runs = answered.in_force.unwrap();
    assert_eq!(runs.docking, sent.model.docking);
    assert_eq!(runs.panel, sent.model.panel);
    assert_eq!(runs.fork.unwrap().under_mm, Some(20), "the file's beside");

    let orders = update(&mut link, &RobotSettings::default(), 2);
    assert_eq!(
        orders.robot,
        [
            RobotOrder::SetStartWarning(StartWarningConfig {
                standstill_ms: 10_000,
                warning_ms: 3_000,
            }),
            RobotOrder::SetLongPress(10_000),
            RobotOrder::SetBlockedDanger(180_000),
        ]
    );
    assert!((link.docking_of(None).tolerance.unwrap().position_m - 0.02).abs() < 1e-9);
    assert_eq!(
        link.docking_of(None).fork.unwrap().leave_within_mm,
        Some(40)
    );
    assert!(link.behavior_check().is_none());
    assert_eq!(report(&link).in_force, Some(own));
}

/// How long a block stays a warning is the site's word: it runs at once, is told back as
/// it runs, and one the fleet no longer sends is the robot's own again.
#[test]
fn how_long_a_block_stays_a_warning_comes_from_the_fleet() {
    let mut link = on_a_model();
    let mut sent = RobotSettings::default();
    sent.model.alarms = Some(AlarmSettings {
        blocked_danger_ms: Some(60_000),
        ..AlarmSettings::default()
    });
    let runs = |link: &Link| report(link).in_force.unwrap().alarms.unwrap();
    for (settings, generation, ms) in [(sent, 1, 60_000), (RobotSettings::default(), 2, 180_000)] {
        let orders = update(&mut link, &settings, generation);
        assert!(orders.robot.contains(&RobotOrder::SetBlockedDanger(ms)));
        assert_eq!(runs(&link).blocked_danger_ms, Some(ms));
        assert_eq!(report(&link).refused, []);
    }
}

/// A group refused after it was in force is the file's again, not the last one taken:
/// so the robot runs the same before a restart as after it.
#[test]
fn a_group_refused_goes_back_to_the_file_and_the_rest_is_taken() {
    let mut link = on_a_model();
    let sent = |position_um: u32, long_press_ms: u32| {
        model_set(serde_json::json!({
            "docking": { "position_um": position_um, "heading_urad": 9_000 },
            "panel": { "long_press_ms": long_press_ms },
        }))
    };
    update(&mut link, &sent(8_000, 6_000), 1);
    let bad = sent(1, 7_000);
    let orders = update(&mut link, &bad, 2);
    assert!(orders.robot.contains(&RobotOrder::SetLongPress(7_000)));
    assert!((link.docking_of(None).tolerance.unwrap().position_m - 0.02).abs() < 1e-9);
    let answered = report(&link);
    assert_eq!(answered.hash, bad.hash(), "it arrived");
    assert_eq!(
        answered.refused,
        [SettingRefused::new("docking.position_um", "out_of_range")]
    );
}

/// The faces, the fork's room and how a precise leg is driven are what a task was judged
/// by: set anew on a robot at work they wait for it to end, then the next task is judged,
/// driven and offered by them. A value of the same groups that nothing was judged by is
/// taken at once.
#[test]
fn what_a_task_was_judged_by_changes_once_the_robot_stands() {
    let mut link = on_a_model();
    let (notice, bytes) = layout("F1", 2.0);
    taken(link.take_init(&pb::InitRobot {
        layout_current: Some(notice_pb(&notice)),
        ..this_boot()
    }));
    link.receive_layout(&notice, &bytes).expect("kept");
    let first = job(
        &mut link,
        &navigate(&task(1), MISSION, &["A", "B"], &notice),
    );
    let before = link.announced_drive();

    let sent = model_set(serde_json::json!({
        "fork": { "under_mm": 10, "wait_ms": 5_000 },
        "faces": { "transfer_mrad": [3_142], "charge_mrad": [1_571] },
        "precise_drive": { "creep_mmps": 60, "depart_urad": 40_000 },
    }));
    link.take_sync(&pb::SyncRobot {
        hash: sent.hash(),
        scope: Some(pb::sync_robot::Scope::RobotSettings(settings_to_pb(&sent))),
        ..sync("e1", 1)
    })
    .expect("applied");
    let answered = report(&link);
    let waits = |report: &RobotSettingsReport| -> Vec<String> {
        assert!(
            report
                .waiting
                .iter()
                .all(|w| w.until == SettingWait::Standing)
        );
        report.waiting.iter().map(|w| w.path.clone()).collect()
    };
    assert_eq!(answered.refused, []);
    assert_eq!(
        waits(&answered),
        [
            "fork.under_mm",
            "faces.transfer_mrad",
            "faces.charge_mrad",
            "precise_drive.depart_urad",
            "precise_drive.creep_mmps",
        ]
    );
    let fork = link.docking_of(None).fork.unwrap();
    assert_eq!((fork.under_mm, fork.wait_ms), (20, 5_000));
    assert_eq!(answered.in_force.unwrap().fork.unwrap().under_mm, Some(20));
    assert_eq!(link.announced_drive(), before, "nothing to tell the fleet");

    assert!(link.completed(first.run));
    let answered = report(&link);
    assert_eq!(waits(&answered), Vec::<String>::new());
    assert_eq!(answered.in_force.unwrap().faces, sent.model.faces);
    assert_eq!(link.docking_of(None).fork.unwrap().under_mm, 10);
    let drive = link.announced_drive().expect("how it drives");
    assert_eq!(
        (drive.transfer_sides_mrad, drive.depart_mrad),
        (vec![3_142], 40)
    );
    let next = job(
        &mut link,
        &navigate(&task(2), MISSION, &["B", "A"], &notice),
    );
    assert_eq!(next.tuning, link.docking_of(None).tuning);
    assert!((next.tuning.creep_mps - 0.06).abs() < 1e-9);
    assert!((first.tuning.creep_mps - 0.05).abs() < 1e-9, "the default");
}

/// What the robot took a payload in by it sets it down by: values that wait for the
/// robot to stand wait while a payload is aboard, or may be, too. Its sensor tells, and
/// for as long as it does not, the robot's own transfers do.
#[test]
fn what_a_payload_was_taken_in_by_changes_once_it_is_set_down() {
    let under = |mm: u32| model_set(serde_json::json!({ "fork": { "under_mm": mm } }));
    let runs = |link: &Link| link.docking_of(None).fork.unwrap().under_mm;

    let mut link = on_a_model();
    link.sense_load(None, Some(true));
    update(&mut link, &under(10), 1);
    assert_eq!(runs(&link), 20, "one aboard");
    assert_eq!(
        report(&link).waiting,
        [SettingWaiting {
            path: "fork.under_mm".into(),
            until: SettingWait::Standing,
        }]
    );
    link.sense_load(None, Some(false));
    assert_eq!((runs(&link), report(&link).waiting), (10, vec![]));

    link.transfer_begins(None);
    update(&mut link, &under(11), 2);
    link.transferred(None, TransferDirection::Receive);
    link.sense_load(None, None);
    assert_eq!(runs(&link), 10, "picked up, and no sensor to tell");
    link.transfer_begins(None);
    link.sense_load(None, None);
    assert_eq!(runs(&link), 10, "it may still be aboard");
    link.transferred(None, TransferDirection::Deliver);
    link.settle();
    assert_eq!(runs(&link), 11);
}

/// Without a sensor the robot goes by what its fleet said is aboard with its last task:
/// anything but empty keeps the values waiting after it, and saying nothing changes
/// nothing.
#[test]
fn the_fleets_word_on_the_load_keeps_a_robot_without_a_sensor_waiting() {
    let mut link = on_a_model();
    let (notice, bytes) = layout("F1", 2.0);
    taken(link.take_init(&pb::InitRobot {
        layout_current: Some(notice_pb(&notice)),
        ..this_boot()
    }));
    link.receive_layout(&notice, &bytes).expect("kept");
    let drives = |link: &mut Link, n, state: Option<pb::LoadState>| {
        let to = if n % 2 == 1 { ["A", "B"] } else { ["B", "A"] };
        let msg = pb::DispatchRequest {
            load: state.map(|state| pb::LoadAboard {
                state: state.into(),
                payloads: Vec::new(),
                unknown_slots: Vec::new(),
            }),
            ..navigate(&task(n), MISSION, &to, &notice)
        };
        let run = job(link, &msg).run;
        assert!(link.completed(run));
    };
    drives(&mut link, 1, Some(pb::LoadState::Unknown));
    let sent = model_set(serde_json::json!({ "fork": { "under_mm": 10 } }));
    link.take_sync(&pb::SyncRobot {
        hash: sent.hash(),
        scope: Some(pb::sync_robot::Scope::RobotSettings(settings_to_pb(&sent))),
        ..sync("e1", 1)
    })
    .expect("applied");
    let runs = |link: &Link| link.docking_of(None).fork.unwrap().under_mm;
    assert_eq!(runs(&link), 20);
    drives(&mut link, 2, Some(pb::LoadState::Laden));
    drives(&mut link, 3, None);
    assert_eq!(runs(&link), 20);
    drives(&mut link, 4, Some(pb::LoadState::Empty));
    assert_eq!(runs(&link), 10);
}

/// Limits narrowed together with the departure angle go with it: until the robot departs
/// by the new angle it is not watched by limits its old one breaks, and the next take
/// drives by both. Limits the angle in force fits go out at once.
#[test]
fn narrower_deviation_limits_come_with_the_departure_angle_they_need() {
    let limits = |heading_mrad| DeviationLimits {
        path_mm: 300,
        heading_mrad,
    };
    let sent = |heading_mrad, depart_urad: u32| RobotSettings {
        deviation: Some(limits(heading_mrad)),
        ..model_set(serde_json::json!({ "precise_drive": { "depart_urad": depart_urad } }))
    };
    let watched = |orders: &Orders| -> Vec<Option<DeviationLimits>> {
        let of = |order: &RobotOrder| match order {
            RobotOrder::SetDeviation(limits) => Some(*limits),
            _ => None,
        };
        orders.robot.iter().filter_map(of).collect()
    };
    let mut link = on_a_model();
    let (notice, bytes) = layout("F1", 2.0);
    taken(link.take_init(&pb::InitRobot {
        layout_current: Some(notice_pb(&notice)),
        ..this_boot()
    }));
    link.receive_layout(&notice, &bytes).expect("kept");
    let orders = update(&mut link, &sent(200, 80_000), 2);
    assert_eq!(watched(&orders), [Some(limits(200))]);

    link.sense_load(None, Some(true));
    let orders = update(&mut link, &sent(50, 30_000), 3);
    assert_eq!(watched(&orders), [], "it still departs by 80 mrad");
    let orders = update(&mut link, &sent(100, 30_000), 4);
    assert_eq!(watched(&orders), [Some(limits(100))]);
    let orders = update(&mut link, &sent(50, 30_000), 5);
    assert_eq!((watched(&orders), report(&link).refused), (vec![], vec![]));

    link.sense_load(None, Some(false));
    let next = job(
        &mut link,
        &navigate(&task(1), MISSION, &["A", "B"], &notice),
    );
    assert_eq!(next.deviation, Some(limits(50)));
    assert!((next.tuning.depart_rad - 0.03).abs() < 1e-9);
}

/// A sensor that stops telling leaves what it read last: a payload read aboard is still
/// there.
#[test]
fn a_load_sensor_gone_quiet_leaves_the_payload_aboard() {
    let mut link = on_a_model();
    link.sense_load(None, Some(true));
    let sent = model_set(serde_json::json!({ "fork": { "under_mm": 10 } }));
    update(&mut link, &sent, 1);
    link.sense_load(None, None);
    assert_eq!(link.docking_of(None).fork.unwrap().under_mm, 20);
    link.sense_load(None, Some(false));
    assert_eq!(link.docking_of(None).fork.unwrap().under_mm, 10);
}

/// The robot grades its alarms anew while it stands with no work, and none worse while it
/// is raised: an alarm it stood by must not turn into a stop as the settings arrive. One
/// graded as before holds nothing up, and a grade is taken back under its own alarm.
#[test]
fn an_alarm_is_graded_worse_only_once_it_is_down() {
    use probe_robot::alarm::codes::{BATTERY_SOC_CAUTION, IMU_COMM_LOSS};
    let mut link = on_a_model();
    link.sense_alarms(&ActiveAlarms::of(&[IMU_COMM_LOSS, BATTERY_SOC_CAUTION]));
    let sent = model_set(serde_json::json!({
        "alarms": { "codes": [{ "code": "IMU_COMM_LOSS", "grade": "Danger" }] },
        "battery_temperature": {
            "warning_c": 55, "danger_c": 60, "emergency_c": 65, "low_c": -20
        },
    }));
    update(&mut link, &sent, 1);
    let graded = |link: &Link| {
        let by = link.judged_by().expect("by its model");
        assert!(
            (by.battery_temperature.low_c() + 20.0).abs() < 1e-9,
            "at once"
        );
        by.alarm_table.grade(IMU_COMM_LOSS)
    };
    assert_eq!(graded(&link), AlarmGrade::Warning);
    assert_eq!(
        report(&link).waiting,
        [SettingWaiting {
            path: "alarms.IMU_COMM_LOSS.grade".into(),
            until: SettingWait::Standing,
        }]
    );
    link.sense_alarms(&ActiveAlarms::of(&[BATTERY_SOC_CAUTION]));
    assert_eq!(graded(&link), AlarmGrade::Danger);
    let answered = report(&link);
    assert_eq!((answered.waiting, answered.refused), (vec![], vec![]));
    let alarms = answered.in_force.unwrap().alarms.unwrap();
    assert_eq!(alarms.codes, sent.model.alarms.unwrap().codes);

    // A payload aboard holds back how the robot docks, not how it is judged.
    link.sense_load(None, Some(true));
    link.sense_alarms(&ActiveAlarms::of(&[IMU_COMM_LOSS]));
    let docks = model_set(serde_json::json!({ "fork": { "under_mm": 10 } }));
    update(&mut link, &docks, 2);
    let own = ModelConfig::from_toml_str(FILE)
        .unwrap()
        .judged_by()
        .unwrap();
    assert_eq!(link.judged_by(), Some(own));
    assert_eq!(link.docking_of(None).fork.unwrap().under_mm, 20);
}

/// An alarm that is up keeps all it is judged by while its worse grade waits, how long it
/// must stay clear before the robot moves on included, though that is set for every alarm.
#[test]
fn an_alarm_that_waits_for_a_worse_grade_keeps_its_resume_hold() {
    use probe_robot::alarm::codes::{IMU_COMM_LOSS, LOCALIZATION_LOST};
    let mut link = on_a_model();
    link.sense_alarms(&ActiveAlarms::of(&[LOCALIZATION_LOST]));
    let holds = |link: &Link| {
        let by = link.judged_by().expect("by its model").alarm_table;
        [LOCALIZATION_LOST, IMU_COMM_LOSS].map(|code| by.resume_hold_ms(code))
    };
    let [own, other] = holds(&link);
    let sent = model_set(serde_json::json!({ "alarms": {
        "resume_hold_ms": 9_000,
        "codes": [{ "code": "LOCALIZATION_LOST", "grade": "Emergency" }],
    }}));
    update(&mut link, &sent, 1);
    assert_ne!(other, 9_000);
    assert_eq!(holds(&link), [own, 9_000]);
    assert_eq!(
        link.judged_by()
            .unwrap()
            .alarm_table
            .grade(LOCALIZATION_LOST),
        AlarmGrade::Danger
    );
    link.sense_alarms(&ActiveAlarms::NONE);
    assert_eq!(
        link.judged_by()
            .unwrap()
            .alarm_table
            .grade(LOCALIZATION_LOST),
        AlarmGrade::Emergency
    );
    assert_eq!(report(&link).waiting, []);
}

/// How long to look for the first pose is asked once a start: a new value waits for the
/// next, and one that comes back to what this start went by waits no more.
#[test]
fn a_first_pose_timeout_waits_for_the_next_start() {
    let mut link = on_a_model();
    let looks = |ms: u32| {
        model_set(serde_json::json!({
            "start_up": { "first_pose_timeout_ms": ms },
        }))
    };
    assert_eq!(update(&mut link, &looks(60_000), 1).robot.len(), 3);
    let answered = report(&link);
    assert_eq!(
        answered.waiting,
        [SettingWaiting {
            path: "start_up.first_pose_timeout_ms".into(),
            until: SettingWait::NextStart,
        }]
    );
    assert_eq!(
        answered
            .in_force
            .unwrap()
            .start_up
            .unwrap()
            .first_pose_timeout_ms,
        Some(180_000)
    );
    update(&mut link, &looks(180_000), 2);
    assert_eq!(report(&link).waiting, []);
}

#[test]
fn a_robot_started_again_runs_by_the_settings_it_kept_before_it_hears_its_fleet() {
    let mut link = on_a_model();
    assert_eq!(link.kept_settings(), None, "nothing set yet");
    let sent = RobotSettings {
        deviation: Some(DeviationLimits {
            path_mm: 500,
            heading_mrad: 785,
        }),
        ..model_set(serde_json::json!({
            "docking": { "position_um": 8_000, "heading_urad": 9_000 },
            "faces": { "transfer_mrad": [0, 3_142] },
            "braking": { "without_regen": true },
        }))
    };
    update(&mut link, &sent, 1);
    let kept = link.kept_settings().expect("kept");
    assert_eq!(kept.model, "forklift");

    let mut again = on_a_model();
    again.restore_settings(&kept);
    assert_eq!(again.settings(), link.settings());
    assert_eq!(report(&again), report(&link));
    assert_eq!(
        state(&again).robot_settings_hash,
        Some(sent.hash()),
        "the fleet need not send them again"
    );
    assert!((again.docking_of(None).tolerance.unwrap().position_m - 0.008).abs() < 1e-9);
    assert_eq!(again.kept_settings(), Some(kept));

    // Taken back while it was up, they do not come back with the next start.
    update(&mut again, &RobotSettings::default(), 1);
    let mut third = on_a_model();
    third.restore_settings(&again.kept_settings().expect("kept, setting nothing"));
    assert_eq!(report(&third).in_force, report(&on_a_model()).in_force);
}

/// Refusing the drive settings outlasts a restart: the robot still drives by the ones it
/// held, whose speeds its own file does not know, and still takes no new work.
#[test]
fn a_robot_that_refused_its_drive_settings_still_does_after_a_restart() {
    let massed = |kg| RobotSettings {
        drive: Some(Box::new(DriveSettings {
            body_mass_kg: Some(kg),
            ..DriveSettings::default()
        })),
        ..RobotSettings::default()
    };
    let (good, bad) = (massed(120.0), massed(-1.0));
    let mut link = on_a_model();
    update(&mut link, &good, 1);
    assert_eq!(link.kept_settings().unwrap().drive, None, "taken as sent");
    update(&mut link, &bad, 2);

    let kept = link.kept_settings().expect("kept");
    let mut again = on_a_model();
    again.restore_settings(&kept);
    assert_eq!(again.settings(), Some(&good));
    assert_eq!(again.kept_settings(), Some(kept));

    let (notice, bytes) = layout("F1", 2.0);
    taken(again.take_init(&pb::InitRobot {
        layout_current: Some(notice_pb(&notice)),
        ..this_boot()
    }));
    again.receive_layout(&notice, &bytes).expect("kept");
    let work = navigate(&task(1), MISSION, &["A", "B"], &notice);
    assert_eq!(
        again.offer(&work),
        Dispatch::Refuse(DRIVE_SETTINGS_REFUSED.to_owned())
    );
    let mended = massed(150.0);
    again
        .take_sync(&pb::SyncRobot {
            hash: mended.hash(),
            scope: Some(pb::sync_robot::Scope::RobotSettings(settings_to_pb(
                &mended,
            ))),
            ..sync("e1", 3)
        })
        .expect("applied");
    take(&mut again, &work);
    assert_eq!(again.kept_settings().unwrap().drive, None);
}

/// A payload aboard outlasts a restart: the robot sets it down by what it took it in by,
/// the deviation limits its old departure angle needs beside it, and runs by the values
/// that waited once it is down.
#[test]
fn a_robot_started_again_with_a_payload_aboard_docks_as_it_took_it_in() {
    let limits = |heading_mrad| DeviationLimits {
        path_mm: 300,
        heading_mrad,
    };
    let sent = |heading_mrad, depart_urad: u32, under_mm: u32| RobotSettings {
        deviation: Some(limits(heading_mrad)),
        ..model_set(serde_json::json!({
            "precise_drive": { "depart_urad": depart_urad },
            "fork": { "under_mm": under_mm },
        }))
    };
    let runs = |link: &Link| {
        let docking = link.docking_of(None);
        let depart_mrad = (docking.tuning.depart_rad * 1e3).round();
        let under_mm = docking.fork.unwrap().under_mm;
        (under_mm, depart_mrad, link.deviation)
    };
    let restarted = |link: &Link| {
        let mut again = on_a_model();
        again.restore_settings(&link.kept_settings().expect("kept"));
        again
    };
    let old = (15, 80.0, Some(limits(200)));
    let new = (10, 30.0, Some(limits(50)));

    let mut link = on_a_model();
    update(&mut link, &sent(200, 80_000, 15), 1);
    link.transfer_begins(None);
    link.transferred(None, TransferDirection::Receive);

    // Set while it was off: nothing waited as it stopped.
    let mut set_meanwhile = restarted(&link);
    assert_eq!(runs(&set_meanwhile), old);
    update(&mut set_meanwhile, &sent(50, 30_000, 10), 1);
    assert_eq!(runs(&set_meanwhile), old);

    update(&mut link, &sent(50, 30_000, 10), 2);
    assert_eq!(runs(&link), old);
    let mut again = restarted(&link);
    assert_eq!(runs(&again), old);
    assert_eq!(report(&again), report(&link));
    assert_eq!(report(&again).waiting.len(), 2);
    assert_eq!(again.kept_settings(), link.kept_settings());
    assert_eq!(runs(&restarted(&again)), old, "and once more");

    again.sense_load(None, Some(false));
    assert_eq!((runs(&again), report(&again).waiting), (new, vec![]));
    let empty = restarted(&again);
    assert_eq!((runs(&empty), report(&empty).waiting), (new, vec![]));
}

/// Values that waited for a task to end wait for nothing after a restart, which ended it.
#[test]
fn what_waited_for_a_task_runs_from_the_next_start() {
    let mut link = on_a_model();
    let (notice, bytes) = layout("F1", 2.0);
    taken(link.take_init(&pb::InitRobot {
        layout_current: Some(notice_pb(&notice)),
        ..this_boot()
    }));
    link.receive_layout(&notice, &bytes).expect("kept");
    job(
        &mut link,
        &navigate(&task(1), MISSION, &["A", "B"], &notice),
    );
    let sent = model_set(serde_json::json!({ "fork": { "under_mm": 10 } }));
    link.take_sync(&pb::SyncRobot {
        hash: sent.hash(),
        scope: Some(pb::sync_robot::Scope::RobotSettings(settings_to_pb(&sent))),
        ..sync("e1", 1)
    })
    .expect("applied");
    assert_eq!(link.docking_of(None).fork.unwrap().under_mm, 20);

    let mut again = on_a_model();
    again.restore_settings(&link.kept_settings().expect("kept"));
    assert_eq!(again.docking_of(None).fork.unwrap().under_mm, 10);
    assert_eq!(report(&again).waiting, []);
}
