//! The robot alarms and what a console may set of each. See ADR-079 and ADR-088.
//!
//! What may be set is asked of the robot's own rule ([`fleet_alarms::refused`]), the one
//! the save of a robot model's settings judges by as well, so the console offers exactly
//! what is saved and holds no rule of its own.
//!
//! The catalog is the one this server was built with, and its defaults are those of no
//! particular robot: a robot of another release may know other codes, and a robot's own
//! file may grade them otherwise. The robot judges again by its own.

use std::sync::LazyLock;

use axum::routing::get;
use axum::{Json, Router};
use probe_fleet_interface::robot_settings::{AlarmSetting, AlarmStop, limits};
use probe_fleet_interface::state::{AlarmCategory, AlarmGrade};
use probe_robot::SafetySpeedLimit;
use probe_robot::alarm::{
    ActiveAlarms, AlarmCategory as RobotCategory, AlarmSpec, AlarmTable, CATALOG, Clears, StopMode,
};
use probe_robot::fleet_alarms::{self, Held};
use serde::Serialize;
use utoipa::ToSchema;

use crate::app::AppState;

const GRADES: [AlarmGrade; 5] = [
    AlarmGrade::Caution,
    AlarmGrade::Warning,
    AlarmGrade::Danger,
    AlarmGrade::Emergency,
    AlarmGrade::Critical,
];

/// Body of `GET /robot-alarm-catalog`.
#[derive(Debug, Serialize, ToSchema)]
pub struct RobotAlarmCatalog {
    /// Every alarm a robot may raise, in the catalog's order. A retired code is not
    /// among them.
    pub alarms: Vec<RobotAlarm>,
}

/// One robot alarm: what it is without any setting, and what may be set of it.
#[derive(Debug, Serialize, ToSchema)]
pub struct RobotAlarm {
    pub code: String,
    pub category: AlarmCategory,
    /// Its grade where nothing sets one.
    pub grade: AlarmGrade,
    /// How long its cause must stand before it counts, where nothing sets it.
    pub debounce_ms: u32,
    /// How it brings the robot to rest while it pauses it, where nothing sets it.
    pub stop: AlarmStop,
    /// How long its cause must stay clear before the robot moves on, where neither it nor
    /// `alarms.resume_hold_ms` is set.
    pub resume_hold_ms: u32,
    /// Why it cannot be set freely; not there for one that can.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub held: Option<AlarmHeld>,
    /// The grades it may be set to, mildest first, and what may be set beside each. With
    /// no grade set, the choice of the alarm's own `grade` holds. Empty: nothing of the
    /// alarm may be set.
    pub choices: Vec<AlarmChoice>,
}

/// Why an alarm cannot be set freely.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AlarmHeld {
    /// It belongs to the safety sensors or the brake: nothing of it may be set.
    SafetyBound,
    /// It stops the robot: its grade may only be raised.
    Stop,
    /// It pauses the robot: it may not be lowered, nor the pause made later or softer.
    Pause,
    /// The robot ends its charge on it: it may not be lowered below a warning, nor made
    /// later.
    EndsCharge,
    /// The link to the fleet, which every robot loses at once when the fleet restarts: it
    /// may not be raised past a warning.
    LinkLost,
}

/// One grade an alarm may be set to, what may be set beside it, and what the robot does at
/// that grade where the value is left open.
#[derive(Debug, Serialize, ToSchema)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each answers a question of its own"
)]
pub struct AlarmChoice {
    pub grade: AlarmGrade,
    /// The robot pauses at this grade and goes on by itself. `stop` and `resume_hold_ms`
    /// do something only where it does; at a milder grade they are saved to no effect.
    pub pauses: bool,
    /// The longest debounce that may be set: 0 = none.
    pub debounce_max_ms: u32,
    /// The ways to come to rest that may be set.
    pub stops: Vec<AlarmStop>,
    /// Whether `resume_hold_ms` may be set.
    pub resume_hold: bool,
    /// Whether `slow_permille` may be set.
    pub slow: bool,
    /// The share of its speed the grade itself leaves the robot, thousandths. A
    /// `slow_permille` above it changes nothing: the stricter of the two holds.
    pub grade_slow_permille: u32,
    /// What `blocks_work` may be set to.
    pub blocks_work: Vec<bool>,
    /// Whether the robot refuses new work at this grade where `blocks_work` is not set.
    pub grade_blocks_work: bool,
}

/// Everything in it is known when the server is built, so it is worked out once.
static ALARMS: LazyLock<RobotAlarmCatalog> = LazyLock::new(|| {
    let own = AlarmTable::catalog();
    RobotAlarmCatalog {
        alarms: CATALOG
            .iter()
            .filter(|spec| spec.clears != Clears::Retired)
            .map(|spec| alarm(&own, spec))
            .collect(),
    }
});

