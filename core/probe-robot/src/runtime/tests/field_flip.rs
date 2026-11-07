//! A robot creeping up a straight toward the node it turns at, a robot standing on
//! the straight past that node, off its path: the robot changes down to its forward
//! set once, before the fast set's protective field reaches the one standing, and
//! never back up while it is in the look-ahead. A robot sent on as it ends a task asks
//! for its sets without leaving one unconfirmed. The scanner is a model of the
//! simulated one: the world judges the active set's fields every 20 ms and the
//! device reads them and writes the set asked for every 50 ms.

use super::*;
use crate::field_set::{FieldSet, FieldSetSpec, Situation};
use crate::field_sizing::FieldSizing;
use crate::types::Leg;

/// A conveyor-top robot's sets and sizing: forward and fast sets both reach 0.3 m/s,
/// the speed above which the fast set is asked for.
fn conveyor_top() -> FieldSetConfig {
    let sizing = FieldSizing {
        reaction_s: 0.3,
        brake_decel: 1.0,
        supplement_m: 0.15,
        obstacle_speed: 0.0,
        warning_reaction_s: 0.15,
        normal_decel: 0.5,
        normal_jerk: f64::INFINITY,
        speeding_accel: 0.0,
        creep_speed: 0.3,
        min_band_m: 0.3,
        max_reach_m: 10.0,
        max_warnings: 10,
    };
    let spec = |id, max_speed, protective_m, situations: &[Situation]| FieldSetSpec {
        set: FieldSet { id, max_speed },
        situations: situations.to_vec(),
        protective_m: Some(protective_m),
    };
    FieldSetConfig::new(
        &[
            spec(0, 0.3, 0.3, &[Situation::Standing]),
            spec(1, 0.3, 0.3, &[Situation::Forward]),
            spec(4, 1.6, 1.95, &[Situation::ForwardFast]),
            spec(2, 0.5, 0.45, &[Situation::Reverse]),
            spec(3, 0.3, 0.3, &[Situation::Rotate]),
        ],
        Some(0.3),
        None,
        None,
    )
    .unwrap()
    .sized(&sizing)
    .unwrap()
}

/// The gap from the robot's front to the standing robot's back, m; `None` when the
/// standing robot is not straight ahead.
fn gap_ahead(rt: &RobotRuntime, standing: (f64, f64)) -> Option<f64> {
    const HALF_LENGTH: f64 = 0.725;
    const HALF_WIDTHS: f64 = 0.495 + 0.6415;
    const OTHER_HALF_LENGTH: f64 = 1.05;
    let (sin, cos) = rt.theta().sin_cos();
    let (dx, dy) = (standing.0 - rt.x(), standing.1 - rt.y());
    let ahead = dx * cos + dy * sin;
    let across = -dx * sin + dy * cos;
    (ahead > 0.0 && across.abs() < HALF_WIDTHS).then_some(ahead - HALF_LENGTH - OTHER_HALF_LENGTH)
}

