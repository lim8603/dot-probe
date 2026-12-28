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

/// How long a robot stands blocked before its alarm rises, with nothing set.
const RISES_MS: u64 = 180_000;

/// A runtime on its catalog's own grades, under way.
fn on_the_catalog() -> RobotRuntime {
    let mut rt = make_runtime();
    go(&mut rt);
    drive(&mut rt, &ActiveAlarms::NONE, 3_000);
    rt
}

/// Blocked, the robot tells of it as a warning; once it has got no farther for the time
/// set it is a danger, and none once the field clears.
#[test]
fn a_block_is_a_warning_that_rises_with_time_and_falls_as_it_clears() {
    let mut rt = on_the_catalog();
    drive(&mut rt, &protective_breach(), RISES_MS - 1_000);
    assert_eq!(rt.grade, Some(AlarmGrade::Warning));
    drive(&mut rt, &protective_breach(), 2_000);
    assert_eq!(rt.grade, Some(AlarmGrade::Danger));
    drive(&mut rt, &ActiveAlarms::NONE, 20);
    assert_eq!(rt.grade, None);
}

/// A field that clears for a moment and is breached again leaves the robot where it
/// was: the time runs on from the first block.
#[test]
fn a_block_that_comes_and_goes_on_the_spot_rises_as_one() {
    let mut rt = on_the_catalog();
    let at = rt.x();
    for _ in 0..17 {
        drive(&mut rt, &protective_breach(), 8_000);
        assert_eq!(rt.grade, Some(AlarmGrade::Warning));
        drive(&mut rt, &ActiveAlarms::NONE, 2_000);
    }
    assert!((rt.x() - at).abs() < 1e-9, "it never got away");
    drive(&mut rt, &protective_breach(), 12_000);
    assert_eq!(rt.grade, Some(AlarmGrade::Danger));
}

/// A robot that creeps on and is stopped again within half a metre has not got away; one
/// that got farther starts its time anew.
#[test]
fn only_a_robot_that_got_on_starts_its_time_anew() {
    for (off_ms, gets_on) in [(3_600, false), (6_000, true)] {
        let mut rt = on_the_catalog();
        let at = rt.x();
        drive(&mut rt, &protective_breach(), 172_000);
        drive(&mut rt, &ActiveAlarms::NONE, off_ms);
        let far = rt.x() - at;
        assert!(far > 0.005 && (far > 0.5) == gets_on, "{far} m");
        drive(&mut rt, &protective_breach(), 9_000);
        let risen = rt.grade == Some(AlarmGrade::Danger);
        assert_eq!(risen, !gets_on, "{far} m on");
    }
}

/// How long the robot stands and how long of it it warns once `rt`'s field is clear.
fn stands_and_warns(rt: &mut RobotRuntime) -> (u64, u64) {
    use probe_device::IndicatorMode;

    let (mut stood_ms, mut warned_ms) = (0, 0);
    while rt.current_velocity().is_stopped() && stood_ms < 10_000 {
        drive(rt, &ActiveAlarms::NONE, 20);
        stood_ms += 20;
        warned_ms += 20 * u64::from(rt.indicator_mode() == IndicatorMode::StartWarning);
    }
    (stood_ms, warned_ms)
}

/// Stopped for longer than a start is warned after, the robot warns through the end of
/// the resume hold and drives as the hold is out, not a warning later. Stopped for less
/// it is not warned of.
#[test]
fn the_start_warning_runs_out_with_the_resume_hold() {
    for (blocked_ms, warns_ms) in [(12_000, 2_000), (8_000, 2_000), (5_000, 0)] {
        let mut rt = warned_runtime();
        go(&mut rt);
        drive(&mut rt, &ActiveAlarms::NONE, 4_000);
        drive(&mut rt, &protective_breach(), blocked_ms);
        let stands = stands_and_warns(&mut rt);
        assert_eq!(stands, (3_000, warns_ms), "blocked {blocked_ms} ms");
    }
}

/// A breach while the robot warns starts the hold and the warning from the beginning.
#[test]
fn a_breach_during_the_warning_starts_the_hold_and_the_warning_again() {
    let mut rt = warned_runtime();
    go(&mut rt);
    drive(&mut rt, &ActiveAlarms::NONE, 4_000);
    drive(&mut rt, &protective_breach(), 12_000);
    drive(&mut rt, &ActiveAlarms::NONE, 2_500);
    assert!(rt.start_warning.is_warning());
    drive(&mut rt, &protective_breach(), 20);
    assert!(!rt.start_warning.is_warning(), "the warning is dropped");
    assert_eq!(stands_and_warns(&mut rt), (3_000, 2_000));
}