/// The robot alarm catalog route.
pub fn routes() -> Router<AppState> {
    Router::new().route("/robot-alarm-catalog", get(catalog))
}

#[utoipa::path(
    get, path = "/robot-alarm-catalog", tag = "robot-models",
    responses((status = 200, body = RobotAlarmCatalog)),
)]
async fn catalog() -> Json<&'static RobotAlarmCatalog> {
    Json(&ALARMS)
}

fn alarm(own: &AlarmTable, spec: &AlarmSpec) -> RobotAlarm {
    RobotAlarm {
        code: spec.name.to_owned(),
        category: category(spec.category),
        grade: fleet_alarms::fleet_grade(own.grade(spec.code)),
        debounce_ms: own.debounce_ms(spec.code),
        stop: match own.stop_mode(spec.code) {
            StopMode::Decelerate => AlarmStop::Decelerate,
            StopMode::Immediate => AlarmStop::Immediate,
        },
        resume_hold_ms: own.resume_hold_ms(spec.code),
        held: fleet_alarms::held(own, spec.code).map(|held| match held {
            Held::SafetyBound => AlarmHeld::SafetyBound,
            Held::Stop => AlarmHeld::Stop,
            Held::Pause => AlarmHeld::Pause,
            Held::EndsCharge => AlarmHeld::EndsCharge,
            Held::LinkLost => AlarmHeld::LinkLost,
        }),
        choices: GRADES
            .into_iter()
            .filter_map(|grade| choice(own, spec, grade))
            .collect(),
    }
}

/// What may be set beside `grade`, found by asking for each value; `None` when the grade
/// itself may not be set.
fn choice(own: &AlarmTable, spec: &AlarmSpec, grade: AlarmGrade) -> Option<AlarmChoice> {
    let takes = |values: AlarmSetting| {
        let set = AlarmSetting {
            code: spec.name.to_owned(),
            grade: Some(grade),
            ..values
        };
        fleet_alarms::refused(own, &set).is_empty()
    };
    if !takes(AlarmSetting::default()) {
        return None;
    }
    // An alarm that may be made no later takes no more than it has without a setting.
    let debounce_max_ms = [
        end(limits::ALARM_DEBOUNCE_MS.max),
        own.debounce_ms(spec.code),
    ]
    .into_iter()
    .find(|ms| {
        takes(AlarmSetting {
            debounce_ms: Some(*ms),
            ..AlarmSetting::default()
        })
    })
    .unwrap_or(0);
    let robot_grade = fleet_alarms::robot_grade(grade);
    let graded = own.with_grade(spec.code, robot_grade);
    Some(AlarmChoice {
        grade,
        pauses: graded.pause(&ActiveAlarms::of(&[spec.code])).is_some(),
        debounce_max_ms,
        stops: [AlarmStop::Decelerate, AlarmStop::Immediate]
            .into_iter()
            .filter(|stop| {
                takes(AlarmSetting {
                    stop: Some(*stop),
                    ..AlarmSetting::default()
                })
            })
            .collect(),
        resume_hold: takes(AlarmSetting {
            resume_hold_ms: Some(end(limits::ALARM_CODE_RESUME_HOLD_MS.min)),
            ..AlarmSetting::default()
        }),
        slow: takes(AlarmSetting {
            slow_permille: Some(end(limits::ALARM_SLOW_PERMILLE.min)),
            ..AlarmSetting::default()
        }),
        grade_slow_permille: permille(SafetySpeedLimit::for_grade(Some(robot_grade)).factor()),
        blocks_work: [false, true]
            .into_iter()
            .filter(|blocks| {
                takes(AlarmSetting {
                    blocks_work: Some(*blocks),
                    ..AlarmSetting::default()
                })
            })
            .collect(),
        grade_blocks_work: graded.blocks_work(spec.code),
    })
}

/// An end of a limit, in the type its value is set in.
fn end(of_limit: i64) -> u32 {
    u32::try_from(of_limit).unwrap_or(0)
}

/// `share`, between none and all, in thousandths.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to 0 to 1000"
)]
fn permille(share: f64) -> u32 {
    (share * 1e3).round().clamp(0.0, 1e3) as u32
}

