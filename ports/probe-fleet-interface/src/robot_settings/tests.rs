use serde_json::{Value, json};

use super::*;

/// Every value set, each within its limits and in order.
fn full() -> Value {
    json!({
        "start_warning": { "standstill_ms": 10_000, "warning_ms": 2_000 },
        "start_up": { "block_work_until_tested": true, "first_pose_timeout_ms": 180_000 },
        "after_charge": { "contactor": true, "steer": false, "every_charges": 3 },
        "docking": { "position_um": 10_000, "heading_urad": 20_000 },
        "fork": { "leave": { "within_mm": 50 }, "wait_ms": 30_000, "under_mm": 20, "over_mm": 30 },
        "panel": { "long_press_ms": 10_000 },
        "battery_temperature": {
            "warning_c": 50, "danger_c": 55, "emergency_c": 60, "low_c": -10
        },
        "alarms": {
            "codes": [{
                "code": "BATTERY_SOC_WARNING", "grade": "Danger", "debounce_ms": 500,
                "stop": "decelerate", "resume_hold_ms": 4_000, "slow_permille": 400,
                "blocks_work": true
            }],
            "resume_hold_ms": 3_000
        },
        "faces": { "transfer_mrad": [0, 1_571], "charge_mrad": [3_142] },
        "braking": { "without_regen": true },
        "precise_drive": {
            "align_urad": 8_727, "depart_urad": 87_266, "approach_zone_mm": 250,
            "creep_mmps": 50, "settle_mmps": 10, "stop_um": 2_000, "node_stop_um": 10_000,
            "arrive_offset_um": 5_000
        }
    })
}

fn read(value: Value) -> ModelSettings {
    serde_json::from_value(value).expect("settings")
}

/// The place of a limit's path in the JSON the settings are written as.
fn pointer(path: &str) -> String {
    let path = path.replace("alarms.codes.", "alarms.codes.0.");
    let end = if path.starts_with("faces.") { "/0" } else { "" };
    format!("/{}{end}", path.replace('.', "/"))
}

/// The settings of [`full`] with `changes` made, and what is refused of them.
fn judged(changes: &[(&str, i64)], deviation: Option<DeviationLimits>) -> Vec<SettingRefused> {
    let mut settings = full();
    for (path, value) in changes {
        *settings.pointer_mut(&pointer(path)).expect("a value there") = json!(value);
    }
    read(settings).take_refused(deviation)
}

#[test]
fn settings_within_their_limits_are_taken_and_written_as_they_were_read() {
    let mut settings = read(full());
    assert_eq!(settings.take_refused(None), []);
    assert_eq!(serde_json::to_value(&settings).unwrap(), full());
    assert_eq!(settings.groups().len(), 11);
    assert!(!settings.is_empty());
}

/// Every limit names a value there is, and is where its value stops being taken.
/// A robot that stood longer than 10 s has people near it who expect it to stay put, and
/// warns before it moves: a fleet may have it warn sooner and never later.
#[test]
fn a_fleet_puts_the_start_warning_off_by_no_more_than_ten_seconds() {
    assert_eq!(limits::STANDSTILL_MS.max, 10_000);
}

#[test]
fn every_limit_of_the_table_holds_at_both_ends() {
    for limit in limits::ALL {
        let named = limit
            .path
            .replace("alarms.codes.", "alarms.BATTERY_SOC_WARNING.");
        let out_of_range = |value: i64| {
            let mut settings = full();
            *settings
                .pointer_mut(&pointer(limit.path))
                .unwrap_or_else(|| panic!("{} names no value", limit.path)) = json!(value);
            // Below zero, an unsigned value cannot even be written.
            serde_json::from_value::<ModelSettings>(settings).map_or(true, |mut settings| {
                settings
                    .take_refused(None)
                    .contains(&SettingRefused::new(&*named, refusal::OUT_OF_RANGE))
            })
        };
        for (value, refused) in [
            (limit.min - 1, true),
            (limit.min, false),
            (limit.max, false),
            (limit.max + 1, true),
        ] {
            assert_eq!(out_of_range(value), refused, "{} = {value}", limit.path);
        }
    }
}

