//! A robot that sets off from a stand straight into a U-turn climbs the forward ladder
//! without ever driving faster than the set the scanner confirmed. Turning in, the bend
//! holds its command a little under a rung's top and then levels off; under a jerk the
//! robot runs on past that command before its acceleration dies away, past the top of
//! the rung the command alone would pick. The scanner is a model of the simulated one:
//! it reads the set asked for and reports the set active every 50 ms.

use super::*;
use crate::field_set::{FieldSet, FieldSetSpec, Situation};
use crate::field_sizing::FieldSizing;
use crate::types::{DriveMethod, DriveProfile, KinematicsModel};
use crate::{Attitude, Leg};

/// The seed models' sets: a creeping forward set and fast rungs of 0.86, 1.23, 1.52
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

fn top_of(id: u8) -> f64 {
    match id {
        4 => 1.6,
        5 => 0.86,
        6 => 1.23,
        7 => 1.52,
        2 => 0.5,
        _ => 0.3,
    }
}

/// What one drive into the U-turn saw.
#[derive(Debug, Default)]
struct TurnIn {
    /// The most the robot was over the confirmed set's top, m/s.
    worst_over: f64,
    overspeed_ticks: u32,
    /// The fastest the robot drove, m/s.
    fastest: f64,
}

/// A robot standing `lead` m short of a U-turn of radius 2 m, as the seed's turning
/// links are drawn, set to drive it under `jerk` (m/s³) as the seed's differential
/// models do: the code's straight profile, slowing at 0.55 m/s², a curve's lateral
/// acceleration 0.5 m/s². With `fields`, the scanner switches those sets.
fn u_turn_runtime(lead: f64, jerk: f64, fields: Option<FieldSetConfig>) -> RobotRuntime {
    let config = make_config()
        .with_kinematics(KinematicsModel::Differential, 1.5)
        .with_velocity_limits(1.5, 0.8)
        .with_leg_tuning(crate::path_follower::LegTuning {
            curve_lateral_accel: Some(0.5),
            ..crate::path_follower::LegTuning::default()
        });
    let mut rt = RobotRuntime::new(match fields {
        Some(fields) => config.with_field_sets(fields),
        None => config,
    });
    let mut profile = DriveProfile::for_method(DriveMethod::Straight);
    (profile.linear_decel, profile.linear_jerk) = (0.55, jerk);
    rt.shaper.set_profile(profile);
    rt.initialize().unwrap();
    let point = |x, y, weight| probe_math::nurbs::ControlPoint { x, y, weight };
    let half = std::f64::consts::FRAC_1_SQRT_2;
    let u_turn = crate::curve::LegCurve::new(probe_math::nurbs::Nurbs {
        degree: 2,
        knot_vector: vec![0.0, 0.0, 0.0, 0.5, 0.5, 1.0, 1.0, 1.0],
        control_points: vec![
            point(lead, 0.0, 1.0),
            point(lead + 2.0, 0.0, half),
            point(lead + 2.0, 2.0, 1.0),
            point(lead + 2.0, 4.0, half),
            point(lead, 4.0, 1.0),
        ],
    })
    .unwrap();
    let along = Leg {
        attitude: Attitude::Tangent { offset: 0.0 },
        turn_at_start: false,
        ..Leg::FREE
    };
    rt.start_navigation(
        &TaskSpec::new(Uuid::new_v4(), "navigate"),
        vec![
            Waypoint::new(lead, 0.0).with_leg(along),
            Waypoint::new(lead, 4.0).with_leg(along).with_curve(u_turn),
            Waypoint::new(lead - 8.0, 4.0).with_leg(along),
        ],
    )
    .unwrap();
    rt
}

