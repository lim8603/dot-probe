//! A robot slowed by its warning fields as it comes to stand on a corner node under a
//! jerk stands short of the node, not past it. The fields' speed lowers the target below
//! the step the path follower plans into the stop; eased onto that lower target the
//! robot slows too little for the stop, and once the target no longer holds it, it can
//! no longer reach the node's braking curve. The scanner is a model of the simulated
//! one: the world judges the active set's fields every 20 ms and the device reads them
//! and writes the set asked for every 50 ms.

use super::*;
use crate::field_set::{FieldSet, FieldSetSpec, Situation};
use crate::field_sizing::FieldSizing;
use crate::types::{DriveMethod, DriveProfile};

/// The seed models' sets, the warning fields drawn for a slowing at 0.5 m/s² under
/// `jerk` (m/s³) and a speeding up at 0.8 m/s².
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

/// Drives the straight profile, slowing at 0.55 m/s² under `jerk` (m/s³), 30 m to a
/// node where the path turns a right angle on the spot. An obstacle stands `beyond` m
/// past the node, in the warning fields' way, and once the robot is within 8 m of the
/// node comes toward it at `approach` m/s until it rests `rests` m past the node.
/// Returns how far past the node the robot stood to turn, m (negative short of it).
fn stand_to_turn(beyond: f64, (approach, rests): (f64, f64), jerk: f64) -> f64 {
    let sets = seed_ladder(jerk);
    let mut rt = RobotRuntime::new(
        make_config()
            .with_velocity_limits(1.5, 0.8)
            .with_field_sets(sets.clone()),
    );
    let mut profile = DriveProfile::for_method(DriveMethod::Straight);
    (profile.linear_decel, profile.linear_jerk) = (0.55, jerk);
    rt.shaper.set_profile(profile);
    rt.initialize().unwrap();
    let node = 30.0;
    rt.start_navigation(
        &TaskSpec::new(Uuid::new_v4(), "navigate"),
        vec![
            Waypoint::new(node, 0.0),
            Waypoint::new(node, 4.0).with_leg(crate::Leg {
                turn_at_start: true,
                ..crate::Leg::FREE
            }),
        ],
    )
    .unwrap();
    let mut obstacle = node + beyond;
    let (mut active, mut asked) = (None::<u8>, None::<u8>);
    let mut report = (None::<u8>, 0u16);
    for tick in 0..5000u64 {
        if rt.x() > node - 8.0 {
            obstacle = (obstacle - approach * 0.02).max(node + rests);
        }
        let gap = obstacle - rt.x() - 0.725;
        let seen = active.map_or((None, 0), |id| {
            let warnings = sets.plan(id).map_or(0, |p| {
                p.bounds_m
                    .iter()
                    .take(16)
                    .enumerate()
                    .filter(|(_, b)| gap < **b)
                    .fold(0u16, |w, (i, _)| w | 1 << i)
            });
            (Some(id), warnings)
        });
        if (tick * 20) % 50 < 20 {
            report = seen;
            active = asked;
        }
        let mut device = ActiveAlarms::NONE;
        for (i, code) in crate::alarm::WARNING_FIELDS.iter().enumerate() {
            if report.1 & (1 << i) != 0 {
                device.raise(*code);
            }
        }
        rt.set_field_report(report.0, report.1);
        rt.tick_into(20, MotionEnvelope::UNRESTRICTED, &device, |_| {});
        asked = rt.requested_field_set();
        // Standing to turn: the robot moves along the next leg only after it.
        if rt.current_velocity().ground_speed() == 0.0 && rt.x() > node - 0.05 {
            break;
        }
    }
    rt.x() - node
}

#[test]
fn a_robot_slowed_by_its_fields_stands_short_of_the_corner_it_turns_at() {
    for jerk in [f64::INFINITY, 2.0, 1.0] {
        let mut worst = f64::MIN;
        for i in 0..12 {
            for approach in [0.0, 0.3, 0.6, 0.9, 1.2] {
                for rests in [1.0, 1.5, 2.0, 2.5, 3.0] {
                    let beyond = f64::from(i).mul_add(0.5, 3.0);
                    let past = stand_to_turn(beyond, (approach, rests), jerk);
                    assert!(
                        past <= 0.0,
                        "J {jerk}: {:.1} mm past the node, the obstacle {beyond:.1} m beyond \
                         coming at {approach} m/s to rest {rests} m past it",
                        past * 1000.0
                    );
                    worst = worst.max(past);
                }
            }
        }
        // Short of it by no more than a stop leaves without the fields.
        assert!(
            worst > -0.02,
            "J {jerk}: {:.1} mm short at the nearest",
            worst * 1000.0
        );
    }
}