/// Only the field's own resume is warned of ahead: with another alarm in the pause, or a
/// speed of 0 from the fleet, the robot warns as it is about to move and not before.
#[test]
fn a_pause_of_another_alarm_is_warned_of_after_its_hold() {
    let mut rt = warned_runtime();
    go(&mut rt);
    drive(&mut rt, &ActiveAlarms::NONE, 4_000);
    let mut both = protective_breach();
    both.raise(codes::BMS_COMMUNICATION_LOST);
    drive(&mut rt, &both, 1_000);
    drive(&mut rt, &protective_breach(), 11_000);
    assert_eq!(stands_and_warns(&mut rt), (5_000, 2_000));

    drive(&mut rt, &ActiveAlarms::NONE, 2_000);
    drive(&mut rt, &protective_breach(), 12_000);
    rt.set_fleet_speed_cap(1, Some(0));
    assert_eq!(stands_and_warns(&mut rt), (10_000, 0), "nowhere to go");
}

/// While the block is a warning the robot takes new work, and once it is a danger none;
/// each grade is told of as it comes.
#[test]
fn a_block_keeps_new_work_away_once_it_is_a_danger() {
    let code = codes::SAFETY_FIELD_SW_PROTECTIVE;
    let mut rt = on_the_catalog();
    rt.set_blocked_danger_ms(20_000);
    let blocking = |rt: &RobotRuntime| rt.alarm_table.blocking(rt.active_alarms());
    let told = |events: Vec<RuntimeEvent>| {
        let grade = |e: RuntimeEvent| match e {
            RuntimeEvent::AlarmRaised { code: c, grade }
            | RuntimeEvent::AlarmRegraded { code: c, grade } => (c == code).then_some(grade),
            _ => None,
        };
        events.into_iter().filter_map(grade).collect::<Vec<_>>()
    };
    let events = drive(&mut rt, &protective_breach(), 20_000);
    assert_eq!(told(events), [AlarmGrade::Warning]);
    assert_eq!(blocking(&rt), None);
    let events = drive(&mut rt, &protective_breach(), 1_000);
    assert_eq!(told(events), [AlarmGrade::Danger]);
    assert_eq!(blocking(&rt), Some(code));
    assert_eq!(rt.active_alarms().iter().collect::<Vec<_>>(), [code]);
}

/// The time outlives the path it began on, so a robot sent on one task after another
/// from the spot it is blocked at rises to a danger; one that got to its path's end was
/// blocked no more.
#[test]
fn a_new_path_does_not_start_the_time_anew_but_arriving_does() {
    let mut rt = on_the_catalog();
    drive(&mut rt, &protective_breach(), 100_000);
    rt.cancel_task();
    // Idle, it is blocked from nothing: the time stands still.
    drive(&mut rt, &protective_breach(), 200_000);
    assert_eq!(rt.grade, Some(AlarmGrade::Warning));
    go(&mut rt);
    drive(&mut rt, &protective_breach(), 81_000);
    assert_eq!(rt.grade, Some(AlarmGrade::Danger));

    let mut rt = make_runtime();
    let near = |rt: &mut RobotRuntime, x: f64| {
        let task = TaskSpec::new(Uuid::new_v4(), "navigate");
        rt.start_navigation(&task, vec![Waypoint::new(x, 0.0)])
            .unwrap();
    };
    near(&mut rt, 0.3);
    drive(&mut rt, &protective_breach(), 170_000);
    drive(&mut rt, &ActiveAlarms::NONE, 30_000);
    assert_eq!(rt.run_state(), RobotRunState::Idle, "arrived");
    near(&mut rt, 50.0);
    drive(&mut rt, &protective_breach(), 20_000);
    assert_eq!(rt.grade, Some(AlarmGrade::Warning));
}

/// A robot its fleet holds is not blocked meanwhile; let go, its time runs on.
#[test]
fn a_hold_does_not_count_as_blocked() {
    let mut rt = on_the_catalog();
    rt.set_held(true);
    drive(&mut rt, &protective_breach(), 200_000);
    assert_eq!(rt.grade, Some(AlarmGrade::Warning));
    rt.set_held(false);
    drive(&mut rt, &protective_breach(), 181_000);
    assert_eq!(rt.grade, Some(AlarmGrade::Danger));
}

/// Paused on by another alarm once the field is clear, the robot is not blocked: the time
/// stands still until it means to move again.
#[test]
fn another_alarms_pause_does_not_count_as_blocked() {
    let mut rt = on_the_catalog();
    drive(&mut rt, &protective_breach(), 1_000);
    drive(&mut rt, &ActiveAlarms::NONE, 1_000);
    let lost = ActiveAlarms::of(&[codes::BMS_COMMUNICATION_LOST]);
    drive(&mut rt, &lost, 200_000);
    drive(&mut rt, &protective_breach(), 1_000);
    assert_eq!(rt.grade, Some(AlarmGrade::Warning));
}

