//! How far a fleet may set the robot's alarms.
//!
//! A robot model's own file grades its alarms as whoever built the robot sees fit, short
//! of lowering a stop. What a fleet sets reaches every robot of the model from a console,
//! by somebody who may not know the robot, so it is held closer: it may make the robot
//! more careful than its file does, and less only where neither the robot nor its charge
//! stops by it.
//! The robot has the last word on it, as its own catalog alone says what each code is.
//! See ADR-079 and ADR-088.

use probe_fleet_interface::robot_settings::{AlarmSetting, AlarmStop, SettingRefused, refusal};
use probe_fleet_interface::state::AlarmGrade as FleetGrade;

use crate::alarm::{ActiveAlarms, AlarmCode, AlarmTable, Clears, StopMode, codes};
use crate::types::AlarmGrade;

/// The mildest grade a fleet may not lower: from here up the robot pauses or stops.
/// [`AlarmGrade::Emergency`] here leaves the pausing alarms to the fleet, and only the
/// stops held.
const HELD_FROM: AlarmGrade = AlarmGrade::Danger;

/// Codes whose handling is part of how the safety sensors and the brake are sized: the
/// distance a field leaves the robot to stop in counts on them as they are.
const SAFETY_BOUND: [AlarmCode; 10] = [
    codes::SAFETY_FIELD_SW_PROTECTIVE,
    codes::SAFETY_FIELD_SET_UNCONFIRMED,
    codes::SAFETY_FIELD_WARNING_1,
    codes::SAFETY_FIELD_WARNING_2,
    codes::SAFETY_FIELD_WARNING_3,
    codes::SAFETY_FIELD_WARNING_4,
    codes::SAFETY_SCANNER_COMM_LOSS,
    codes::BRAKE_FAULT,
    codes::BRAKE_CONTROLLER_COMM_LOSS,
    codes::BRAKE_REENGAGE_UNCONFIRMED,
];

/// Whether `code` belongs to the safety sensors or the brake, and is the robot model's
/// own to set.
#[must_use]
pub fn is_safety_bound(code: AlarmCode) -> bool {
    SAFETY_BOUND.contains(&code)
}

/// `grade` as the robot grades its alarms; one newer than this build counts as the worst.
#[must_use]
pub const fn robot_grade(grade: FleetGrade) -> AlarmGrade {
    match grade {
        FleetGrade::Caution => AlarmGrade::Caution,
        FleetGrade::Warning => AlarmGrade::Warning,
        FleetGrade::Danger => AlarmGrade::Danger,
        FleetGrade::Emergency => AlarmGrade::Emergency,
        _ => AlarmGrade::Critical,
    }
}

/// `grade` as a fleet names it.
#[must_use]
pub const fn fleet_grade(grade: AlarmGrade) -> FleetGrade {
    match grade {
        AlarmGrade::Caution => FleetGrade::Caution,
        AlarmGrade::Warning => FleetGrade::Warning,
        AlarmGrade::Danger => FleetGrade::Danger,
        AlarmGrade::Emergency => FleetGrade::Emergency,
        AlarmGrade::Critical => FleetGrade::Critical,
    }
}

/// Why a fleet does not set an alarm as it likes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Held {
    /// It belongs to the safety sensors or the brake: a fleet sets nothing of it.
    SafetyBound,
    /// It stops the robot: a fleet only raises it.
    Stop,
    /// It pauses the robot: a fleet neither lowers it nor makes the pause later or softer.
    Pause,
    /// The robot ends its charge on it: a fleet does not lower it below a warning, nor
    /// make it later.
    EndsCharge,
    /// Every robot raises it at once when the fleet restarts: a fleet raises it no further
    /// than a warning.
    LinkLost,
}

/// What keeps a fleet from setting `code` as it likes, on a robot that grades by `own`;
/// `None` when nothing does. It is the reason to show a person: [`refused`] judges.
///
/// `code` is not a retired one, which a fleet cannot name at all.
#[must_use]
pub fn held(own: &AlarmTable, code: AlarmCode) -> Option<Held> {
    let grade = own.grade(code).max(code.spec().grade);
    if is_safety_bound(code) {
        Some(Held::SafetyBound)
    } else if grade.is_full_stop() {
        Some(Held::Stop)
    } else if grade >= HELD_FROM {
        Some(Held::Pause)
    } else if ends_charge(own, code) {
        Some(Held::EndsCharge)
    } else if code == codes::FLEET_LINK_LOST {
        Some(Held::LinkLost)
    } else {
        None
    }
}

/// Whether the robot ends a charge on `code`, as on a cell's voltage above its limit.
fn ends_charge(own: &AlarmTable, code: AlarmCode) -> bool {
    own.stops_charge(&ActiveAlarms::of(&[code])).is_some()
}