const fn category(category: RobotCategory) -> AlarmCategory {
    match category {
        RobotCategory::Power => AlarmCategory::Power,
        RobotCategory::Drive => AlarmCategory::Drive,
        RobotCategory::SafetySensor => AlarmCategory::SafetySensor,
        RobotCategory::Communication => AlarmCategory::Communication,
        RobotCategory::Localization => AlarmCategory::Localization,
        RobotCategory::Payload => AlarmCategory::Payload,
        RobotCategory::System => AlarmCategory::System,
        RobotCategory::Other => AlarmCategory::Other,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::super::robot_settings::judged;
    use super::*;

    fn entry(code: &str) -> Value {
        let alarm = ALARMS.alarms.iter().find(|alarm| alarm.code == code);
        json!(alarm.unwrap_or_else(|| panic!("no {code}")))
    }

    fn grades(entry: &Value) -> Vec<&str> {
        let choices = entry["choices"].as_array().unwrap().iter();
        choices.map(|c| c["grade"].as_str().unwrap()).collect()
    }

    #[test]
    fn an_alarm_says_why_it_is_held_and_which_grades_are_left() {
        for (code, held, left) in [
            ("BRAKE_FAULT", Some("safety_bound"), &[][..]),
            (
                "BATTERY_SOC_EMERGENCY",
                Some("stop"),
                &["Emergency", "Critical"],
            ),
            (
                "LOCALIZATION_LOST",
                Some("pause"),
                &["Danger", "Emergency", "Critical"],
            ),
            (
                "BMS_CELL_OV_WARNING",
                Some("ends_charge"),
                &["Warning", "Danger", "Emergency", "Critical"],
            ),
            (
                "FLEET_LINK_LOST",
                Some("link_lost"),
                &["Caution", "Warning"],
            ),
            (
                "BATTERY_SOC_WARNING",
                None,
                &["Caution", "Warning", "Danger", "Emergency", "Critical"],
            ),
        ] {
            let entry = entry(code);
            assert_eq!(entry["held"].as_str(), held, "{code}");
            assert_eq!(grades(&entry), left, "{code}");
        }
        assert!(ALARMS.alarms.iter().all(|a| a.code != "PIO_TIMEOUT"));
    }

    /// Over the whole catalog, beside each grade offered: a value the catalog offers is
    /// saved, and one it does not is refused.
    #[test]
    fn the_values_offered_beside_a_grade_are_the_values_that_are_saved() {
        let mut asked = 0;
        for alarm in &ALARMS.alarms {
            for choice in &alarm.choices {
                let mut saved = |value: &str, set: Value, offered: bool| {
                    let code = json!({
                        "code": alarm.code, "grade": choice.grade, value: set
                    });
                    let sent = json!({ "alarms": { "codes": [code] } });
                    let (_, refused) = judged(&sent, None);
                    assert_eq!(refused.is_empty(), offered, "{sent}: {refused:?}");
                    asked += 1;
                };
                let longest = choice.debounce_max_ms;
                saved("debounce_ms", json!(longest), true);
                saved("debounce_ms", json!(longest + 1), false);
                for stop in [AlarmStop::Decelerate, AlarmStop::Immediate] {
                    saved("stop", json!(stop), choice.stops.contains(&stop));
                }
                saved("resume_hold_ms", json!(60_000), choice.resume_hold);
                saved("slow_permille", json!(1_000), choice.slow);
                for blocks in [false, true] {
                    saved(
                        "blocks_work",
                        json!(blocks),
                        choice.blocks_work.contains(&blocks),
                    );
                }
            }
        }
        assert!(asked > 4_000, "{asked} values asked");
    }

    #[test]
    fn a_choice_says_what_goes_with_the_grade_and_what_the_grade_does_by_itself() {
        let warning = entry("BATTERY_SOC_WARNING");
        assert_eq!(warning["category"], "power");
        assert_eq!(warning["debounce_ms"], 0);
        assert_eq!(warning["stop"], "decelerate");
        assert_eq!(warning["resume_hold_ms"], 3_000);
        assert_eq!(
            warning["choices"][1],
            json!({
                "grade": "Warning", "pauses": false, "debounce_max_ms": 60_000,
                "stops": ["decelerate", "immediate"], "resume_hold": true,
                "slow": true, "grade_slow_permille": 500,
                "blocks_work": [false, true], "grade_blocks_work": false,
            })
        );
        assert_eq!(warning["choices"][2]["pauses"], true);
        assert_eq!(warning["choices"][2]["grade_blocks_work"], true);
        assert_eq!(
            warning["choices"][3],
            json!({
                "grade": "Emergency", "pauses": false, "debounce_max_ms": 0,
                "stops": [], "resume_hold": false,
                "slow": false, "grade_slow_permille": 0,
                "blocks_work": [true], "grade_blocks_work": true,
            })
        );
        let lost = entry("LOCALIZATION_LOST");
        assert_eq!(
            lost["choices"][0]["debounce_max_ms"], 0,
            "a pause is not put off"
        );
    }
}