/// With nowhere to go, at the end of what it was let drive or held to a speed of 0, the
/// robot is not blocked however long its field is breached. Let go on under the breach it
/// is from then: what stops it is the field, though it has not moved since.
#[test]
fn a_robot_with_nowhere_to_go_is_blocked_only_once_it_is_let_go_on() {
    for (by_cap, on_the_way) in [(false, false), (true, false), (true, true)] {
        let mut rt = make_runtime();
        let task = Uuid::new_v4();
        rt.release_path(task, 1);
        let path = vec![Waypoint::new(2.0, 0.0), Waypoint::new(50.0, 0.0)];
        rt.start_path(task, path).0.unwrap();
        if by_cap {
            rt.release_path(task, 2);
        }
        drive(&mut rt, &ActiveAlarms::NONE, 2_000);
        if on_the_way {
            // The field stops it first, and the fleet holds it to 0 after.
            drive(&mut rt, &protective_breach(), 1_000);
        }
        if by_cap {
            rt.set_fleet_speed_cap(1, Some(0));
        }
        if !on_the_way {
            drive(&mut rt, &ActiveAlarms::NONE, 20_000);
        }
        let what = format!("by cap {by_cap}, on the way {on_the_way}");
        drive(&mut rt, &protective_breach(), RISES_MS + 20_000);
        assert_eq!(rt.grade, Some(AlarmGrade::Warning), "{what}");

        if by_cap {
            rt.set_fleet_speed_cap(1, None);
        } else {
            rt.release_path(task, 2);
        }
        drive(&mut rt, &protective_breach(), RISES_MS - 2_000);
        assert_eq!(rt.grade, Some(AlarmGrade::Warning), "{what}: let go on");
        drive(&mut rt, &protective_breach(), 3_000);
        assert_eq!(rt.grade, Some(AlarmGrade::Danger), "{what}: blocked");
    }
}

/// Stopped by its field on any motion of its path, a turn on the spot and a turn a cancel
/// waits on among them, the robot means to go on and is blocked.
#[test]
fn a_robot_its_field_stopped_mid_turn_is_blocked() {
    for cancelled in [false, true] {
        let mut rt = make_runtime();
        turning(&mut rt);
        if cancelled {
            rt.cancel_task();
        }
        drive(&mut rt, &protective_breach(), RISES_MS + 1_000);
        assert_eq!(rt.grade, Some(AlarmGrade::Danger), "cancelled {cancelled}");
    }
}

/// A block that is over is forgotten once the robot has stood by, its field clear, for as
/// long as a block takes to rise: the next one on the spot is a new one. A shorter rest,
/// or one with the field breached, is still the same block.
#[test]
fn a_block_is_forgotten_after_a_long_rest_with_the_field_clear() {
    for (rest_ms, breached, forgotten) in [
        (RISES_MS + 1_000, false, true),
        (RISES_MS - 1_000, false, false),
        (RISES_MS + 1_000, true, false),
    ] {
        let mut rt = on_the_catalog();
        drive(&mut rt, &protective_breach(), RISES_MS + 5_000);
        rt.cancel_task();
        let field = if breached {
            protective_breach()
        } else {
            ActiveAlarms::NONE
        };
        drive(&mut rt, &field, rest_ms);
        assert_eq!(rt.run_state(), RobotRunState::Idle);
        go(&mut rt);
        drive(&mut rt, &protective_breach(), 1_000);
        let risen = rt.grade == Some(AlarmGrade::Danger);
        assert_eq!(risen, !forgotten, "rest {rest_ms} ms, breached {breached}");
    }
}

/// Neither the clear moments of a robot that stops and starts on the spot nor its rests
/// between one task and the next add up to a rest.
#[test]
fn short_rests_do_not_add_up_to_one() {
    let mut rt = on_the_catalog();
    for _ in 0..8 {
        drive(&mut rt, &protective_breach(), 20_000);
        rt.cancel_task();
        drive(&mut rt, &ActiveAlarms::NONE, 60_000);
        go(&mut rt);
    }
    drive(&mut rt, &protective_breach(), 21_000);
    assert_eq!(rt.grade, Some(AlarmGrade::Danger));
}

/// Held by its fleet for long with the field clear, the robot rests as an idle one does.
#[test]
fn a_long_hold_with_the_field_clear_forgets_a_block_too() {
    let mut rt = on_the_catalog();
    drive(&mut rt, &protective_breach(), 170_000);
    rt.set_held(true);
    drive(&mut rt, &ActiveAlarms::NONE, 600_000);
    rt.set_held(false);
    drive(&mut rt, &protective_breach(), 20_000);
    assert_eq!(rt.grade, Some(AlarmGrade::Warning));
}