/// What of `set` a robot that grades by `own`, its model file's table, does not take from
/// a fleet, and why; empty when it takes it. A code is taken or refused whole.
///
/// `set` has passed the limits every reader shares.
#[must_use]
pub fn refused(own: &AlarmTable, set: &AlarmSetting) -> Vec<SettingRefused> {
    let whole = |why| vec![SettingRefused::new(format!("alarms.{}", set.code), why)];
    let known = AlarmCode::from_name(&set.code).filter(|c| c.spec().clears != Clears::Retired);
    let Some(code) = known else {
        return whole(refusal::UNKNOWN_ALARM);
    };
    if is_safety_bound(code) {
        return whole(refusal::SAFETY_BOUND);
    }
    let held = own.grade(code);
    let grade = set.grade.map(robot_grade);
    let ends_charge = ends_charge(own, code);
    // By the catalog as by the file: a pause the file lowered may be set back to one.
    let pauses = held.max(code.spec().grade) >= HELD_FROM;
    let lowered = grade.is_some_and(|grade| {
        grade < held && (pauses || (ends_charge && grade < AlarmGrade::Warning))
    });
    // Raised to a pause or a stop, a lost link would stand every robot at once whenever
    // the fleet restarts or the wireless drops, and a stop then waits for a person at
    // each of them.
    let stands_all =
        code == codes::FLEET_LINK_LOST && grade.is_some_and(|grade| grade > AlarmGrade::Warning);
    let stops = grade.unwrap_or(held).is_full_stop();
    let later = set
        .debounce_ms
        .is_some_and(|ms| (pauses || ends_charge) && ms > own.debounce_ms(code));
    let softer = pauses
        && set.stop == Some(AlarmStop::Decelerate)
        && own.stop_mode(code) == StopMode::Immediate;
    [
        (
            "grade",
            lowered.then_some(if held.is_full_stop() {
                refusal::STOP_LOWERED
            } else {
                refusal::SAFETY_BOUND
            }),
        ),
        ("grade", stands_all.then_some(refusal::OUT_OF_RANGE)),
        (
            "debounce_ms",
            if stops && set.debounce_ms.is_some_and(|ms| ms > 0) {
                Some(refusal::CONFLICTS)
            } else {
                // As good as a lower grade for as long as it holds the alarm back.
                (!stops && later).then_some(refusal::SAFETY_BOUND)
            },
        ),
        (
            "stop",
            if stops && set.stop.is_some() {
                Some(refusal::CONFLICTS)
            } else {
                softer.then_some(refusal::SAFETY_BOUND)
            },
        ),
        (
            "resume_hold_ms",
            (stops && set.resume_hold_ms.is_some()).then_some(refusal::CONFLICTS),
        ),
        (
            "slow_permille",
            (stops && set.slow_permille.is_some()).then_some(refusal::CONFLICTS),
        ),
        (
            "blocks_work",
            (stops && set.blocks_work == Some(false)).then_some(refusal::CONFLICTS),
        ),
    ]
    .into_iter()
    .filter_map(|(value, why)| {
        Some(SettingRefused::new(
            format!("alarms.{}.{value}", set.code),
            why?,
        ))
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alarm::CATALOG;

    fn setting(code: &str) -> AlarmSetting {
        AlarmSetting {
            code: code.to_owned(),
            ..AlarmSetting::default()
        }
    }

    fn graded(code: AlarmCode, grade: FleetGrade) -> AlarmSetting {
        AlarmSetting {
            grade: Some(grade),
            ..setting(code.name())
        }
    }

    fn whys(own: &AlarmTable, set: &AlarmSetting) -> Vec<String> {
        refused(own, set).into_iter().map(|r| r.reason).collect()
    }

    /// A person is told why an alarm is held exactly where something of it is refused.
    #[test]
    fn an_alarm_is_held_exactly_where_something_of_it_is_refused() {
        use FleetGrade::{Caution, Critical, Danger, Emergency, Warning};
        let catalog = AlarmTable::catalog();
        for spec in CATALOG.iter().filter(|s| s.clears != Clears::Retired) {
            let raised = catalog.with_grade(spec.code, AlarmGrade::Danger);
            for own in [catalog, raised] {
                let taken = [Caution, Warning, Danger, Emergency, Critical]
                    .map(|grade| refused(&own, &graded(spec.code, grade)).is_empty());
                let later = AlarmSetting {
                    debounce_ms: Some(1_000),
                    ..setting(spec.name)
                };
                let free = taken == [true; 5] && refused(&own, &later).is_empty();
                let why = held(&own, spec.code);
                assert_eq!(why.is_none(), free, "{spec:?}");
                if why == Some(Held::SafetyBound) {
                    assert_eq!(taken, [false; 5], "{spec:?}");
                }
            }
            assert_eq!(robot_grade(fleet_grade(spec.grade)), spec.grade);
        }
    }

    /// Over the whole catalog: no grade a fleet sets ends up milder than the robot's own
    /// where the robot stops, pauses or ends its charge by it, and nothing of the safety sensors and the brake is
    /// taken.
    #[test]
    fn no_stop_and_no_pause_is_lowered_by_a_fleet() {
        use FleetGrade::{Caution, Critical, Danger, Emergency, Warning};
        let own = AlarmTable::catalog();
        let mut taken = 0;
        for spec in CATALOG {
            for grade in [Caution, Warning, Danger, Emergency, Critical] {
                let whys = whys(&own, &graded(spec.code, grade));
                let lowers = robot_grade(grade) < spec.grade;
                let expected = if spec.clears == Clears::Retired {
                    Some(refusal::UNKNOWN_ALARM)
                } else if is_safety_bound(spec.code) {
                    Some(refusal::SAFETY_BOUND)
                } else if spec.grade.is_full_stop() && lowers {
                    Some(refusal::STOP_LOWERED)
                } else if lowers
                    && (spec.grade == AlarmGrade::Danger
                        || own.stops_charge(&ActiveAlarms::of(&[spec.code])).is_some())
                {
                    Some(refusal::SAFETY_BOUND)
                } else if spec.code == codes::FLEET_LINK_LOST && grade > Warning {
                    Some(refusal::OUT_OF_RANGE)
                } else {
                    None
                };
                assert_eq!(
                    whys.first().map(String::as_str),
                    expected,
                    "{spec:?} {grade:?}"
                );
                taken += usize::from(expected.is_none());
            }
        }
        assert!(taken > 100, "{taken} grades taken");
    }

    #[test]
    fn a_pause_is_not_put_off_or_softened_but_may_hold_longer_or_shorter() {
        let own = AlarmTable::catalog()
            .with_debounce(codes::LOCALIZATION_LOST, 200)
            .with_stop_mode(codes::LOCALIZATION_LOST, StopMode::Immediate);
        let lost = setting("LOCALIZATION_LOST");
        assert_eq!(own.grade(codes::LOCALIZATION_LOST), AlarmGrade::Danger);
        let put_off = AlarmSetting {
            debounce_ms: Some(201),
            stop: Some(AlarmStop::Decelerate),
            ..lost.clone()
        };
        assert_eq!(
            refused(&own, &put_off),
            [
                SettingRefused::new("alarms.LOCALIZATION_LOST.debounce_ms", "safety_bound"),
                SettingRefused::new("alarms.LOCALIZATION_LOST.stop", "safety_bound"),
            ]
        );
        let sooner = AlarmSetting {
            debounce_ms: Some(100),
            stop: Some(AlarmStop::Immediate),
            resume_hold_ms: Some(1_000),
            ..lost
        };
        assert_eq!(refused(&own, &sooner), []);
    }

    /// The robot's file may have lowered a pause or raised a warning to one: a fleet goes
    /// no lower than the file did, and may name what the file says.
    #[test]
    fn a_fleet_goes_no_lower_than_the_file_where_either_pauses() {
        use FleetGrade::{Caution, Danger, Warning};
        let (lost, stage) = (codes::LOCALIZATION_LOST, codes::PIO_TIMEOUT_RECEIVE_01);
        let own = AlarmTable::catalog()
            .with_grade(lost, AlarmGrade::Warning)
            .with_grade(stage, AlarmGrade::Danger);
        assert_eq!(whys(&own, &graded(lost, Warning)), Vec::<String>::new());
        assert_eq!(whys(&own, &graded(lost, Danger)), Vec::<String>::new());
        assert_eq!(whys(&own, &graded(lost, Caution)), ["safety_bound"]);
        assert_eq!(whys(&own, &graded(stage, Warning)), ["safety_bound"]);
    }

    /// A pause the file lowered is held as one the catalog has: put off or softened by the
    /// fleet, and raised to a pause again with it, it would come late.
    #[test]
    fn a_pause_the_file_lowered_is_not_put_off_or_softened_either() {
        let lost = codes::LOCALIZATION_LOST;
        let own = AlarmTable::catalog()
            .with_grade(lost, AlarmGrade::Warning)
            .with_stop_mode(lost, StopMode::Immediate);
        assert_eq!(held(&own, lost), Some(Held::Pause));
        for grade in [None, Some(FleetGrade::Danger)] {
            let put_off = AlarmSetting {
                grade,
                debounce_ms: Some(own.debounce_ms(lost) + 1),
                stop: Some(AlarmStop::Decelerate),
                ..setting(lost.name())
            };
            assert_eq!(whys(&own, &put_off), ["safety_bound"; 2], "{grade:?}");
        }
    }

    /// A stop of the robot's own takes none of a pause's values, whether or not the fleet
    /// names its grade.
    #[test]
    fn a_stop_takes_nothing_but_a_worse_grade() {
        let own = AlarmTable::catalog();
        let stop = AlarmSetting {
            debounce_ms: Some(10),
            stop: Some(AlarmStop::Immediate),
            resume_hold_ms: Some(1_000),
            slow_permille: Some(500),
            blocks_work: Some(false),
            ..setting("BATTERY_SOC_EMERGENCY")
        };
        assert_eq!(whys(&own, &stop), ["conflicts"; 5]);
        let worse = graded(codes::BATTERY_SOC_EMERGENCY, FleetGrade::Critical);
        assert_eq!(refused(&own, &worse), []);
    }
}