/// Values that do not go together are refused, each pair at its first side; equal
/// ones where the order allows them are taken.
#[test]
fn values_out_of_order_are_refused() {
    /// The values changed, the deviation limits beside them and the paths refused.
    type Case<'a> = (&'a [(&'a str, i64)], Option<DeviationLimits>, &'a [&'a str]);

    let limits = |heading_mrad| {
        Some(DeviationLimits {
            path_mm: 500,
            heading_mrad,
        })
    };
    let (align, depart) = ("precise_drive.align_urad", "precise_drive.depart_urad");
    let (settle, creep) = ("precise_drive.settle_mmps", "precise_drive.creep_mmps");
    let (warning, danger, emergency) = (
        "battery_temperature.warning_c",
        "battery_temperature.danger_c",
        "battery_temperature.emergency_c",
    );
    let cases: &[Case<'_>] = &[
        (&[(align, 20_001), (depart, 20_000)], None, &[align]),
        (&[(align, 20_000), (depart, 20_000)], None, &[]),
        (&[(settle, 21), (creep, 20)], None, &[settle]),
        (&[(settle, 20), (creep, 20)], None, &[]),
        (&[(danger, 51)], None, &[danger]),
        (&[(danger, 52)], None, &[]),
        (&[(danger, 60)], None, &[emergency]),
        (&[(warning, 62), (danger, 60)], None, &[danger, emergency]),
        (&[(depart, 87_000)], limits(87), &[depart]),
        (&[(depart, 86_999)], limits(87), &[]),
    ];
    for (changes, deviation, paths) in cases {
        let refused: Vec<SettingRefused> = paths
            .iter()
            .map(|path| SettingRefused::new(*path, refusal::CONFLICTS))
            .collect();
        assert_eq!(judged(changes, *deviation), refused, "{changes:?}");
    }
}

/// A group with one value refused is left out whole, and the others stay.
#[test]
fn a_refused_group_leaves_the_others() {
    let mut settings = full();
    settings["fork"]["wait_ms"] = json!(1);
    let mut settings = read(settings);
    assert_eq!(
        settings.take_refused(None),
        [SettingRefused::new("fork.wait_ms", refusal::OUT_OF_RANGE)]
    );
    let mut rest = full();
    rest.as_object_mut().unwrap().remove("fork");
    assert_eq!(settings, read(rest));
}

/// The docking tolerance is one pair and the battery temperatures one set of four:
/// written, one alone cannot be read; a zero, as one missing from a message reads,
/// is refused.
#[test]
fn a_set_with_one_missing_is_refused() {
    for (group, value) in [
        ("docking", "position_um"),
        ("docking", "heading_urad"),
        ("battery_temperature", "warning_c"),
        ("battery_temperature", "danger_c"),
        ("battery_temperature", "emergency_c"),
    ] {
        let mut settings = full();
        settings[group].as_object_mut().unwrap().remove(value);
        assert!(
            serde_json::from_value::<ModelSettings>(settings).is_err(),
            "{group} without {value}"
        );
        let path = format!("{group}.{value}");
        assert_eq!(
            judged(&[(&path, 0)], None),
            [SettingRefused::new(&*path, refusal::OUT_OF_RANGE)]
        );
    }
}

#[test]
fn a_face_list_holds_one_to_eight_angles() {
    let refused = |count: usize| {
        let mut settings = ModelSettings {
            faces: Some(Faces {
                transfer_mrad: Some(vec![0; count]),
                charge_mrad: None,
            }),
            ..ModelSettings::default()
        };
        !settings.take_refused(None).is_empty()
    };
    assert_eq!(
        [0, 1, 8, 9].map(refused),
        [true, false, false, true],
        "no angle, one, eight, nine"
    );
}

/// Leaving at once is a value of its own: not the file's word, which is not set.
#[test]
fn leaving_at_once_is_told_from_not_set() {
    let settings = read(json!({ "fork": { "leave": "at_once" } }));
    assert_eq!(settings.fork.unwrap().leave, Some(ForkLeave::AtOnce));
    assert_eq!(read(json!({ "fork": {} })).fork.unwrap().leave, None);
}

/// Each alarm code is refused on its own. A grade that stops the robot takes none of
/// a pause's values and no debounce; a code named twice says nothing.
#[test]
fn alarm_codes_are_judged_one_by_one() {
    let mut settings = read(json!({ "alarms": {
        "resume_hold_ms": 1,
        "codes": [
            { "code": "D", "grade": "Danger", "resume_hold_ms": 5_000 },
            { "code": "C", "grade": "Emergency", "debounce_ms": 0, "blocks_work": true },
            { "code": "B", "grade": "Critical", "debounce_ms": 5, "stop": "immediate",
              "resume_hold_ms": 5_000, "slow_permille": 500, "blocks_work": false },
            { "code": "A", "slow_permille": 0 },
            { "code": "E", "blocks_work": true },
            { "code": "E", "blocks_work": false },
            { "code": "F" }
        ]
    }}));
    let refused = settings.take_refused(None);
    let expected = [
        ("alarms.resume_hold_ms", refusal::OUT_OF_RANGE),
        ("alarms.A.slow_permille", refusal::OUT_OF_RANGE),
        ("alarms.B.debounce_ms", refusal::CONFLICTS),
        ("alarms.B.stop", refusal::CONFLICTS),
        ("alarms.B.resume_hold_ms", refusal::CONFLICTS),
        ("alarms.B.slow_permille", refusal::CONFLICTS),
        ("alarms.B.blocks_work", refusal::CONFLICTS),
        ("alarms.E", refusal::CONFLICTS),
    ]
    .map(|(path, reason)| SettingRefused::new(path, reason));
    assert_eq!(refused, expected);
    let alarms = settings.alarms.expect("the codes left");
    let codes: Vec<&str> = alarms.codes.iter().map(|c| c.code.as_str()).collect();
    assert_eq!(codes, ["C", "D"], "sorted, the one that sets nothing out");
    assert_eq!(alarms.resume_hold_ms, None);
}

/// Groups that set nothing are none, so settings that say the same are equal.
#[test]
fn groups_that_set_nothing_are_left_out() {
    let mut settings = read(json!({
        "start_warning": {}, "fork": {}, "faces": {}, "alarms": {}, "precise_drive": {}
    }));
    assert_eq!(settings.take_refused(None), []);
    assert!(settings.is_empty());
}

#[test]
fn a_key_there_is_none_of_is_refused() {
    for settings in [json!({ "forks": {} }), json!({ "fork": { "wait_s": 1 } })] {
        assert!(serde_json::from_value::<ModelSettings>(settings).is_err());
    }
}

/// [`full`] as it is written, which holds every value there is: a field added to a type
/// does not compile here until it is named, and one left out of [`full`] fails.
fn every_value() -> Value {
    let settings = read(full());
    let ModelSettings {
        start_warning:
            Some(StartWarningSettings {
                standstill_ms: Some(_),
                warning_ms: Some(_),
            }),
        start_up:
            Some(StartUpSettings {
                block_work_until_tested: Some(_),
                first_pose_timeout_ms: Some(_),
            }),
        after_charge:
            Some(AfterChargeSettings {
                contactor: Some(_),
                steer: Some(_),
                every_charges: Some(_),
            }),
        docking:
            Some(DockingSettings {
                position_um: _,
                heading_urad: _,
            }),
        fork:
            Some(ForkSettings {
                leave: Some(ForkLeave::WithinMm(_)),
                wait_ms: Some(_),
                under_mm: Some(_),
                over_mm: Some(_),
            }),
        panel: Some(PanelSettings {
            long_press_ms: Some(_),
        }),
        battery_temperature:
            Some(BatteryTemperature {
                warning_c: _,
                danger_c: _,
                emergency_c: _,
                low_c: _,
            }),
        alarms:
            Some(AlarmSettings {
                codes,
                resume_hold_ms: Some(_),
                // The site's: no model's settings are read with one.
                blocked_danger_ms: None,
            }),
        faces:
            Some(Faces {
                transfer_mrad: Some(_),
                charge_mrad: Some(_),
            }),
        braking: Some(BrakingSettings {
            without_regen: Some(_),
        }),
        precise_drive:
            Some(PreciseDriveSettings {
                align_urad: Some(_),
                depart_urad: Some(_),
                approach_zone_mm: Some(_),
                creep_mmps: Some(_),
                settle_mmps: Some(_),
                stop_um: Some(_),
                node_stop_um: Some(_),
                arrive_offset_um: Some(_),
            }),
    } = &settings
    else {
        panic!("a value is not set: {settings:?}");
    };
    let [
        AlarmSetting {
            code: _,
            grade: Some(_),
            debounce_ms: Some(_),
            stop: Some(_),
            resume_hold_ms: Some(_),
            slow_permille: Some(_),
            blocks_work: Some(_),
        },
    ] = codes.as_slice()
    else {
        panic!("a value of a code is not set: {codes:?}");
    };
    json!(settings)
}

/// How long a block stays a warning is the site's: no time at all is refused, the rest of
/// the alarms standing, and a model's settings that name it are not read at all.
#[test]
fn how_long_a_block_stays_a_warning_is_no_models_to_set() {
    let set = |ms| ModelSettings {
        alarms: Some(AlarmSettings {
            resume_hold_ms: Some(4_000),
            blocked_danger_ms: ms,
            ..AlarmSettings::default()
        }),
        ..ModelSettings::default()
    };
    let mut none = set(Some(0));
    let path = limits::BLOCKED_DANGER_MS.path;
    assert_eq!(
        none.take_refused(None),
        [SettingRefused::new(path, refusal::OUT_OF_RANGE)]
    );
    assert_eq!(none, set(None));
    let mut least = set(Some(1));
    assert_eq!(least.take_refused(None), []);
    assert_eq!(least, set(Some(1)));

    assert_eq!(json!(least)["alarms"]["blocked_danger_ms"], 1);
    assert!(serde_json::from_value::<ModelSettings>(json!(least)).is_err());
}

/// The closed list of names is what can be named: every value the settings hold, their
/// groups, and the two that stand for more than a value.
#[test]
fn every_setting_has_a_name_in_the_closed_list() {
    let mut derived: Vec<String> = ["drive", "settings", "unknown"].map(str::to_owned).to_vec();
    for (group, values) in every_value().as_object().unwrap() {
        derived.push(group.clone());
        for (value, held) in values.as_object().unwrap() {
            derived.push(format!("{group}.{value}"));
            let inner = held.as_object().or_else(|| held.get(0)?.as_object());
            let keys = inner.into_iter().flat_map(serde_json::Map::keys);
            derived.extend(
                keys.filter(|key| *key != "code")
                    .map(|key| format!("{group}.{value}.{key}")),
            );
        }
    }
    derived.sort_unstable();
    let mut listed = names::ALL.map(str::to_owned).to_vec();
    listed.sort_unstable();
    assert_eq!(derived, listed);
}

/// What the check refuses is named as it is written, an alarm's value with its code
/// apart; a name or a reason a newer robot sends is `unknown`, its own words beside it.
#[test]
fn a_refused_setting_is_named_with_its_alarm_code_apart() {
    for limit in limits::ALL {
        for refused in judged(&[(limit.path, limit.max + 1)], None) {
            let named = names::NamedRefusal::from(&refused);
            assert_eq!(json!(named)["path"], limit.path, "{refused:?}");
        }
    }
    let named = |path: &str, reason: &str| {
        json!(names::NamedRefusal::from(&SettingRefused::new(
            path, reason
        )))
    };
    let said = |path: &str, code: Option<&str>, name: &str, reason: &str| json!({ "path": path, "code": code, "name": name, "reason": reason });
    let stall = Some("MOTOR_STALL");
    let grade = "alarms.MOTOR_STALL.grade";
    assert_eq!(
        named(grade, "stop_lowered"),
        said("alarms.codes.grade", stall, grade, "stop_lowered")
    );
    assert_eq!(
        named("alarms.MOTOR_STALL", "unknown_alarm"),
        said("alarms.codes", stall, "alarms.MOTOR_STALL", "unknown_alarm")
    );
    assert_eq!(
        named("drive", "out_of_range"),
        said("drive", None, "drive", "out_of_range")
    );
    for path in [
        "charge_bands.low",
        "alarms.MOTOR_STALL.colour",
        "alarms.",
        "alarms..grade",
    ] {
        assert_eq!(
            named(path, "a_newer_word"),
            said("unknown", None, path, "unknown")
        );
    }
}

/// The defaults are settings themselves, each within its limits.
#[test]
fn the_defaults_could_be_set() {
    let mut taken = defaults();
    assert_eq!(taken.take_refused(None), []);
    assert_eq!(taken, defaults());
}

/// A slot's faces are judged as the model's own are, and a deck in which no slot sets any
/// is no deck. One that cannot be set is refused whole.
#[test]
fn a_deck_is_judged_by_the_models_faces_and_says_nothing_without_any() {
    for angles in [vec![0], vec![-1_571, 1_571], vec![3_143], vec![0; 9]] {
        let mut model = ModelSettings {
            faces: Some(Faces {
                transfer_mrad: Some(angles.clone()),
                charge_mrad: None,
            }),
            ..ModelSettings::default()
        };
        assert_eq!(
            slot_faces_refused(&angles),
            model.take_refused(None).pop(),
            "{angles:?}"
        );
    }
    assert_eq!(slot_faces_refused(&[]), None, "the model's own");

    let slots = |faces: &[(&str, &[i32])]| -> Vec<DeckSlot> {
        faces
            .iter()
            .map(|(slot, angles)| DeckSlot {
                slot: (*slot).to_owned(),
                transfer_mrad: angles.to_vec(),
            })
            .collect()
    };
    assert_eq!(deck(slots(&[("A1", &[]), ("A2", &[])])), Ok(Vec::new()));
    let sided = slots(&[("A1", &[1_571]), ("A2", &[])]);
    assert_eq!(deck(sided.clone()), Ok(sided));
    for (bad, reason) in [
        (slots(&[("A1", &[0]), ("A2", &[3_143])]), "out_of_range"),
        (slots(&[("", &[0])]), "out_of_range"),
        (slots(&[("A1", &[0]), ("A1", &[1_571])]), "conflicts"),
    ] {
        assert_eq!(deck(bad), Err(SettingRefused::new("deck", reason)));
    }
}
