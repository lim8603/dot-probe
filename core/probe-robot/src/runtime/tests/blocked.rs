//! A robot stopped by its software protective field: it stands at once and goes on by
//! itself whatever the alarm is graded. See ADR-079.

use super::*;

/// A runtime grading the protective field's alarm `grade`, driving down a long straight
/// at speed, its start warning off.
fn under_way(grade: AlarmGrade) -> RobotRuntime {
    let table = AlarmTable::catalog().with_grade(codes::SAFETY_FIELD_SW_PROTECTIVE, grade);
    let mut rt = RobotRuntime::new(make_config().with_alarm_table(table));
    rt.initialize().unwrap();
    go(&mut rt);
    drive(&mut rt, &ActiveAlarms::NONE, 3_000);
    assert!(rt.current_velocity().speed() > 0.3, "under way");
    rt
}

/// The stop is the field's own and not its grade's: graded below a pause it stops the
/// robot in the tick the field is breached all the same, and the robot goes on by itself
/// once the field has stayed clear for the resume hold.
#[test]
fn a_protective_field_stops_the_robot_at_once_whatever_its_grade() {
    for grade in [AlarmGrade::Danger, AlarmGrade::Warning, AlarmGrade::Caution] {
        let mut rt = under_way(grade);
        let free = rt.current_velocity().speed();
        let events = drive(&mut rt, &protective_breach(), 20);
        assert!(rt.current_velocity().is_stopped(), "{grade:?}: at once");
        let code = codes::SAFETY_FIELD_SW_PROTECTIVE;
        assert!(
            events
                .iter()
                .any(|e| matches!(e, RuntimeEvent::SafetyPaused { code: c } if *c == code)),
            "{grade:?}: it says what paused it"
        );
        let at = rt.x();
        drive(&mut rt, &protective_breach(), 5_000);
        drive(&mut rt, &ActiveAlarms::NONE, 2_900);
        assert!(rt.is_safety_paused(), "{grade:?}: the resume hold");
        assert!((rt.x() - at).abs() < 1e-9, "{grade:?}: it stood");
        drive(&mut rt, &ActiveAlarms::NONE, 3_100);
        assert!(
            rt.current_velocity().speed() >= free - 1e-9,
            "{grade:?}: it goes on, slowed by nothing"
        );
    }
}
