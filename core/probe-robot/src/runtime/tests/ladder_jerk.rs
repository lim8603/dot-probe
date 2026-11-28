//! A robot that speeds up and slows down under a jerk climbs and drops the forward
//! ladder without ever driving faster than the set the scanner confirmed: an obstacle
//! that turns up ahead, at whatever distance and whether the robot is speeding up or
//! cruising, drops it rung by rung, and once the obstacle goes it climbs again. One
//! slowing down to stand never climbs on the way. The scanner is a model of the
//! simulated one: the world judges the active set's fields every 20 ms and the device
//! reads them and writes the set asked for every 50 ms.

use super::*;
use crate::field_set::{FieldSet, FieldSetSpec, Situation};
use crate::field_sizing::FieldSizing;
use crate::types::{DriveMethod, DriveProfile};

/// The seed models' sets: a creeping forward set, and fast rungs of 0.86, 1.23, 1.52
/// and 1.6 m/s, the warning fields drawn for a slowing at 0.5 m/s² under `jerk` (m/s³)
/// and a speeding up at 0.8 m/s².
fn seed_ladder(jerk: f64) -> FieldSetConfig {
    let sizing = FieldSizing {
        reaction_s: 0.3,
        brake_decel: 1.0,
        supplement_m: 0.15,
        obstacle_speed: 0.0,
        warning_reaction_s: 0.15,
        normal_decel: 0.5,
        normal_jerk: jerk,
        speeding_accel: 0.8,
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
            spec(5, 0.86, 0.8, &[Situation::ForwardFast]),
            spec(6, 1.23, 1.3, &[Situation::ForwardFast]),
            spec(7, 1.52, 1.8, &[Situation::ForwardFast]),
            spec(2, 0.5, 0.45, &[Situation::Reverse]),
            spec(3, 0.3, 0.3, &[Situation::Rotate]),
        ],
        Some(0.3),
        None,
        Some(200),
    )
    .unwrap()
    .sized(&sizing)
    .unwrap()
}

/// What one run under a jerk saw.
#[derive(Debug, Default)]
struct LadderRun {
    /// Changes down the robot asked for, by the sets changed from and to and whether it
    /// was still speeding up.
    downs: std::collections::BTreeMap<(u8, u8, bool), u32>,
    ups: u32,
    /// The most the robot was over the confirmed set's top speed, m/s.
    worst_over: f64,
    /// Ticks the overspeed alarm stood.
    overspeed_ticks: u32,
    protective: u32,
}