/// Drives the U-turn of [`u_turn_runtime`] with the seed's sets. With
/// `held_down_from`, once the robot is that fast and could still let its acceleration
/// die away within the 0.86 m/s rung's switch speed, the scanner confirms that rung
/// whatever it is asked for, as a look-ahead breached drops it.
fn turn_in(lead: f64, jerk: f64, held_down_from: Option<f64>) -> TurnIn {
    let mut rt = u_turn_runtime(lead, jerk, Some(seed_ladder(jerk)));
    let mut run = TurnIn::default();
    let (mut active, mut asked, mut report) = (None::<u8>, None::<u8>, None::<u8>);
    let mut held_down = false;
    // Into the bend and out of it, well before the last leg's end.
    for tick in 0..400u64 {
        if (tick * 20) % 50 < 20 {
            report = if held_down { Some(5) } else { active };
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
        // Dropped only where the selector would ask for the lower rung itself: the
        // speed the robot still reaches is within that rung's switch speed.
        let rising = rt.shaper.speeding_up().max(0.0);
        let reach = speed + rising * rising / (2.0 * jerk);
        held_down |= held_down_from.is_some_and(|from| speed >= from && reach <= 0.85);
        run.fastest = run.fastest.max(speed);
        if let Some(id) = report {
            run.worst_over = run.worst_over.max(speed - top_of(id));
        }
        run.overspeed_ticks += u32::from(
            rt.active_alarms()
                .contains(crate::alarm::codes::SAFETY_FIELD_OVERSPEED),
        );
        asked = rt.requested_field_set();
    }
    run
}

#[test]
fn a_robot_setting_off_into_a_u_turn_never_drives_faster_than_the_set_confirmed() {
    for jerk in [0.7, 1.0, 1.4, 2.0] {
        let mut past_the_rung = 0;
        for i in 1..=30 {
            let lead = f64::from(i) * 0.05;
            let run = turn_in(lead, jerk, None);
            assert_eq!(run.overspeed_ticks, 0, "J {jerk} lead {lead:.2}: {run:?}");
            assert!(
                run.worst_over <= crate::field_set::OVERSPEED_TOLERANCE,
                "J {jerk} lead {lead:.2}: {} m/s over the confirmed set: {run:?}",
                run.worst_over
            );
            past_the_rung +=
                u32::from(run.fastest > top_of(5) + crate::field_set::OVERSPEED_TOLERANCE);
        }
        // The scene is the one the ladder must cover: the robot does climb past the top
        // of the rung its command picks.
        assert!(
            past_the_rung > 0,
            "J {jerk}: no drive climbed past 0.86 m/s"
        );
    }
}

/// A robot that climbed to the 1.23 m/s rung setting off into a U-turn is dropped back
/// to the 0.86 m/s rung a little under its top, as a look-ahead breached drops it, and
/// the bend's limit then rises on: under a jerk the robot would build its acceleration
/// up again and run past the rung's top. Its top is a ceiling the shaper lets the
/// acceleration die away short of, whatever the target does.
#[test]
fn a_robot_dropped_to_a_lower_rung_in_a_bend_never_passes_its_top() {
    for jerk in [0.7, 1.0, 1.4, 2.0] {
        for i in 1..=30 {
            let lead = f64::from(i) * 0.05;
            for from in [0.70, 0.75, 0.80, 0.82, 0.84] {
                let run = turn_in(lead, jerk, Some(from));
                // A ramp eased back from a hair past its ceiling ends no more than this
                // above it, short of what reads as overspeed.
                assert!(
                    run.worst_over <= 2.0 * crate::motion::CROSSING_SLACK_MPS,
                    "J {jerk} lead {lead:.2} held from {from}: {} m/s over: {run:?}",
                    run.worst_over
                );
                assert_eq!(run.overspeed_ticks, 0, "J {jerk} lead {lead:.2}: {run:?}");
            }
        }
    }
}

/// Setting off into a U-turn, the robot's command rises with it as fast as its turn
/// can follow and levels off at the bend's limit. Under a jerk the robot lands on
/// that limit rather than running past it while its acceleration dies away.
#[test]
fn a_robot_setting_off_into_a_u_turn_never_runs_past_its_command() {
    let (mut worst, mut past) = ((0.0f64, 0.0, 0.0, 0.0), 0);
    for jerk in [0.7, 1.0, 1.4, 2.0] {
        for i in 1..=30 {
            let lead = f64::from(i) * 0.05;
            let mut rt = u_turn_runtime(lead, jerk, None);
            let (mut commanded, mut over) = (0.0f64, (0.0f64, 0.0));
            for _ in 0..400 {
                rt.tick_into(
                    20,
                    MotionEnvelope::UNRESTRICTED,
                    &ActiveAlarms::NONE,
                    |_| {},
                );
                let command = rt.path_command.map_or(0.0, |c| c.ground_speed());
                commanded = commanded.max(command);
                let speed = rt.current_velocity().ground_speed();
                if speed - commanded > over.0 {
                    over = (speed - commanded, commanded);
                }
            }
            past += u32::from(over.0 > 2.0 * crate::motion::CROSSING_SLACK_MPS);
            if over.0 > worst.0 {
                worst = (over.0, over.1, jerk, lead);
            }
        }
    }
    let (by, of, jerk, lead) = worst;
    assert_eq!(
        past, 0,
        "{past} of 120 drives ran past their command; the worst {by:.3} m/s past {of:.3} \
         (J {jerk} lead {lead:.2})"
    );
}