#[test]
fn a_robot_creeping_to_its_turn_changes_down_once_short_of_one_standing_past_it() {
    let sets = conveyor_top();
    let mut rt = RobotRuntime::new(make_config().with_field_sets(sets.clone()));
    rt.initialize().unwrap();
    // A link speed carried as an f32 lands a hair above the fast threshold.
    let slow = Leg {
        speed_limit: Some(f64::from(0.3_f32)),
        ..Leg::FREE
    };
    let turn = Leg {
        turn_at_start: true,
        ..Leg::FREE
    };
    // Released to the third node at first: the robot slows for its end and is let
    // on past the turn as it creeps.
    let task = Uuid::new_v4();
    rt.release_path(task, 3);
    rt.start_navigation(
        &TaskSpec::new(task, "navigate"),
        vec![
            Waypoint::new(3.4, 0.0),
            Waypoint::new(6.8, 0.0),
            Waypoint::new(10.2, 0.0),
            Waypoint::new(13.6, 0.0).with_leg(slow),
            Waypoint::new(17.6, 0.0).with_leg(slow),
            Waypoint::new(17.6, 4.0).with_leg(turn),
        ],
    )
    .unwrap();
    let standing = (20.9, 0.0);
    let judge = |rt: &RobotRuntime, set: Option<u8>| match (set, gap_ahead(rt, standing)) {
        (Some(id), Some(gap)) => (
            set,
            sets.plan(id).map_or(0, |p| {
                p.bounds_m
                    .iter()
                    .enumerate()
                    .filter(|(_, b)| gap < **b)
                    .fold(0u16, |w, (i, _)| w | 1 << i)
            }),
            sets.protective_of(id).is_some_and(|p| gap < p),
        ),
        _ => (set, 0, false),
    };
    let (mut active, mut asked) = (None::<u8>, None::<u8>);
    let mut report = (None::<u8>, 0u16, false);
    let mut extended = false;
    let mut changes_on_the_straight = Vec::new();
    let mut last = None;
    let mut done = false;
    for tick in 0..6000u64 {
        if !extended && rt.x() >= 8.0 && rt.current_velocity().ground_speed() <= 0.31 {
            extended = true;
            rt.release_path(task, 6);
        }
        let seen = judge(&rt, active);
        if (tick * 20) % 50 < 20 {
            report = seen;
            active = asked;
        }
        assert!(
            !report.2,
            "tick {tick}: the protective field reached it at x {}",
            rt.x()
        );
        let mut device = ActiveAlarms::NONE;
        for (i, code) in crate::alarm::WARNING_FIELDS.iter().enumerate() {
            if report.1 & (1 << i) != 0 {
                device.raise(*code);
            }
        }
        rt.set_field_report(report.0, report.1);
        rt.tick_into(20, MotionEnvelope::UNRESTRICTED, &device, |e| {
            done |= matches!(e, RuntimeEvent::NavigationCompleted { .. });
        });
        asked = rt.requested_field_set();
        if asked != last && extended && rt.theta().abs() < 1e-3 {
            changes_on_the_straight.push((last, asked));
        }
        last = asked;
        if done {
            break;
        }
    }
    assert!(done, "it reaches the end of its path");
    assert_eq!(
        changes_on_the_straight.first(),
        Some(&(Some(4), Some(1))),
        "down once: {changes_on_the_straight:?}"
    );
    assert!(
        !changes_on_the_straight[1..].contains(&(Some(1), Some(4))),
        "never back up into the room taken: {changes_on_the_straight:?}"
    );
}

/// A robot that ends one task and is sent on with the next before the scanner has
/// confirmed its standing set, at any moment of that confirmation, is never
/// unconfirmed: each set it asks for is confirmed in time. The scanner is the
/// simulated one as above, its report reaching the robot one device cycle after the
/// device read it, as it does through the safety thread: 100 to 150 ms from a request
/// to its confirmation.
#[test]
fn a_robot_sent_on_as_it_ends_a_task_leaves_no_set_unconfirmed() {
    let mut unconfirmed = Vec::new();
    for wait in 0..=10u64 {
        let mut rt = RobotRuntime::new(make_config().with_field_sets(conveyor_top()));
        rt.initialize().unwrap();
        rt.start_navigation(
            &TaskSpec::new(Uuid::new_v4(), "navigate"),
            vec![Waypoint::new(3.4, 0.0), Waypoint::new(6.8, 0.0)],
        )
        .unwrap();
        let (mut active, mut asked) = (None::<u8>, None::<u8>);
        let mut read: Vec<(u64, Option<u8>)> = Vec::new();
        let mut ended_at = None;
        let mut sent_on = false;
        for tick in 0..3000u64 {
            let now = tick * 20;
            if now % 50 < 20 {
                read.push((now, active));
                active = asked;
            }
            let report = read
                .iter()
                .rev()
                .find(|(at, _)| *at + 50 <= now)
                .and_then(|(_, set)| *set);
            rt.set_field_report(report, 0);
            let mut ended = false;
            rt.tick_into(20, MotionEnvelope::UNRESTRICTED, &ActiveAlarms::NONE, |e| {
                ended |= matches!(e, RuntimeEvent::NavigationCompleted { .. });
            });
            asked = rt.requested_field_set();
            if ended && ended_at.is_none() {
                ended_at = Some(tick);
            }
            if !sent_on && ended_at.is_some_and(|at| tick >= at + wait) {
                sent_on = true;
                rt.start_navigation(
                    &TaskSpec::new(Uuid::new_v4(), "navigate"),
                    vec![Waypoint::new(10.2, 0.0), Waypoint::new(13.6, 0.0)],
                )
                .unwrap();
            }
            if rt
                .active_alarms()
                .contains(crate::alarm::codes::SAFETY_FIELD_SET_UNCONFIRMED)
            {
                unconfirmed.push((wait * 20, now));
                break;
            }
            if sent_on && ended_at.is_some_and(|at| tick > at + wait + 100) {
                break;
            }
        }
        assert!(sent_on, "wait {wait}: the first task never ended");
    }
    assert_eq!(
        unconfirmed,
        [],
        "(sent on ms after the end, unconfirmed at ms)"
    );
}