/// Drives the seed ladder 6 km straight ahead in tasks of 30 to 120 m, standing at the
/// end of each and setting off again, slowing at 0.55 m/s² under `jerk` and speeding up
/// at 0.8 m/s², while obstacles turn up ahead one after another: each at a
/// distance and a moment drawn from a fixed sequence, 0.5 to 3 s after the last went,
/// gone once the robot has slowed to the forward set's creep or has come within 0.2 m
/// of the protective field.
#[allow(
    clippy::too_many_lines,
    reason = "one loop that plays the obstacles, the scanner and the tasks against the robot"
)]
fn run_ladder(jerk: f64) -> LadderRun {
    let sets = seed_ladder(jerk);
    let top_of = |id: u8| match id {
        4 => 1.6,
        5 => 0.86,
        6 => 1.23,
        7 => 1.52,
        2 => 0.5,
        _ => 0.3,
    };
    // No simulated drain: an empty pack would stop the robot long before the run ends.
    let mut rt = RobotRuntime::new(
        make_config()
            .with_velocity_limits(1.6, 3.0)
            .with_field_sets(sets.clone())
            .with_battery_from_device(),
    );
    let mut profile = DriveProfile::for_method(DriveMethod::Straight);
    (profile.max_linear_speed, profile.linear_accel) = (1.6, 0.8);
    (profile.linear_decel, profile.linear_jerk) = (0.55, jerk);
    rt.shaper.set_profile(profile);
    rt.initialize().unwrap();

    let mut run = LadderRun::default();
    // A fixed pseudo-random sequence: the same run every time.
    let mut state: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = |lo: f64, hi: f64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        #[allow(clippy::cast_precision_loss, reason = "a fraction of the full range")]
        let unit = (state >> 11) as f64 / (1u64 << 53) as f64;
        unit.mul_add(hi - lo, lo)
    };
    let mut obstacle: Option<f64> = None;
    let (mut clear_ticks, mut creeping) = (0u32, 0u32);
    let (mut active, mut asked) = (None::<u8>, None::<u8>);
    let mut report = (None::<u8>, 0u16, false);
    let mut last_asked = None;
    let mut done = true;
    for tick in 0..600_000u64 {
        if rt.x() > 5990.0 {
            break;
        }
        if done {
            let end = (rt.x() + next(30.0, 120.0)).min(6000.0);
            rt.start_navigation(
                &TaskSpec::new(Uuid::new_v4(), "navigate"),
                vec![Waypoint::new(end, 0.0)],
            )
            .unwrap();
            done = false;
        }
        let speed = rt.current_velocity().ground_speed();
        match obstacle {
            None => {
                clear_ticks += 1;
                // Clear for 0.5 to 3 s, so the robot is caught at every stage of speeding up.
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                if clear_ticks >= next(25.0, 150.0) as u32 {
                    let protective = active.and_then(|id| sets.protective_of(id)).unwrap_or(0.3);
                    obstacle = Some(rt.x() + 0.725 + protective + next(0.3, 10.0));
                    clear_ticks = 0;
                }
            }
            Some(at) => {
                let gap = at - rt.x() - 0.725;
                let protective = active.and_then(|id| sets.protective_of(id)).unwrap_or(0.3);
                // Held a second into the creep, so the robot changes down to the forward
                // set too.
                creeping = if speed <= 0.31 { creeping + 1 } else { 0 };
                if creeping >= 50 || gap < protective + 0.2 {
                    obstacle = None;
                    creeping = 0;
                }
            }
        }
        let seen = match (active, obstacle) {
            (Some(id), Some(at)) => {
                let gap = at - rt.x() - 0.725;
                let warnings = sets.plan(id).map_or(0, |p| {
                    p.bounds_m
                        .iter()
                        .take(16)
                        .enumerate()
                        .filter(|(_, b)| gap < **b)
                        .fold(0u16, |w, (i, _)| w | 1 << i)
                });
                (
                    active,
                    warnings,
                    sets.protective_of(id).is_some_and(|p| gap < p),
                )
            }
            _ => (active, 0, false),
        };
        if (tick * 20) % 50 < 20 {
            report = seen;
            active = asked;
        }
        run.protective += u32::from(report.2);
        if let Some(id) = report.0 {
            run.worst_over = run.worst_over.max(speed - top_of(id));
        }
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
        run.overspeed_ticks += u32::from(
            rt.active_alarms()
                .contains(crate::alarm::codes::SAFETY_FIELD_OVERSPEED),
        );
        asked = rt.requested_field_set();
        if let (Some(before), Some(now)) = (last_asked, asked)
            && before != now
        {
            if top_of(now) < top_of(before) {
                let speeding_up = rt.shaper.speeding_up() > 1e-6;
                *run.downs.entry((before, now, speeding_up)).or_default() += 1;
            } else {
                run.ups += 1;
            }
        }
        last_asked = asked;
    }
    assert!(
        rt.x() > 5990.0,
        "J {jerk}: the run ended at {:.1} m",
        rt.x()
    );
    run
}

#[test]
fn a_robot_under_a_jerk_never_drives_faster_than_the_set_confirmed() {
    for jerk in [0.7, 1.0, 1.4, 2.0] {
        let run = run_ladder(jerk);
        println!("J {jerk}: {run:?}");
        assert_eq!(run.overspeed_ticks, 0, "J {jerk}: {run:?}");
        assert!(
            run.worst_over <= crate::field_set::OVERSPEED_TOLERANCE,
            "J {jerk}: {} m/s over the confirmed set: {run:?}",
            run.worst_over
        );
        assert_eq!(
            run.protective, 0,
            "J {jerk}: obstacles stay out of the protective field"
        );
        // Every change down the ladder, from each fast rung to the one below, while
        // speeding up and while not: an overspeed latches the robot and ends the changes.
        for (from, to) in [(4, 7), (7, 6), (6, 5), (5, 1)] {
            for speeding_up in [true, false] {
                assert!(
                    run.downs
                        .get(&(from, to, speeding_up))
                        .is_some_and(|&n| n > 0),
                    "J {jerk}: no change {from} -> {to} {}: {run:?}",
                    if speeding_up {
                        "speeding up"
                    } else {
                        "otherwise"
                    }
                );
            }
        }
        assert!(run.ups >= 10, "J {jerk}: {run:?}");
    }
}

/// How a robot on the seed ladder came to stand from 1.5 m/s: how far past where its
/// body front stood the protective field of a confirmed forward set reached, at
/// most, m, and the longer sets it asked for once it had begun to slow down.
#[derive(Debug)]
struct StandRun {
    past_m: f64,
    climbs: Vec<(u8, u8, f64)>,
}

/// Drives `path` from standing at the origin, heading along +x, slowing at `decel`
/// (m/s²) under a jerk of 2 m/s³, with the simulated scanner's timing, up to where
/// the robot first stands again.
fn stand(path: Vec<Waypoint>, decel: f64) -> StandRun {
    let sets = seed_ladder(2.0);
    let mut rt = RobotRuntime::new(
        make_config()
            .with_velocity_limits(1.5, 3.0)
            .with_field_sets(sets.clone())
            .with_battery_from_device(),
    );
    let mut profile = DriveProfile::for_method(DriveMethod::Straight);
    (profile.max_linear_speed, profile.linear_accel) = (1.5, 0.8);
    (profile.linear_decel, profile.linear_jerk) = (decel, 2.0);
    rt.shaper.set_profile(profile);
    rt.initialize().unwrap();
    rt.start_navigation(&TaskSpec::new(Uuid::new_v4(), "navigate"), path)
        .unwrap();
    let on_ladder = |id: u8| matches!(id, 1 | 4..=7);
    let top_of = |id: u8| match id {
        4 => 1.6,
        5 => 0.86,
        6 => 1.23,
        7 => 1.52,
        _ => 0.3,
    };
    let (mut active, mut asked, mut report) = (None::<u8>, None::<u8>, None::<u8>);
    let mut reaches = Vec::new();
    let (mut peak, mut climbs) = (0.0_f64, Vec::new());
    for tick in 0..20_000u64 {
        if (tick * 20) % 50 < 20 {
            report = active;
            active = asked;
        }
        rt.set_field_report(report, 0);
        rt.tick_into(
            20,
            MotionEnvelope::UNRESTRICTED,
            &ActiveAlarms::NONE,
            |_| {},
        );
        let speed = rt.current_velocity().ground_speed();
        peak = peak.max(speed);
        let now = rt.requested_field_set();
        if let (Some(before), Some(after)) = (asked, now)
            && peak >= 1.4
            && top_of(after) > top_of(before)
        {
            climbs.push((before, after, speed));
        }
        asked = now;
        if let Some(id) = report.filter(|&id| on_ladder(id)) {
            reaches.push(rt.x() + sets.protective_of(id).unwrap());
        }
        if peak >= 1.4 && speed < 1e-6 {
            let stood = rt.x();
            let past_m = reaches
                .iter()
                .map(|tip| tip - stood)
                .fold(f64::MIN, f64::max);
            return StandRun { past_m, climbs };
        }
    }
    panic!("the robot never came to stand from 1.5 m/s");
}

/// A robot slowing to stand, at its path's end or at a node to turn on the spot,
/// picks its set by the speed the stop ahead lets it drive this tick, not by the
/// cruising speed asked for before the stop holds it back: it never asks for a
/// longer set on the way down, and the field it comes in with reaches past where it
/// stands no farther than the reach the fleet plans round it.
#[test]
fn a_robot_slowing_to_stand_never_asks_for_a_longer_set() {
    let decel = 0.5;
    let reach = seed_ladder(2.0).stand_reach_m(decel).unwrap();
    for (name, path) in [
        ("path's end, 9.5 m", vec![Waypoint::new(9.5, 0.0)]),
        ("path's end, 12 m", vec![Waypoint::new(12.0, 0.0)]),
        (
            "turn on the spot",
            vec![Waypoint::new(9.5, 0.0), Waypoint::new(9.5, 5.0)],
        ),
    ] {
        let run = stand(path, decel);
        println!("{name}: {run:?}, the plan allows {reach:.3} m");
        assert!(run.climbs.is_empty(), "{name}: {run:?}");
        assert!(
            run.past_m <= reach + 1e-9,
            "{name}: past the stand by {:.3} m, the plan allows {reach:.3}: {run:?}",
            run.past_m
        );
    }
}
