use super::*;
use crate::curve::LegCurve;
use crate::types::{DriveMethod, Leg};

fn planner(model: KinematicsModel) -> PathFollower {
    PathFollower::new(model, 1.5, 1.0)
}

/// Deviation limits as a fleet would set them.
const WATCH: LegDeviation = LegDeviation {
    line_m: 0.5,
    heading_rad: std::f64::consts::FRAC_PI_4,
};

/// A differential planner watching for straying with [`WATCH`].
fn watching() -> PathFollower {
    let mut p = planner(KinematicsModel::Differential);
    p.set_leg_deviation(Some(WATCH));
    p
}

#[test]
fn empty_planner_is_complete() {
    let p = planner(KinematicsModel::Differential);
    assert!(p.is_complete());
    assert_eq!(p.remaining(), 0);
    assert!(p.compute_velocity(0.0, 0.0, 0.0).is_stopped());
}

#[test]
fn set_waypoints_and_follow() {
    let mut p = planner(KinematicsModel::Differential);
    p.set_waypoints(vec![Waypoint::new(1.0, 0.0), Waypoint::new(2.0, 0.0)]);
    assert!(!p.is_complete());
    assert_eq!(p.remaining(), 2);

    // Robot at origin, facing +x → should produce forward velocity
    let cmd = p.compute_velocity(0.0, 0.0, 0.0);
    assert!(cmd.linear > 0.0);
}

#[test]
fn advance_on_arrival() {
    let mut p = planner(KinematicsModel::Differential);
    p.set_waypoints(vec![Waypoint::new(1.0, 0.0), Waypoint::new(2.0, 0.0)]);

    // Robot very close to first waypoint
    assert!(p.advance_if_arrived(1.0, 0.0, 0.0));
    assert_eq!(p.remaining(), 1);
    // RATIONALE: `Waypoint::new(2.0, …)` stores `x` bit-exact.
    #[allow(clippy::float_cmp)]
    {
        assert_eq!(p.current_waypoint().unwrap().x, 2.0);
    }
}

#[test]
fn all_waypoints_done() {
    let mut p = planner(KinematicsModel::Differential);
    p.set_waypoints(vec![Waypoint::new(0.0, 0.0)]);
    p.advance_if_arrived(0.0, 0.0, 0.0);
    assert!(p.is_complete());
}

#[test]
fn clear_resets() {
    let mut p = planner(KinematicsModel::Differential);
    p.set_waypoints(vec![Waypoint::new(1.0, 0.0)]);
    p.clear();
    assert!(p.is_complete());
    assert_eq!(p.remaining(), 0);
}

#[test]
fn turn_before_drive() {
    let mut p = planner(KinematicsModel::Differential);
    p.set_waypoints(vec![Waypoint::new(0.0, 10.0)]);
    // Robot at origin facing +x (theta=0), target is +y → needs ~90° turn
    let cmd = p.compute_velocity(0.0, 0.0, 0.0);
    // Angular should be significant, linear reduced due to sharp turn
    assert!(cmd.angular.abs() > 0.1);
}

/// The path's end is reached within the node stop distance, however wide its
/// arrival distance.
#[test]
fn stop_at_the_end_within_the_node_stop() {
    let mut p = planner(KinematicsModel::Differential);
    p.set_waypoints(vec![Waypoint::new(1.0, 0.0)]);
    assert!(p.compute_velocity(1.0, 0.005, 0.0).is_stopped());
    assert!(
        !p.compute_velocity(0.95, 0.0, 0.0).is_stopped(),
        "inside the threshold, short of the centre"
    );
}

/// A waypoint that names how near counts as reached is held to it, on a free leg
/// and on one with an attitude rule alike, instead of the follower's threshold,
/// where the robot drives on through it.
#[test]
fn a_waypoint_is_reached_within_its_own_arrival_distance() {
    let on = Waypoint::new(2.0, 0.0);
    let mut p = planner(KinematicsModel::Differential);
    p.set_waypoints(vec![Waypoint::new(1.0, 0.0).with_arrival(0.3), on.clone()]);
    assert!(p.advance_if_arrived(0.75, 0.0, 0.0));

    let mut p = planner(KinematicsModel::Differential);
    p.set_waypoints(vec![Waypoint::new(1.0, 0.0).with_arrival(0.05), on]);
    assert!(!p.compute_velocity(0.9, 0.0, 0.0).is_stopped());
    assert!(
        !p.advance_if_arrived(0.9, 0.0, 0.0),
        "inside 0.15 m, outside its own"
    );

    let along = Leg {
        attitude: Attitude::Tangent { offset: 0.0 },
        turn_at_start: true,
        precise: false,
        speed_limit: None,
    };
    let mut p = planner(KinematicsModel::Differential);
    p.set_waypoints(vec![
        Waypoint::new(0.0, 0.0),
        Waypoint::new(1.0, 0.0).with_leg(along).with_arrival(0.3),
        Waypoint::new(2.0, 0.0).with_leg(along),
    ]);
    assert!(p.advance_if_arrived(0.0, 0.0, 0.0));
    assert!(
        p.advance_if_arrived(0.75, 0.0, 0.0),
        "aligned and within 0.3 m"
    );
}

/// Where the robot stands at a node, to turn on the spot onto the next leg or at
/// the path's end, it comes to within the node stop distance of the centre, not
/// the node's arrival distance: on a free leg and on one with an attitude rule
/// alike. It drives on through a node within its arrival distance, and a stop at
/// the end of what is released alone keeps that distance too. See ADR-107.
#[test]
fn a_robot_turns_and_ends_at_a_nodes_centre_and_passes_through_within_its_arrival() {
    let turn = || {
        vec![
            Waypoint::new(1.0, 0.0).with_arrival(0.2),
            Waypoint::new(1.0, 1.0),
        ]
    };
    let mut p = planner(KinematicsModel::Differential);
    p.set_waypoints(turn());
    assert!(
        !p.advance_if_arrived(0.85, 0.0, 0.0),
        "within 0.2 m, but it turns there"
    );
    assert!(!p.compute_velocity(0.85, 0.0, 0.0).is_stopped());
    assert!(p.advance_if_arrived(0.995, 0.0, 0.0), "at the centre");

    let along = Leg {
        attitude: Attitude::Tangent { offset: 0.0 },
        turn_at_start: true,
        precise: false,
        speed_limit: None,
    };
    let mut p = planner(KinematicsModel::Differential);
    p.set_waypoints(vec![
        Waypoint::new(0.0, 0.0),
        Waypoint::new(1.0, 0.0).with_leg(along).with_arrival(0.2),
        Waypoint::new(1.0, 1.0).with_leg(along),
    ]);
    assert!(p.advance_if_arrived(0.0, 0.0, 0.0));
    assert!(!p.advance_if_arrived(0.85, 0.0, 0.0), "turns there");
    assert!(p.advance_if_arrived(0.995, 0.0, 0.0));

    let mut p = planner(KinematicsModel::Differential);
    p.set_waypoints(vec![Waypoint::new(1.0, 0.0).with_arrival(0.2)]);
    assert!(!p.advance_if_arrived(0.85, 0.0, 0.0), "the path ends there");
    assert!(p.advance_if_arrived(0.995, 0.0, 0.0));

    let through = || {
        vec![
            Waypoint::new(1.0, 0.0).with_arrival(0.2),
            Waypoint::new(2.0, 0.0),
        ]
    };
    let mut p = planner(KinematicsModel::Differential);
    p.set_waypoints(through());
    assert!(p.advance_if_arrived(0.85, 0.0, 0.0), "drives on through it");

    let mut p = planner(KinematicsModel::Differential);
    p.set_waypoints(through());
    p.set_released(Some(1));
    assert!(
        p.advance_if_arrived(0.85, 0.0, 0.0),
        "stands at the end of what is released, within its arrival"
    );

    let mut p = planner(KinematicsModel::Differential);
    p.set_leg_tuning(LegTuning {
        node_stop_m: 0.05,
        ..LegTuning::default()
    });
    p.set_waypoints(turn());
    assert!(
        p.advance_if_arrived(0.96, 0.0, 0.0),
        "the model's own node stop"
    );
}

// ── Mecanum-specific tests ─────────────────────────────────────

#[test]
fn mecanum_strafe_to_lateral_target() {
    let mut p = planner(KinematicsModel::Mecanum);
    // Target is directly to the robot's left (+y in world, robot facing +x)
    p.set_waypoints(vec![Waypoint::new(0.0, 2.0)]);
    let cmd = p.compute_velocity(0.0, 0.0, 0.0);
    // Should produce significant lateral velocity
    assert!(
        cmd.lateral.abs() > 0.1,
        "Mecanum should strafe, got lateral={}",
        cmd.lateral,
    );
    // Linear should be small since target is perpendicular
    assert!(
        cmd.lateral.abs() > cmd.linear.abs(),
        "lateral ({}) should dominate linear ({})",
        cmd.lateral,
        cmd.linear,
    );
}

#[test]
fn mecanum_forward_target_no_strafe() {
    let mut p = planner(KinematicsModel::Mecanum);
    // Target is directly ahead
    p.set_waypoints(vec![Waypoint::new(2.0, 0.0)]);
    let cmd = p.compute_velocity(0.0, 0.0, 0.0);
    assert!(cmd.linear > 0.5, "should drive forward");
    assert!(cmd.lateral.abs() < 0.01, "no strafing needed");
}

#[test]
fn mecanum_diagonal_target() {
    let mut p = planner(KinematicsModel::Mecanum);
    // Target at 45° (forward + left)
    p.set_waypoints(vec![Waypoint::new(2.0, 2.0)]);
    let cmd = p.compute_velocity(0.0, 0.0, 0.0);
    // Both forward and lateral should be significant
    assert!(cmd.linear > 0.1, "forward component needed");
    assert!(cmd.lateral > 0.1, "lateral component needed");
}

#[test]
fn differential_ignores_lateral() {
    let mut p = planner(KinematicsModel::Differential);
    // Target is to the side — differential must turn, not strafe
    p.set_waypoints(vec![Waypoint::new(0.0, 2.0)]);
    let cmd = p.compute_velocity(0.0, 0.0, 0.0);
    // RATIONALE: architectural contract — differential kinematics MUST
    //            emit literal `0.0` for the lateral axis.
    #[allow(clippy::float_cmp)]
    {
        assert_eq!(
            cmd.lateral, 0.0,
            "differential should never produce lateral"
        );
    }
}

// ── Arrival deceleration tests ─────────────────────────

#[test]
fn arrival_decel_reduces_speed_near_goal() {
    let mut p = planner(KinematicsModel::Differential);
    let profile = DriveProfile::for_method(DriveMethod::Straight);
    p.set_arrival_profile(profile);
    p.set_waypoints(vec![Waypoint::new(10.0, 0.0)]);

    // Far away — should not be limited much.
    let far_cmd = p.compute_velocity(0.0, 0.0, 0.0);

    // Close to goal — should be slower.
    let near_cmd = p.compute_velocity(9.7, 0.0, 0.0);

    assert!(
        near_cmd.linear < far_cmd.linear,
        "near goal ({}) should be slower than far ({})",
        near_cmd.linear,
        far_cmd.linear,
    );
}

#[test]
fn arrival_decel_disabled_by_default() {
    let mut p = planner(KinematicsModel::Differential);
    p.set_waypoints(vec![Waypoint::new(10.0, 0.0)]);

    // Without arrival profile: close = at threshold → ZERO,
    // but 0.3m away should still produce proportional velocity.
    let cmd = p.compute_velocity(9.7, 0.0, 0.0);
    // This just runs normal proportional control, no arrival cap.
    assert!(
        cmd.linear > 0.0,
        "should produce velocity without arrival profile"
    );
}

#[test]
fn arrival_decel_clear_profile() {
    let mut p = planner(KinematicsModel::Differential);
    let profile = DriveProfile::for_method(DriveMethod::Straight);
    p.set_arrival_profile(profile);
    p.set_waypoints(vec![Waypoint::new(10.0, 0.0)]);

    let with_profile = p.compute_velocity(9.7, 0.0, 0.0);

    p.clear_arrival_profile();
    let without_profile = p.compute_velocity(9.7, 0.0, 0.0);

    // After clearing, velocity should be >= with profile.
    assert!(
        without_profile.linear >= with_profile.linear - 1e-9,
        "without profile ({}) should be >= with profile ({})",
        without_profile.linear,
        with_profile.linear,
    );
}

#[test]
fn arrival_decel_mecanum_lateral_capped() {
    let mut p = planner(KinematicsModel::Mecanum);
    let profile = DriveProfile::for_method(DriveMethod::Straight);
    let decel = profile.linear_decel;
    let min_speed = profile.min_linear_speed;
    p.set_arrival_profile(profile);
    // Target is directly to the side, close.
    p.set_waypoints(vec![Waypoint::new(0.0, 0.3)]);

    let cmd = p.compute_velocity(0.0, 0.0, 0.0);
    // Lateral should be capped by arrival deceleration.
    let limit = crate::motion::arrival_speed_limit(0.3, decel, min_speed);
    assert!(
        cmd.lateral.abs() <= limit + 1e-6,
        "lateral ({}) should be <= limit ({})",
        cmd.lateral.abs(),
        limit,
    );
}

// ── Legs with an attitude rule ─────────────────────────────────

use std::f64::consts::{FRAC_PI_2, PI};

/// A robot pose: x, y (m), heading (rad).
type RobotPose = (f64, f64, f64);

/// Drives `p` from `pose` by integrating its commands exactly every 10 ms, until
/// the path completes, faults, or `seconds` run out. Returns every pose with the
/// command given there.
fn drive(p: &mut PathFollower, pose: RobotPose, seconds: f64) -> Vec<(RobotPose, VelocityCommand)> {
    drive_through(p, pose, seconds, Plant::IDEAL, 0.01)
        .trace
        .into_iter()
        .map(|(_, pose, c)| (pose, c))
        .collect()
}

// ── Moved by a person ──────────────────────────────────────────────

/// `p` under way on the leg `leg` of `path`, which it reached by its nodes.
fn on_leg(mut p: PathFollower, path: Vec<Waypoint>, leg: usize) -> PathFollower {
    p.set_waypoints(path);
    p.aligned = true;
    p.origin = Some(leg.checked_sub(1).map_or((0.0, 0.0), |before| {
        let wp = &p.waypoints[before];
        (wp.x, wp.y)
    }));
    p.current_index = leg;
    p
}

/// The leg `p` goes on along once a person left the robot at `pose`; `None` off
/// its path.
fn left_at(p: &mut PathFollower, pose: RobotPose) -> Option<usize> {
    p.take_up_again(pose, (0.0, 0.0), true)
        .then(|| p.leg_index())
}

/// `(4, 0)`, a corner there, `(4, 4)`, another, and `(8, 4)`.
fn cornered() -> Vec<Waypoint> {
    [(4.0, 0.0), (4.0, 4.0), (8.0, 4.0)]
        .map(|(x, y)| Waypoint::new(x, y).with_leg(tangent(true)))
        .to_vec()
}

/// A robot moved round the corners of its path goes on along the leg it stands on,
/// from where it stands to the end; across them it is off its path.
#[test]
fn a_robot_moved_round_a_corner_goes_on_along_the_leg_it_stands_on() {
    for (pose, leg) in [
        ((3.0, 0.2, 0.0), Some(0)),
        ((4.1, 1.5, FRAC_PI_2), Some(1)),
        ((4.1, 1.5, 0.0), Some(1)),
        ((6.0, 4.15, 0.0), Some(2)),
        // At the corner already, on the leg after it.
        ((4.0, 0.15, FRAC_PI_2), Some(1)),
        ((3.0, 1.5, FRAC_PI_2), None),
        ((6.0, 2.0, 0.0), None),
        // Past the end.
        ((8.4, 4.0, 0.0), None),
    ] {
        let mut p = on_leg(watching(), cornered(), 0);
        assert_eq!(left_at(&mut p, pose), leg, "at {pose:?}");
        if leg.is_some() {
            drive(&mut p, pose, 90.0);
            assert!(p.is_complete(), "at {pose:?}: {:?}", p.fault());
        } else {
            assert_eq!(p.leg_index(), 0, "at {pose:?}: left as it was");
        }
    }
}

/// Only what is released of the path is the robot's to stand on, and nothing of it
/// behind the leg it was on.
#[test]
fn a_robot_moved_onto_a_leg_that_is_not_its_own_is_off_its_path() {
    let mut p = on_leg(watching(), cornered(), 0);
    p.set_released(Some(1));
    assert_eq!(left_at(&mut p, (4.0, 1.5, 0.0)), None, "not released yet");
    p.release_to(2);
    assert_eq!(left_at(&mut p, (4.0, 1.5, 0.0)), Some(1));

    let mut p = on_leg(watching(), cornered(), 1);
    assert_eq!(left_at(&mut p, (2.0, 0.0, 0.0)), None, "driven already");

    // Standing at the end of what is released.
    let waiting = || {
        let mut p = on_leg(watching(), cornered(), 1);
        p.set_released(Some(1));
        p
    };
    assert_eq!(left_at(&mut waiting(), (3.8, 0.1, 2.0)), Some(1));
    assert_eq!(left_at(&mut waiting(), (3.0, 0.0, 0.0)), None);
}

/// Waiting at the end of what is released, the robot has only that place to stand at,
/// and before its first leg is released, the place it starts from. Turned there where
/// the leg after it allows no turn, it is off its path no less.
#[test]
fn a_robot_moved_as_it_waits_for_its_release_stands_only_where_it_waited() {
    let left = |released, turns, pose| {
        let path = [(5.0, 0.0), (10.0, 0.0)]
            .map(|(x, y)| Waypoint::new(x, y).with_leg(tangent(turns)))
            .to_vec();
        let mut p = on_leg(watching(), path, released);
        p.set_released(Some(released));
        assert!(p.waits());
        left_at(&mut p, pose)
    };
    for turns in [false, true] {
        assert_eq!(left(0, turns, (0.2, 0.1, 0.0)), Some(0));
        assert_eq!(left(0, turns, (3.0, 0.0, 0.0)), None, "not released yet");
        assert_eq!(left(0, turns, (5.0, 0.0, 0.0)), None, "not released yet");
        assert_eq!(left(1, turns, (5.0, 0.1, 0.0)), Some(1));
        for (at, x) in [(0, 0.0), (1, 5.0)] {
            assert_eq!(left(at, turns, (x, 0.0, PI)), turns.then_some(at), "turned");
        }
    }
}

/// A path that comes back over itself: the robot goes on along the leg it was on,
/// not the later one along the same line.
#[test]
fn a_robot_moved_on_a_path_that_comes_back_skips_none_of_it() {
    let there_and_back = [(4.0, 0.0), (0.0, 0.0), (0.0, 4.0)]
        .map(|(x, y)| Waypoint::new(x, y).with_leg(tangent(true)))
        .to_vec();
    let mut p = on_leg(watching(), there_and_back, 0);
    assert_eq!(left_at(&mut p, (2.0, 0.1, 0.0)), Some(0));
}

/// Along a bend a robot goes on from where it stands on the curve, and off it by
/// the distance to the curve, not to its chord.
#[test]
fn a_robot_moved_along_a_bend_goes_on_from_there() {
    let path = || {
        vec![
            Waypoint::new(2.0, 0.0).with_leg(tangent(true)),
            bend(2.0, 0.0, 0.0, tangent(true)),
            Waypoint::new(4.0, 4.0).with_leg(tangent(true)),
        ]
    };
    // On the arc of radius 2 about (2, 2), `out` m outside it, facing along it.
    let on_arc = |degrees: f64, out: f64| {
        let (s, c) = degrees.to_radians().sin_cos();
        (
            (2.0 + out).mul_add(s, 2.0),
            (2.0 + out).mul_add(-c, 2.0),
            degrees.to_radians(),
        )
    };
    for (pose, leg) in [
        (on_arc(30.0, 0.0), Some(1)),
        (on_arc(60.0, 0.3), Some(1)),
        (on_arc(45.0, 0.7), None),
        (on_arc(45.0, -0.55), None),
    ] {
        let mut p = curving(KinematicsModel::Differential);
        p.set_turn_rate(0.6);
        p.set_turn_speed(0.8);
        p.set_leg_deviation(Some(WATCH));
        let mut p = on_leg(p, path(), 0);
        assert_eq!(left_at(&mut p, pose), leg, "at {pose:?}");
        if leg.is_some() {
            drive(&mut p, pose, 60.0);
            assert!(p.is_complete(), "at {pose:?}: {:?}", p.fault());
        }
    }
}

/// A robot that cannot turn on the spot goes on only where it faces along its leg.
#[test]
fn a_steering_robot_left_facing_off_its_path_waits_for_another() {
    let steering = || {
        let mut p = planner(KinematicsModel::SingleSteer);
        p.set_leg_deviation(Some(WATCH));
        p.set_pivots(false);
        on_leg(p, vec![Waypoint::new(20.0, 0.0).with_leg(tangent(true))], 0)
    };
    for degrees in [0.0_f64, 3.0] {
        let mut p = steering();
        let pose = (5.0, 0.3, degrees.to_radians());
        assert_eq!(left_at(&mut p, pose), Some(0), "{degrees} degrees");
        drive(&mut p, pose, 60.0);
        assert!(p.is_complete(), "{:?}", p.fault());
    }
    for degrees in [10.0_f64, 90.0, 180.0] {
        let pose = (5.0, 0.3, degrees.to_radians());
        assert_eq!(left_at(&mut steering(), pose), None, "{degrees} degrees");
    }
}

/// Into a dock the robot goes on only from its line: it corrects nothing there, and
/// turns only at the way in's start.
#[test]
fn a_robot_moved_in_a_dock_goes_on_only_from_its_line() {
    let precise = Leg {
        precise: true,
        ..tangent(true)
    };
    let left = |pose| {
        let mut p = on_leg(
            watching(),
            vec![Waypoint::new(2.0, 0.0).with_leg(precise)],
            0,
        );
        left_at(&mut p, pose)
    };
    let off = |degrees: f64| degrees.to_radians();
    assert_eq!(left((1.0, 0.0, 0.0)), Some(0));
    assert_eq!(left((1.0, 0.04, off(0.3))), Some(0));
    assert_eq!(left((1.0, 0.1, 0.0)), None, "beside its line");
    assert_eq!(left((1.0, 0.0, off(2.0))), None, "turned in the dock");
    assert_eq!(left((0.0, 0.0, off(90.0))), Some(0), "at the entry node");
}

/// A model without limits is not watched for straying as it drives, but once moved
/// it is still judged, by its nodes' arrival distance.
#[test]
fn a_moved_robot_without_limits_is_judged_by_its_nodes_arrival_distance() {
    let left = |y| {
        let path = vec![
            Waypoint::new(20.0, 0.0)
                .with_leg(tangent(true))
                .with_arrival(0.2),
        ];
        let mut p = on_leg(planner(KinematicsModel::Differential), path, 0);
        left_at(&mut p, (5.0, y, 0.0))
    };
    assert_eq!(left(0.15), Some(0));
    assert_eq!(left(0.25), None);
    assert_eq!(left(-30.0), None);
}

/// A robot no one moved goes on as it was, faced as it stands on its leg.
#[test]
fn a_robot_not_moved_goes_on_as_it_was() {
    let mut p = on_leg(watching(), cornered(), 0);
    // Slowed past a node and a little aside, as it came to a stand by itself.
    assert!(p.take_up_again((3.0, 0.02, 0.05), (0.0, 0.0), false));
    assert_eq!((p.leg_index(), p.aligned), (0, true));
}

/// How a drive in these tests turns its wheels for the body velocity it is
/// commanded, and how far over the ground that moves the robot. Each command
/// reaches the wheels `late_ticks` commands after it was given; `lag_s` is a
/// first-order lag on each axis of it there; `slip` the share of what the
/// wheels turn that moves the robot, along, across and turning. All are
/// synthetic: no drive's measurements stand behind them.
#[derive(Clone, Copy, Debug)]
struct Plant {
    late_ticks: usize,
    lag_s: Option<f64>,
    slip: Option<(f64, f64, f64)>,
}

impl Plant {
    /// Each command turned at once and in full, as the follower assumes.
    const IDEAL: Self = Self {
        late_ticks: 0,
        lag_s: None,
        slip: None,
    };

    const fn of(late_ticks: usize, lag_s: Option<f64>, slips: bool) -> Self {
        Self {
            late_ticks,
            lag_s,
            slip: if slips { Some(SLIP) } else { None },
        }
    }

    /// The wheels' velocity `dt` after they turned at `wheels` under `command`.
    fn turn(self, wheels: VelocityCommand, command: VelocityCommand, dt: f64) -> VelocityCommand {
        let Some(lag) = self.lag_s else {
            return command;
        };
        let k = 1.0 - (-dt / lag).exp();
        VelocityCommand::new_3axis(
            k.mul_add(command.linear - wheels.linear, wheels.linear),
            k.mul_add(command.lateral - wheels.lateral, wheels.lateral),
            k.mul_add(command.angular - wheels.angular, wheels.angular),
        )
    }

    /// The robot's velocity over the ground, its wheels turning at `wheels`.
    fn ground(self, wheels: VelocityCommand) -> VelocityCommand {
        let Some((along, across, turning)) = self.slip else {
            return wheels;
        };
        VelocityCommand::new_3axis(
            wheels.linear * along,
            wheels.lateral * across,
            wheels.angular * turning,
        )
    }
}

/// What driving a follower left: each command with the leg and pose it was given
/// at, and where the robot came to rest once the commands ended.
struct Run {
    trace: Vec<(usize, RobotPose, VelocityCommand)>,
    rest: RobotPose,
}

/// Drives `p` from `pose` through `plant` as [`drive`] does, its commands every
/// `dt` (s), then lets the wheels run down with no command.
fn drive_through(
    p: &mut PathFollower,
    mut pose: RobotPose,
    seconds: f64,
    plant: Plant,
    dt: f64,
) -> Run {
    let mut trace = Vec::new();
    let mut wheels = VelocityCommand::ZERO;
    let mut on_the_way =
        std::collections::VecDeque::from(vec![VelocityCommand::ZERO; plant.late_ticks]);
    let mut t = 0.0;
    while t < seconds {
        p.advance_if_arrived(pose.0, pose.1, pose.2);
        if p.is_complete() || p.fault().is_some() {
            break;
        }
        let c = p.compute_velocity(pose.0, pose.1, pose.2);
        trace.push((p.leg_index(), pose, c));
        on_the_way.push_back(c);
        let due = on_the_way.pop_front().unwrap_or(c);
        wheels = plant.turn(wheels, due, dt);
        pose = moved(pose, plant.ground(wheels), dt);
        t += dt;
    }
    trace.push((p.leg_index(), pose, VelocityCommand::ZERO));
    let still = |v: &VelocityCommand| v.ground_speed() < 1e-6 && v.angular.abs() < 1e-6;
    for _ in 0..500 {
        if still(&wheels) && on_the_way.iter().all(still) {
            break;
        }
        on_the_way.push_back(VelocityCommand::ZERO);
        let due = on_the_way.pop_front().unwrap_or(VelocityCommand::ZERO);
        wheels = plant.turn(wheels, due, dt);
        pose = moved(pose, plant.ground(wheels), dt);
    }
    Run { trace, rest: pose }
}

/// `pose` moved for `dt` at `v`, one Euler step.
fn moved(pose: RobotPose, v: VelocityCommand, dt: f64) -> RobotPose {
    let (sin_t, cos_t) = pose.2.sin_cos();
    (
        pose.0 + (v.linear * cos_t - v.lateral * sin_t) * dt,
        pose.1 + (v.linear * sin_t + v.lateral * cos_t) * dt,
        kinematics::normalize_angle(pose.2 + v.angular * dt),
    )
}

fn last(trace: &[(RobotPose, VelocityCommand)]) -> RobotPose {
    trace.last().unwrap().0
}

/// A leg's speed limit caps the follower's speed on it, however it is driven.
#[test]
fn a_leg_is_driven_no_faster_than_its_speed_limit() {
    let limit = |speed_limit| Leg {
        speed_limit,
        ..Leg::FREE
    };
    for kinematics in [KinematicsModel::Differential, KinematicsModel::Mecanum] {
        let mut p = PathFollower::new(kinematics, 1.0, 1.0);
        p.set_waypoints(vec![Waypoint::new(10.0, 0.0).with_leg(limit(Some(0.3)))]);
        let v = p.compute_velocity(0.0, 0.0, 0.0);
        assert!((v.speed() - 0.3).abs() < 1e-9, "{kinematics:?}: {v:?}");
        p.set_waypoints(vec![Waypoint::new(10.0, 0.0).with_leg(limit(None))]);
        let v = p.compute_velocity(0.0, 0.0, 0.0);
        assert!((v.speed() - 1.0).abs() < 1e-9, "{kinematics:?}: {v:?}");
    }

    let mut p = PathFollower::new(KinematicsModel::Differential, 1.0, 1.0);
    let ruled = Leg {
        attitude: Attitude::Tangent { offset: 0.0 },
        speed_limit: Some(0.4),
        ..Leg::FREE
    };
    p.set_waypoints(vec![Waypoint::new(10.0, 0.0).with_leg(ruled)]);
    assert!(!p.advance_if_arrived(0.0, 0.0, 0.0), "aligned, under way");
    let v = p.compute_velocity(0.0, 0.0, 0.0);
    assert!((v.linear - 0.4).abs() < 1e-9, "{v:?}");
}

/// A slower leg ahead is slowed into, at the robot's rate of slowing down, so the
/// robot is down to its limit where the leg begins: within the arrival distance
/// of the waypoint that ends the leg driven. Without a rate it is not. A robot
/// that slows down slowly is held back long before the leg.
#[test]
fn a_slower_leg_ahead_is_slowed_into() {
    let slow = Leg {
        speed_limit: Some(0.2),
        ..Leg::FREE
    };
    let path = vec![
        Waypoint::new(10.0, 0.0),
        Waypoint::new(12.0, 0.0).with_leg(slow),
    ];
    let mut p = PathFollower::new(KinematicsModel::Differential, 1.0, 1.0);
    p.set_waypoints(path);
    assert!(
        (p.compute_velocity(7.0, 0.0, 0.0).linear - 1.0).abs() < 1e-9,
        "no rate"
    );

    let decel = 0.1;
    p.set_slow_down(decel, 0.0);
    let cap = |x: f64| {
        let to_next = 10.0 - x - p.arrival_threshold;
        0.2f64.mul_add(0.2, 2.0 * decel * to_next).sqrt()
    };
    assert!(
        (p.compute_velocity(0.0, 0.0, 0.0).linear - 1.0).abs() < 1e-9,
        "far yet"
    );
    let v = p.compute_velocity(7.0, 0.0, 0.0).linear;
    assert!(
        v < 1.0 && (v - cap(7.0)).abs() < 1e-9,
        "{v} against {}",
        cap(7.0)
    );
    let edge = 10.0 - p.arrival_threshold;
    assert!(
        p.compute_velocity(edge, 0.0, 0.0).linear <= 0.2 + 1e-9,
        "at the switch"
    );
    for cannot in [0.0, -1.0, f64::NAN] {
        p.set_slow_down(cannot, 0.0);
        assert!(
            (p.compute_velocity(0.0, 0.0, 0.0).linear - 0.2).abs() < 1e-9,
            "{cannot}: a robot that cannot slow down holds the limit ahead already"
        );
    }
}

/// A slow leg past a short one is slowed into over both: the short leg between
/// leaves no room to slow from full speed once it begins.
#[test]
fn a_slow_leg_past_a_short_one_is_slowed_into_over_both() {
    let reach = |x: f64| Waypoint {
        arrival_m: Some(1.5),
        ..Waypoint::new(x, 0.0)
    };
    let slow = Leg {
        speed_limit: Some(0.2),
        ..Leg::FREE
    };
    let decel = 1.2;
    let mut p = PathFollower::new(KinematicsModel::Differential, 1.5, 1.0);
    p.set_waypoints(vec![
        reach(10.0),
        reach(10.5),
        Waypoint::new(20.0, 0.0).with_leg(slow),
    ]);
    p.set_slow_down(decel, 0.0);
    // The slow leg begins once the short one is within its arrival distance of
    // its end: 10.5 - 1.5 = 9.0.
    let cap = |x: f64| 0.2f64.mul_add(0.2, 2.0 * decel * (9.0 - x)).sqrt();
    // Short of the first leg's own arrival distance, where the cap is under full speed.
    for x in [8.2, 8.3, 8.45] {
        let v = p.compute_velocity(x, 0.0, 0.0).linear;
        assert!(
            v < 1.5 && (v - cap(x)).abs() < 1e-9,
            "at {x}: {v} against {}",
            cap(x)
        );
    }
    assert!(
        (p.compute_velocity(5.0, 0.0, 0.0).linear - 1.5).abs() < 1e-9,
        "far yet"
    );
}

/// The least speed of a precise approach does not lift the robot above its leg's
/// limit.
#[test]
fn a_precise_approach_stays_under_a_limit_below_its_least_speed() {
    let mut p = PathFollower::new(KinematicsModel::Differential, 1.0, 1.0);
    let leg = Leg {
        attitude: Attitude::Tangent { offset: 0.0 },
        precise: true,
        speed_limit: Some(0.005),
        ..Leg::FREE
    };
    p.set_waypoints(vec![Waypoint::new(1.0, 0.0).with_leg(leg)]);
    p.advance_if_arrived(0.0, 0.0, 0.0);
    let v = p.compute_velocity(0.9, 0.0, 0.0);
    assert!(v.ground_speed() <= 0.005 + 1e-9, "{v:?}");
    assert!(v.ground_speed() > 0.0, "still closing: {v:?}");
}

/// The last millimetres of a precise approach go at its least speed, not at the
/// distance left: closing on the end at that would take ever longer.
#[test]
fn a_precise_approach_ends_at_its_least_speed() {
    let mut p = PathFollower::new(KinematicsModel::Differential, 1.0, 1.0);
    p.set_slow_down(1.2, 0.02);
    let leg = Leg {
        attitude: Attitude::Tangent { offset: 0.0 },
        precise: true,
        ..Leg::FREE
    };
    p.set_waypoints(vec![Waypoint::new(1.0, 0.0).with_leg(leg)]);
    p.advance_if_arrived(0.0, 0.0, 0.0);
    let settle = LegTuning::default().settle_mps;
    let v = p.compute_velocity(0.995, 0.0, 0.0).linear;
    assert!((v - settle).abs() < 1e-9, "{v}");
}

/// An omnidirectional robot pulled back onto its leg drives no faster than the
/// leg's limit along and across together.
#[test]
fn a_mecanum_pull_onto_the_line_stays_within_the_limit() {
    let leg = |speed_limit| Leg {
        attitude: Attitude::Tangent { offset: 0.0 },
        speed_limit,
        ..Leg::FREE
    };
    for (limit, top) in [(Some(0.2), 0.2), (None, 1.0)] {
        let mut p = PathFollower::new(KinematicsModel::Mecanum, 1.0, 1.0);
        p.set_waypoints(vec![Waypoint::new(10.0, 0.0).with_leg(leg(limit))]);
        p.advance_if_arrived(0.0, 0.0, 0.0);
        let v = p.compute_velocity(1.0, 0.2, 0.0);
        assert!(v.ground_speed() <= top + 1e-9, "{limit:?}: {v:?}");
        assert!(v.lateral < 0.0, "{limit:?}: pulled back: {v:?}");
    }
}

fn dock(heading: f64) -> Leg {
    Leg {
        attitude: Attitude::Fixed { heading },
        turn_at_start: true,
        precise: true,
        speed_limit: None,
    }
}

#[test]
fn a_precise_leg_that_reaches_its_end_off_its_line_or_heading_fails_instead_of_completing() {
    for model in [KinematicsModel::Differential, KinematicsModel::Mecanum] {
        for (y, theta, missed) in [
            (0.1, 0.2, true),
            (0.0, 0.2, true),
            (0.1, 0.0, true),
            (0.004, 0.005, false),
            (-0.004, -0.005, false),
        ] {
            let mut p = planner(model);
            p.set_waypoints(vec![Waypoint::new(1.0, 0.0).with_leg(dock(0.0))]);
            assert!(!p.advance_if_arrived(0.0, 0.0, 0.0), "aligned at the start");
            let arrived = p.advance_if_arrived(1.0, y, theta);
            assert_eq!(
                (arrived, p.is_complete(), p.fault().map(|f| f.fault)),
                if missed {
                    (false, false, Some(LegFault::Missed))
                } else {
                    (true, true, None)
                },
                "{model:?} at (1, {y}, {theta})"
            );
        }
    }
}

#[test]
fn a_precise_leg_that_runs_past_its_end_fails_instead_of_completing() {
    for model in [KinematicsModel::Differential, KinematicsModel::Mecanum] {
        for end in [1.0, -1.0] {
            for (past, missed) in [(0.10, true), (0.006, true), (0.004, false), (0.0, false)] {
                let mut p = planner(model);
                p.set_waypoints(vec![Waypoint::new(end, 0.0).with_leg(dock(0.0))]);
                assert!(!p.advance_if_arrived(0.0, 0.0, 0.0), "aligned at the start");
                let arrived = p.advance_if_arrived(end + end.signum() * past, 0.0, 0.0);
                assert_eq!(
                    (arrived, p.is_complete(), p.fault().map(|f| f.fault)),
                    if missed {
                        (false, false, Some(LegFault::Missed))
                    } else {
                        (true, true, None)
                    },
                    "{model:?} to {end}, {past} m past it"
                );
            }
        }
    }
}

#[test]
fn a_precise_leg_driven_backward_judges_its_end_the_same() {
    let mut p = planner(KinematicsModel::Differential);
    p.set_waypoints(vec![Waypoint::new(-1.0, 0.0).with_leg(dock(0.0))]);
    assert!(!p.advance_if_arrived(0.0, 0.0, 0.0));
    assert!(!p.advance_if_arrived(-1.0, 0.0, 0.2));
    assert_eq!(p.fault().map(|f| f.fault), Some(LegFault::Missed));
}

fn undock(heading: f64) -> Leg {
    Leg {
        attitude: Attitude::Fixed { heading },
        turn_at_start: false,
        precise: true,
        speed_limit: None,
    }
}

#[test]
fn a_differential_robot_docks_on_the_ports_axis_to_the_millimetre() {
    let mut p = planner(KinematicsModel::Differential);
    // The contact node 2 cm off the docking axis, the robot 3° off the heading.
    let start = (0.0, 0.02, 3.0_f64.to_radians());
    let path = vec![Waypoint::new(1.0, 0.0).with_leg(dock(0.0))];
    assert!(p.check(&path, start.0, start.1, start.2).is_ok());
    p.set_waypoints(path);

    let trace = drive(&mut p, start, 60.0);
    let (x, y, theta) = last(&trace);

    assert!(
        p.is_complete(),
        "the docking should end, stopped at {x}, {y}"
    );
    assert!((x - 1.0).abs() <= 0.003, "x {x}");
    assert!(y.abs() <= 0.003, "y {y}");
    assert!(theta.abs() <= 0.5_f64.to_radians(), "heading {theta}");
    assert!(trace.iter().all(|(_, c)| c.linear >= 0.0), "never backward");
}

#[test]
fn a_long_leg_at_full_speed_closes_on_its_line_without_swinging_across() {
    let mut p = planner(KinematicsModel::Differential);
    let leg = Leg {
        attitude: Attitude::Fixed { heading: 0.0 },
        turn_at_start: true,
        precise: false,
        speed_limit: None,
    };
    p.set_waypoints(vec![Waypoint::new(6.0, 0.0).with_leg(leg)]);
    let trace = drive(&mut p, (0.0, 0.3, 0.0), 60.0);

    assert!(p.is_complete());
    let overshoot = trace.iter().map(|((_, y, _), _)| -y).fold(0.0, f64::max);
    assert!(overshoot <= 0.03, "swung {overshoot} m past the line");
    let (_, y, _) = last(&trace);
    assert!(y.abs() <= 0.005, "y {y}");
}

#[test]
fn closing_on_the_line_never_swings_the_heading_past_the_departure_angle() {
    let mut p = planner(KinematicsModel::Differential);
    p.set_waypoints(vec![Waypoint::new(1.0, 0.0).with_leg(dock(0.0))]);
    // Held within 5°, a robot closes at most 1 m · tan 5° ≈ 8.7 cm over the leg.
    let trace = drive(&mut p, (0.0, 0.04, 0.0), 60.0);

    let limit = LegTuning::default().depart_rad;
    let worst = trace
        .iter()
        .map(|((_, _, t), _)| t.abs())
        .fold(0.0, f64::max);
    assert!(worst <= limit * 1.1, "the heading swung {worst} rad");
    let (x, y, theta) = last(&trace);
    assert!(p.is_complete());
    assert!(
        (x - 1.0).abs() <= 0.003 && y.abs() <= 0.003,
        "stopped at {x}, {y}"
    );
    assert!(theta.abs() <= 0.5_f64.to_radians(), "heading {theta}");
}

#[test]
fn a_precise_leg_creeps_inside_the_approach_zone() {
    let mut p = planner(KinematicsModel::Differential);
    p.set_waypoints(vec![Waypoint::new(1.0, 0.0).with_leg(dock(0.0))]);
    let trace = drive(&mut p, (0.0, 0.0, 0.0), 60.0);
    let tuning = LegTuning::default();
    for ((x, _, _), c) in &trace {
        if 1.0 - x <= tuning.approach_zone_m {
            assert!(
                c.linear <= tuning.creep_mps + 1e-9,
                "{} m/s at {x}",
                c.linear
            );
        }
    }
}

#[test]
fn a_differential_robot_leaves_backward_along_the_same_line_without_turning() {
    let mut p = planner(KinematicsModel::Differential);
    // Docked at (1, 0) facing +x; the contact node is behind it.
    let start = (1.0, 0.0, 0.2_f64.to_radians());
    let path = vec![Waypoint::new(0.0, 0.0).with_leg(undock(0.0))];
    assert!(p.check(&path, start.0, start.1, start.2).is_ok());
    p.set_waypoints(path);

    let trace = drive(&mut p, start, 60.0);
    let (x, y, _) = last(&trace);

    assert!(p.is_complete());
    assert!(x.abs() <= 0.003 && y.abs() <= 0.003, "stopped at {x}, {y}");
    assert!(trace.iter().all(|(_, c)| c.linear <= 0.0), "only backward");
    let worst = trace
        .iter()
        .map(|((_, _, t), _)| t.abs())
        .fold(0.0, f64::max);
    assert!(
        worst <= 1.0_f64.to_radians(),
        "the heading swung {worst} rad"
    );
}

#[test]
fn a_robot_allowed_to_turn_aligns_on_the_spot_before_it_moves() {
    let mut p = planner(KinematicsModel::Differential);
    p.set_waypoints(vec![Waypoint::new(1.0, 0.0).with_leg(dock(0.0))]);
    let trace = drive(&mut p, (0.0, 0.0, 0.5), 60.0);

    let first_move = trace
        .iter()
        .position(|(_, c)| c.linear.abs() > 0.0)
        .unwrap();
    let ((x, y, theta), _) = trace[first_move];
    assert!(x.abs() < 1e-12 && y.abs() < 1e-12, "turned on the spot");
    assert!(
        theta.abs() <= LegTuning::default().align_rad,
        "aligned to {theta} first"
    );
    assert!(p.is_complete());
}

#[test]
fn an_omnidirectional_robot_slides_in_sideways_keeping_its_heading() {
    let mut p = planner(KinematicsModel::Mecanum);
    // A side transfer: the robot faces +y and moves along +x into the dock.
    let start = (0.0, 0.01, FRAC_PI_2);
    let path = vec![Waypoint::new(1.0, 0.0).with_leg(dock(FRAC_PI_2))];
    assert!(p.check(&path, start.0, start.1, start.2).is_ok());
    p.set_waypoints(path);

    let trace = drive(&mut p, start, 60.0);
    let (x, y, theta) = last(&trace);

    assert!(p.is_complete());
    assert!(
        (x - 1.0).abs() <= 0.003 && y.abs() <= 0.003,
        "stopped at {x}, {y}"
    );
    let worst = trace
        .iter()
        .map(|((_, _, t), _)| kinematics::delta_theta(*t, FRAC_PI_2).abs())
        .fold(0.0, f64::max);
    assert!(
        worst <= 0.5_f64.to_radians(),
        "the heading swung {worst} rad"
    );
    assert!((theta - FRAC_PI_2).abs() <= 0.5_f64.to_radians());
}

#[test]
fn a_tangent_leg_drives_backward_with_the_offset_pi() {
    let mut p = planner(KinematicsModel::Differential);
    let leg = Leg {
        attitude: Attitude::Tangent { offset: PI },
        turn_at_start: false,
        precise: false,
        speed_limit: None,
    };
    // Heading 0 and the leg runs toward −x: backward with no turn.
    p.set_waypoints(vec![Waypoint::new(-2.0, 0.0).with_leg(leg)]);
    let trace = drive(&mut p, (0.0, 0.0, 0.0), 60.0);
    assert!(p.is_complete());
    assert!(trace.iter().all(|(_, c)| c.linear <= 0.0));
}

#[test]
fn a_differential_robot_refuses_a_leg_it_would_have_to_drive_sideways() {
    let p = planner(KinematicsModel::Differential);
    let sideways = Leg {
        attitude: Attitude::Tangent { offset: FRAC_PI_2 },
        ..Leg::FREE
    };
    let path = [Waypoint::new(1.0, 0.0).with_leg(sideways)];
    assert_eq!(
        p.check(&path, 0.0, 0.0, 0.0),
        Err(PathFault {
            leg: 0,
            fault: LegFault::Kinematics,
        })
    );
    // A fixed heading across the leg is the same leg.
    let across = [
        Waypoint::new(0.0, 1.0),
        Waypoint::new(1.0, 1.0).with_leg(dock(FRAC_PI_2)),
    ];
    assert_eq!(
        p.check(&across, 0.0, 0.0, 0.0),
        Err(PathFault {
            leg: 1,
            fault: LegFault::Kinematics,
        })
    );
    // An omnidirectional robot drives both.
    let omni = planner(KinematicsModel::Mecanum);
    assert!(omni.check(&path, 0.0, 0.0, 0.0).is_ok());
    assert!(omni.check(&across, 0.0, 0.0, 0.0).is_ok());
}

#[test]
fn a_leg_without_a_turn_is_refused_when_the_heading_is_off_at_its_start() {
    let p = planner(KinematicsModel::Differential);
    let path = [Waypoint::new(0.0, 1.0).with_leg(undock(FRAC_PI_2))];
    assert_eq!(
        p.check(&path, 0.0, 0.0, 0.0),
        Err(PathFault {
            leg: 0,
            fault: LegFault::NoTurn,
        })
    );
    // Inside the departure tolerance it goes.
    assert!(p.check(&path, 0.0, 0.0, FRAC_PI_2 - 0.05).is_ok());
    // The heading a leg ends with is the next leg's start.
    let chained = [
        Waypoint::new(1.0, 0.0).with_leg(undock(0.0)),
        Waypoint::new(1.0, 1.0).with_leg(undock(FRAC_PI_2)),
    ];
    assert_eq!(
        p.check(&chained, 0.0, 0.0, 0.0),
        Err(PathFault {
            leg: 1,
            fault: LegFault::NoTurn,
        })
    );
}

#[test]
fn a_heading_known_only_on_arrival_is_checked_there() {
    let mut p = planner(KinematicsModel::Differential);
    // A free leg toward +y ends facing about +y; the next leg allows no turn to +x.
    let path = vec![
        Waypoint::new(0.0, 1.0),
        Waypoint::new(1.0, 1.0).with_leg(undock(0.0)),
    ];
    assert!(
        p.check(&path, 0.0, 0.0, FRAC_PI_2).is_ok(),
        "unknown before"
    );
    p.set_waypoints(path);
    let trace = drive(&mut p, (0.0, 0.0, FRAC_PI_2), 60.0);
    assert_eq!(
        p.fault(),
        Some(PathFault {
            leg: 1,
            fault: LegFault::NoTurn,
        })
    );
    assert!(p.compute_velocity(0.0, 1.0, FRAC_PI_2).is_stopped());
    let (_, y, _) = last(&trace);
    assert!((y - 1.0).abs() < 0.2, "stopped where the leg starts");
}

#[test]
fn a_new_path_clears_the_fault() {
    let mut p = planner(KinematicsModel::Differential);
    p.set_waypoints(vec![
        Waypoint::new(0.0, 1.0),
        Waypoint::new(1.0, 1.0).with_leg(undock(0.0)),
    ]);
    drive(&mut p, (0.0, 0.0, FRAC_PI_2), 60.0);
    assert!(p.fault().is_some());
    p.set_waypoints(vec![Waypoint::new(0.0, 2.0)]);
    assert!(p.fault().is_none());
}

#[test]
fn a_leg_rule_round_trips_and_a_free_leg_is_not_written() {
    let docked = Waypoint::new(1.0, 2.0).with_leg(dock(0.5));
    let json = serde_json::to_string(&docked).unwrap();
    assert_eq!(serde_json::from_str::<Waypoint>(&json).unwrap(), docked);
    let free = serde_json::to_value(Waypoint::new(1.0, 2.0)).unwrap();
    assert!(free.get("leg").is_none());
    let old: Waypoint = serde_json::from_str(r#"{"x":1.0,"y":2.0}"#).unwrap();
    assert!(old.leg.is_free());
}

#[test]
fn a_heading_held_along_a_line_is_one_a_differential_robot_drives_either_way() {
    use std::f64::consts::{FRAC_PI_2, PI};
    let tuning = LegTuning::default();
    let diff = KinematicsModel::Differential;
    let (from, to) = ((0.0, 0.0), (1.0, 0.0));
    assert!(tuning.holds_heading(diff, from, to, 0.0), "forward");
    assert!(tuning.holds_heading(diff, from, to, PI), "backward");
    assert!(tuning.holds_heading(diff, from, to, 4.9_f64.to_radians()));
    assert!(!tuning.holds_heading(diff, from, to, 5.1_f64.to_radians()));
    assert!(!tuning.holds_heading(diff, from, to, FRAC_PI_2), "sideways");
    assert!(tuning.holds_heading(KinematicsModel::Mecanum, from, to, FRAC_PI_2));
    assert!(
        tuning.holds_heading(diff, from, from, FRAC_PI_2),
        "no length"
    );
    // A robot stopped a few millimetres beside its end: the leg has no direction
    // to read, and its arrival allows that offset.
    let beside = (0.003, 0.0);
    assert!(
        tuning.holds_heading(diff, from, beside, FRAC_PI_2),
        "3 mm beside"
    );
    assert!(
        !tuning.holds_heading(diff, from, (0.01, 0.0), FRAC_PI_2),
        "10 mm beside"
    );
}

/// A differential robot turned away from a leg without a rule turns on the spot
/// before it drives, rather than sweeping an arc beside the leg.
#[test]
fn a_differential_robot_turns_on_the_spot_before_it_drives_a_free_leg() {
    let mut p = planner(KinematicsModel::Differential);
    p.set_waypoints(vec![Waypoint::new(-2.0, 0.0)]);
    let trace = drive(&mut p, (0.0, 0.0, 0.0), 30.0);
    assert!(p.is_complete());
    let widest = trace
        .iter()
        .map(|((_, y, _), _)| y.abs())
        .fold(0.0, f64::max);
    assert!(widest < 0.05, "swept {widest} m beside the leg");
    let depart = LegTuning::default().depart_rad;
    for ((x, y, theta), command) in &trace {
        let error = kinematics::delta_theta(*theta, (0.0 - y).atan2(-2.0 - x)).abs();
        if error > depart {
            assert!(
                command.linear.abs() <= f64::EPSILON,
                "drove {error} rad turned away"
            );
        }
    }
}

/// A robot farther off a leg than the deviation limit has strayed: its path is
/// dropped. Inside the limit it drives on.
#[test]
fn a_robot_farther_off_a_leg_than_the_limit_has_strayed() {
    let limit = WATCH.line_m;
    let strayed = |aside: f64| {
        let mut p = watching();
        p.set_waypoints(vec![Waypoint::new(4.0, 0.0)]);
        p.advance_if_arrived(0.0, 0.0, 0.0);
        p.advance_if_arrived(2.0, aside, 0.0);
        p.fault().map(|f| f.fault)
    };
    assert_eq!(strayed(limit - 0.05), None);
    assert_eq!(strayed(limit + 0.05), Some(LegFault::Deviated));
    assert_eq!(strayed(-limit - 0.05), Some(LegFault::Deviated));
}

/// Aligned on a leg with an attitude rule, a robot heading further off it than the
/// limit has strayed; turning on the spot to align has not.
#[test]
fn a_robot_heading_further_off_a_ruled_leg_than_the_limit_has_strayed() {
    let limit = WATCH.heading_rad;
    let ruled = Leg {
        attitude: Attitude::Tangent { offset: 0.0 },
        turn_at_start: true,
        precise: false,
        speed_limit: None,
    };
    let mut p = watching();
    p.set_waypoints(vec![Waypoint::new(4.0, 0.0).with_leg(ruled)]);
    p.advance_if_arrived(0.0, 0.0, FRAC_PI_2);
    assert_eq!(p.fault(), None, "turning to align");
    p.advance_if_arrived(0.0, 0.0, 0.0);
    p.advance_if_arrived(1.0, 0.0, limit - 0.05);
    assert_eq!(p.fault(), None);
    p.advance_if_arrived(1.5, 0.0, limit + 0.05);
    assert_eq!(p.fault().map(|f| f.fault), Some(LegFault::Deviated));
}

/// A differential robot starts a fixed-heading leg off the line it holds, by the
/// leg's length times the angle between them, and closes on it on the way:
/// between the leg as drawn and that line it has not strayed.
#[test]
fn a_robot_closing_on_a_fixed_headings_line_from_the_drawn_leg_has_not_strayed() {
    let heading = 4.0_f64.to_radians();
    let leg = Leg {
        attitude: Attitude::Fixed { heading },
        turn_at_start: true,
        precise: false,
        speed_limit: None,
    };
    assert!(10.0 * heading.sin() > WATCH.line_m);
    let mut p = watching();
    p.set_waypoints(vec![Waypoint::new(10.0, 0.0).with_leg(leg)]);
    drive(&mut p, (0.0, 0.0, heading), 60.0);
    assert!(p.is_complete(), "{:?}", p.fault());
}

/// Without limits from the fleet the robot does not watch for straying; once they
/// are set it does, from the leg it drives on.
#[test]
fn a_robot_watches_for_straying_once_its_limits_are_set() {
    let mut p = planner(KinematicsModel::Differential);
    p.set_waypoints(vec![Waypoint::new(4.0, 0.0)]);
    p.advance_if_arrived(0.0, 0.0, 0.0);
    p.advance_if_arrived(1.0, 2.0, 0.0);
    assert_eq!(p.fault(), None, "no limits");
    p.set_leg_deviation(Some(WATCH));
    p.advance_if_arrived(1.5, 2.0, 0.0);
    assert_eq!(p.fault().map(|f| f.fault), Some(LegFault::Deviated));
}

/// While the navigation strategy steers round an obstacle the robot is off its leg
/// by design; once it is back, watching resumes.
#[test]
fn a_robot_steering_round_an_obstacle_has_not_strayed() {
    let aside = WATCH.line_m + 0.3;
    let mut p = watching();
    p.set_waypoints(vec![Waypoint::new(4.0, 0.0)]);
    p.advance_if_arrived(0.0, 0.0, 0.0);
    p.set_avoiding(true);
    p.advance_if_arrived(2.0, aside, 0.0);
    assert_eq!(p.fault(), None);
    p.set_avoiding(false);
    p.advance_if_arrived(2.5, 0.0, 0.0);
    assert_eq!(p.fault(), None, "back on the leg");
    p.advance_if_arrived(3.0, aside, 0.0);
    assert_eq!(p.fault().map(|f| f.fault), Some(LegFault::Deviated));
}

/// A robot beside its path's end, or past it, has not reached it, however far along
/// the last leg it is: with or without limits, a path ends at its node.
#[test]
fn a_robot_away_from_its_paths_end_has_not_reached_it() {
    let at = |limits, place: (f64, f64)| {
        let mut p = planner(KinematicsModel::Differential);
        p.set_leg_deviation(limits);
        p.set_waypoints(vec![Waypoint::new(40.0, 0.0).with_leg(tangent(true))]);
        p.advance_if_arrived(0.0, 0.0, 0.0);
        p.advance_if_arrived(place.0, place.1, 0.0);
        (p.is_complete(), p.fault().is_some())
    };
    for place in [(45.0, -30.0), (40.0, -29.6), (40.0, 0.4), (40.4, 0.0)] {
        assert_eq!(at(None, place), (false, true), "at {place:?}, no limits");
    }
    for place in [(40.0, 0.4), (40.4, 0.0)] {
        assert_eq!(at(Some(WATCH), place), (false, true), "at {place:?}");
    }
    for limits in [None, Some(WATCH)] {
        assert_eq!(at(limits, (40.0, 0.15)), (true, false), "at the node");
    }
}

/// Nor has it reached a node it is to turn at: the turn is clear of the neighbours
/// only there. One it drives through it passes at any distance its limits allow.
#[test]
fn a_robot_beside_a_node_it_turns_at_has_not_reached_it() {
    let passed = |next: (f64, f64)| {
        let mut p = watching();
        p.set_waypoints(vec![
            Waypoint::new(4.0, 0.0).with_leg(tangent(true)),
            Waypoint::new(next.0, next.1).with_leg(tangent(true)),
        ]);
        p.advance_if_arrived(0.0, 0.0, 0.0);
        p.advance_if_arrived(4.0, 0.4, 0.0);
        (p.leg_index(), p.fault().is_some())
    };
    assert_eq!(passed((4.0, 4.0)), (0, true), "a corner");
    assert_eq!(passed((8.0, 0.0)), (1, false), "a node on the way");
}

// ── Curves ─────────────────────────────────────────────────────────

/// A leg along the quarter circle of radius 2 from `(x, y)` heading `heading`,
/// turning left, with `leg`'s rule.
fn bend(x: f64, y: f64, heading: f64, leg: Leg) -> Waypoint {
    let (s, c) = heading.sin_cos();
    let end = (x + 2.0 * (c - s), y + 2.0 * (s + c));
    let arc = probe_math::nurbs::Nurbs::arc([x, y], heading, [end.0, end.1]).unwrap();
    Waypoint::new(end.0, end.1)
        .with_leg(leg)
        .with_curve(LegCurve::new(arc).unwrap())
}

fn tangent(turn_at_start: bool) -> Leg {
    Leg {
        attitude: Attitude::Tangent { offset: 0.0 },
        turn_at_start,
        ..Leg::FREE
    }
}

/// A follower of `kinematics` that drives bends at 0.5 m/s² and looks ahead.
fn curving(kinematics: KinematicsModel) -> PathFollower {
    let mut p = PathFollower::new(kinematics, 1.5, 1.0);
    p.set_leg_tuning(LegTuning {
        curve_lateral_accel: Some(0.5),
        ..LegTuning::default()
    });
    p.set_slow_down(1.2, 0.01);
    p
}

/// Drives `p` from `pose` as [`drive`] does, keeping the leg each command was
/// given on.
fn drive_legs(
    p: &mut PathFollower,
    pose: RobotPose,
    seconds: f64,
) -> Vec<(usize, RobotPose, VelocityCommand)> {
    drive_through(p, pose, seconds, Plant::IDEAL, 0.01).trace
}

/// A straight leg, a bend and a straight leg meeting along their tangents are
/// driven through without stopping: on the bend at the speed its curvature allows
/// and on its line, at the joins without slowing down.
#[test]
fn a_differential_robot_drives_through_a_bend_without_stopping() {
    let mut p = curving(KinematicsModel::Differential);
    p.set_turn_rate(0.6);
    p.set_turn_speed(0.8);
    p.set_waypoints(vec![
        Waypoint::new(2.0, 0.0).with_leg(tangent(true)),
        bend(2.0, 0.0, 0.0, tangent(false)),
        Waypoint::new(4.0, 4.0).with_leg(tangent(false)),
    ]);
    let trace = drive_legs(&mut p, (0.0, 0.0, 0.0), 30.0);
    assert!(p.is_complete(), "{:?}", p.fault());
    let (_, end, _) = *trace.last().unwrap();
    assert!((end.0 - 4.0).hypot(end.1 - 4.0) < 0.2, "{end:?}");
    assert!((end.2 - FRAC_PI_2).abs() < 0.05, "{end:?}");
    // The bend allows the square root of 0.5 / 0.5 on a radius of 2. Its leg
    // begins short of it, where the leg before gives way; the robot is down to the
    // bend's speed by where the bend itself begins.
    let on_bend: Vec<_> = trace
        .iter()
        .filter(|(leg, pose, _)| *leg == 1 && pose.0 >= 2.0 && pose.1 <= 2.0)
        .collect();
    assert!(on_bend.len() > 100);
    for (_, pose, c) in &on_bend {
        let radial = (pose.0 - 2.0).hypot(pose.1 - 2.0) - 2.0;
        assert!(radial.abs() < 0.02, "on the bend: {pose:?}");
        assert!(c.linear <= 1.0 + 1e-6, "within the bend's limit: {c:?}");
        assert!(c.linear > 0.6, "never stopping on it: {c:?} at {pose:?}");
    }
    // From full speed on the leg before down to the bend's, and on through both
    // joins until the last metre.
    assert!(trace.iter().any(|(leg, _, c)| *leg == 0 && c.linear > 1.4));
    let through = trace
        .iter()
        .skip(100)
        .filter(|(_, pose, _)| (pose.0 - 4.0).hypot(pose.1 - 4.0) > 1.0);
    for (leg, pose, c) in through {
        assert!(c.linear > 0.6, "leg {leg} at {pose:?}: {c:?}");
    }
}

/// An omnidirectional robot keeps one heading round a bend, sliding along it.
#[test]
fn a_mecanum_robot_keeps_one_heading_round_a_bend() {
    let mut p = curving(KinematicsModel::Mecanum);
    let fixed = Leg {
        attitude: Attitude::Fixed { heading: 0.0 },
        turn_at_start: false,
        ..Leg::FREE
    };
    p.set_waypoints(vec![bend(0.0, 0.0, 0.0, fixed)]);
    let trace = drive_legs(&mut p, (0.0, 0.0, 0.0), 30.0);
    assert!(p.is_complete(), "{:?}", p.fault());
    for (_, pose, c) in &trace {
        assert!(pose.2.abs() < 0.02, "heading kept: {pose:?}");
        let radial = pose.0.hypot(pose.1 - 2.0) - 2.0;
        assert!(radial.abs() < 0.02, "on the bend: {pose:?}");
        assert!(c.ground_speed() <= 1.0 + 1e-6, "{c:?}");
    }
    assert!(trace.iter().any(|(_, _, c)| c.lateral > 0.5), "slides");
}

/// An omnidirectional robot that took the line after a bend a little before the
/// join, still on the bend, slides on along the bend: the way it is sent is the
/// bend's tangent there, with no pull toward the line drawn back, which runs
/// inside the bend.
#[test]
fn a_mecanum_robot_short_of_the_line_after_a_bend_slides_on_along_the_bend() {
    let mut p = curving(KinematicsModel::Mecanum);
    let fixed = Leg {
        attitude: Attitude::Fixed { heading: 0.0 },
        turn_at_start: false,
        ..Leg::FREE
    };
    p.set_waypoints(vec![
        bend(0.0, 0.0, 0.0, fixed),
        Waypoint::new(2.0, 5.0).with_leg(fixed),
    ]);
    p.advance_if_arrived(0.0, 0.0, 0.0);
    // 0.1 m short of the join, on the bend round (0, 2) of radius 2.
    let angle = -0.05_f64;
    let (x, y) = (2.0 * angle.cos(), 2.0f64.mul_add(angle.sin(), 2.0));
    p.advance_if_arrived(x, y, 0.0);
    assert_eq!(p.leg_index(), 1, "the line after is taken");
    let c = p.compute_velocity(x, y, 0.0);
    assert!(c.ground_speed() > 0.1, "{c:?}");
    let sent = c.lateral.atan2(c.linear);
    let along = angle + std::f64::consts::FRAC_PI_2;
    assert!(
        (sent - along).abs() < 0.01,
        "sent at {sent} against the bend's {along}"
    );
    // The line drawn back lies outside the bend here, `2 − x` away: the robot is
    // not pulled out toward it. The bend is followed as sampled, to a millimetre.
    let outward = c.linear.mul_add(angle.cos(), c.lateral * angle.sin());
    let toward_line = LegTuning::default().line_gain * (2.0 - x);
    assert!(
        outward < 0.5 * toward_line,
        "pulled out at {outward} against {toward_line} toward the line"
    );
}

/// A bend ahead is slowed into like a slower leg: from where the leg before gives
/// way, at the robot's rate of slowing down.
#[test]
fn a_bend_ahead_is_slowed_into() {
    let mut p = curving(KinematicsModel::Differential);
    p.set_slow_down(1.2, 0.0);
    p.set_waypoints(vec![
        Waypoint::new(2.0, 0.0).with_leg(tangent(true)),
        bend(2.0, 0.0, 0.0, tangent(false)),
    ]);
    p.advance_if_arrived(0.0, 0.0, 0.0);
    // The bend allows 1 m/s and begins short of (2, 0) by the arrival distance.
    let cap = |x: f64| 1.2f64.mul_add(2.0 * (2.0 - 0.15 - x), 1.0).sqrt();
    for x in [1.4, 1.6, 1.8] {
        let v = p.compute_velocity(x, 0.0, 0.0).linear;
        assert!((v - cap(x)).abs() < 1e-6, "at {x}: {v} against {}", cap(x));
    }
    assert!((p.compute_velocity(0.5, 0.0, 0.0).linear - 1.5).abs() < 1e-9);
}

/// Through a join where two legs meet along one heading the robot drives on; at a
/// corner or at the path's end it comes down along its braking curve, a period
/// late, onto the node's centre, and without a rate to look ahead by, to the
/// distance left in m/s.
#[test]
fn the_robot_slows_toward_a_waypoint_only_where_it_must_stop() {
    let late: f64 = 1.2 * 0.01;
    let room = 2.0 * 1.2 * (0.2 - LegTuning::default().node_stop_m);
    let braking = late.mul_add(late, room).sqrt() - late;
    let straight = |turn_at_start| Waypoint::new(4.0, 0.0).with_leg(tangent(turn_at_start));
    let corner = Waypoint::new(2.0, 2.0).with_leg(tangent(true));
    let first = Waypoint::new(2.0, 0.0).with_leg(tangent(true));
    let speed_at = |p: &mut PathFollower, path: Vec<Waypoint>| {
        p.set_waypoints(path);
        p.advance_if_arrived(0.0, 0.0, 0.0);
        p.compute_velocity(1.8, 0.0, 0.0).linear
    };
    let mut p = curving(KinematicsModel::Differential);
    let cases = [
        (
            vec![first.clone(), straight(false)],
            1.5,
            "through the join",
        ),
        (
            vec![first.clone(), straight(true)],
            1.5,
            "a join within the alignment",
        ),
        (vec![first.clone(), corner], braking, "a corner"),
        (vec![first.clone()], braking, "the end"),
    ];
    for (path, want, case) in cases {
        let v = speed_at(&mut p, path);
        assert!((v - want).abs() < 1e-9, "{case}: {v}");
    }
    let mut blind = PathFollower::new(KinematicsModel::Differential, 1.5, 1.0);
    let v = speed_at(&mut blind, vec![first, straight(false)]);
    assert!((v - 0.2).abs() < 1e-9, "no rate: {v}");
}

/// A robot that travels along its heading cannot keep one heading round a bend; no
/// robot drives a precise curve, and a model without a lateral limit drives none.
/// Where a bend's end tangent does not meet the next leg's start, a turn is
/// needed.
#[test]
fn a_curve_a_robot_cannot_drive_is_refused() {
    let fixed = Leg {
        attitude: Attitude::Fixed { heading: 0.0 },
        ..Leg::FREE
    };
    let refused = |p: &PathFollower, path: &[Waypoint]| {
        p.check(path, 0.0, 0.0, 0.0).map_err(|f| (f.leg, f.fault))
    };
    let differential = curving(KinematicsModel::Differential);
    assert_eq!(
        refused(&differential, &[bend(0.0, 0.0, 0.0, fixed)]),
        Err((0, LegFault::Kinematics))
    );
    let mecanum = curving(KinematicsModel::Mecanum);
    assert_eq!(refused(&mecanum, &[bend(0.0, 0.0, 0.0, fixed)]), Ok(()));
    let precise = Leg {
        precise: true,
        ..tangent(true)
    };
    assert_eq!(
        refused(&differential, &[bend(0.0, 0.0, 0.0, precise)]),
        Err((0, LegFault::Curve))
    );
    let flat = PathFollower::new(KinematicsModel::Differential, 1.5, 1.0);
    assert_eq!(
        refused(&flat, &[bend(0.0, 0.0, 0.0, tangent(true))]),
        Err((0, LegFault::Curve))
    );
    // The bend ends heading +y; a leg on along +x without a turn cannot follow.
    let then = |turn_at_start| Waypoint::new(4.0, 2.0).with_leg(tangent(turn_at_start));
    let turning = [bend(0.0, 0.0, 0.0, tangent(true)), then(true)];
    assert_eq!(refused(&differential, &turning), Ok(()));
    let unturning = [bend(0.0, 0.0, 0.0, tangent(true)), then(false)];
    assert_eq!(
        refused(&differential, &unturning),
        Err((1, LegFault::NoTurn))
    );
    // A curve without a rule is driven facing along it.
    assert_eq!(
        refused(&differential, &[bend(0.0, 0.0, 0.0, Leg::FREE)]),
        Ok(())
    );
}

/// The robot watches for straying from a bend as drawn, the curve itself.
#[test]
fn a_robot_off_a_bend_has_strayed() {
    let mut p = curving(KinematicsModel::Differential);
    p.set_leg_deviation(Some(WATCH));
    p.set_waypoints(vec![bend(0.0, 0.0, 0.0, tangent(true))]);
    p.advance_if_arrived(0.0, 0.0, 0.0);
    // Halfway round, outside the bend by `off`, heading along it.
    let at = |off: f64| {
        let r = 2.0 + off;
        (r * (PI / 4.0).sin(), 2.0 - r * (PI / 4.0).cos())
    };
    let (x, y) = at(0.3);
    p.advance_if_arrived(x, y, PI / 4.0);
    assert_eq!(p.fault(), None, "inside the limit");
    let (x, y) = at(0.6);
    p.advance_if_arrived(x, y, PI / 4.0);
    assert_eq!(p.fault().map(|f| f.fault), Some(LegFault::Deviated));
}

/// A slow leg past a node ahead the robot turns at is slowed into from where the
/// robot will take it, within that node's arrival distance, while the node is still
/// a leg ahead: the leg between is too short to slow down on once it is the current
/// one.
#[test]
fn a_slow_leg_past_a_turn_ahead_is_slowed_into_before_the_turn_is_the_next_stop() {
    let reach = |x, arrival| Waypoint {
        arrival_m: Some(arrival),
        ..Waypoint::new(x, 0.0).with_leg(tangent(true))
    };
    let last = Waypoint::new(10.5, 2.0).with_leg(Leg {
        speed_limit: Some(0.01),
        ..tangent(true)
    });
    // From x = 8.49 the slow leg begins 2.0 m on, where the robot takes it within
    // the node stop distance of the turn, since it turns there, whatever the
    // join's before it; one tick late at 1.2 m/s².
    let begins = 10.5 - 8.49 - LegTuning::default().node_stop_m;
    let late = 1.2_f64 * 0.02;
    let cap = 2.0f64
        .mul_add(1.2 * begins, late.mul_add(late, 0.01 * 0.01))
        .sqrt()
        - late;
    for join in [1.5, 0.3] {
        let mut p = curving(KinematicsModel::Differential);
        p.set_slow_down(1.2, 0.02);
        p.set_waypoints(vec![reach(10.0, join), reach(10.5, 1.5), last.clone()]);
        p.advance_if_arrived(0.0, 0.0, 0.0);
        let at = p.compute_velocity(8.49, 0.0, 0.0).linear;
        assert!(at <= cap + 1e-9, "join {join}: {at} against {cap}");
        assert!(
            at > 1.0,
            "join {join}: no slower than the slow leg asks: {at}"
        );
    }
}

/// The end of the path a short leg ahead is slowed into before that leg is the
/// current one.
#[test]
fn the_end_of_the_path_a_short_leg_ahead_is_slowed_into() {
    let mut p = curving(KinematicsModel::Differential);
    p.set_slow_down(1.2, 0.02);
    p.set_waypoints(vec![
        Waypoint {
            arrival_m: Some(0.1),
            ..Waypoint::new(10.0, 0.0).with_leg(tangent(true))
        },
        Waypoint::new(10.2, 0.0).with_leg(tangent(true)),
    ]);
    p.advance_if_arrived(0.0, 0.0, 0.0);
    let at = p.compute_velocity(9.8, 0.0, 0.0).linear;
    let late: f64 = 1.2 * 0.02;
    let room = 2.0 * 1.2 * (0.4 - LegTuning::default().node_stop_m);
    let braking = late.mul_add(late, room).sqrt() - late;
    assert!(
        at <= braking + 1e-9,
        "0.4 m from the end: {at} against {braking}"
    );
}

/// A follower on the quarter circle of radius 2 after a line from the origin,
/// standing on it `before` radians short of its end, headed `off` from its
/// tangent, its turn rate changing at `turn_rate`.
fn on_the_bend(turn_rate: f64, before: f64, off: f64) -> (PathFollower, (f64, f64, f64)) {
    let mut p = curving(KinematicsModel::Differential);
    p.set_turn_rate(turn_rate);
    p.set_turn_speed(0.8);
    p.set_waypoints(vec![
        Waypoint::new(2.0, 0.0).with_leg(tangent(true)),
        bend(2.0, 0.0, 0.0, tangent(false)),
        Waypoint::new(4.0, 6.0).with_leg(tangent(false)),
    ]);
    p.advance_if_arrived(0.0, 0.0, 0.0);
    p.advance_if_arrived(2.0, 0.0, 0.0);
    // Round the centre (2, 2) from below it, counter-clockwise.
    let angle = -before;
    let pose = (
        2.0f64.mul_add(angle.cos(), 2.0),
        2.0f64.mul_add(angle.sin(), 2.0),
        angle + FRAC_PI_2 + off,
    );
    (p, pose)
}

/// Under a load's lateral jerk a join's limit is the speed at which the turn's
/// rate there lets the robot turn into the bend: the same whatever speed the
/// robot has now, slower or faster, where a rate taken at that speed would show a
/// slower robot a higher limit that comes down as it speeds up toward it.
#[test]
fn a_joins_limit_under_a_lateral_jerk_is_the_same_at_any_speed() {
    let limit_at = |speed: f64| {
        let mut p = curving(KinematicsModel::Differential);
        p.set_turn_speed(0.8);
        // Taken at the speed the robot has now, as the shaper narrows it.
        p.set_turn_rate(1.0_f64.min(0.3 / (2.0 * speed)));
        p.set_turn_reach(1.0, 0.3);
        p.set_waypoints(vec![
            Waypoint::new(2.0, 0.0).with_leg(tangent(true)),
            bend(2.0, 0.0, 0.0, tangent(false)),
        ]);
        p.advance_if_arrived(0.0, 0.0, 0.0);
        p.advance_if_arrived(2.0, 0.0, 0.0);
        p.set_speed_now(speed);
        let _ = p.compute_velocity(2.0, 0.0, 0.0);
        p.planned_ceiling()
    };
    // `(24·α²·e / Δk³)^¼` with `α = 0.8·min(1, 0.3 / 2v)` taken at the limit `v`.
    let c = (24.0 * LegTuning::default().join_offset_m / 0.125_f64)
        .sqrt()
        .sqrt();
    let expected = at_own_speed(c, (TURN_HEADROOM, TURN_HEADROOM * 0.3 / 2.0));
    for speed in [0.1, 0.3, 0.6, 0.9] {
        let limit = limit_at(speed);
        assert!(
            (limit - expected).abs() < 1e-9,
            "at {speed}: {limit} for {expected}"
        );
    }
}

/// A robot standing short of a leg's start, on the bend that runs into it and
/// headed off the bend, turns on the spot to the way the bend runs where it
/// stands, the heading it is aligned on there, and drives on once its turn has
/// wound down within the departure angle, the leg being no precise one: turned
/// to the leg's own heading instead, it would never be aligned.
#[test]
fn a_robot_standing_short_of_a_leg_turns_to_the_bends_way_and_drives_on() {
    let mut p = curving(KinematicsModel::Differential);
    p.set_turn_rate(0.6);
    p.set_turn_speed(0.8);
    p.set_waypoints(vec![
        Waypoint::new(2.0, 0.0).with_leg(tangent(true)),
        bend(2.0, 0.0, 0.0, tangent(false)),
        Waypoint::new(4.0, 6.0).with_leg(tangent(true)),
    ]);
    p.advance_if_arrived(0.0, 0.0, 0.0);
    p.advance_if_arrived(2.0, 0.0, 0.0);
    // 0.1 m short of (4, 2) round the centre (2, 2), headed 0.2 rad off the bend.
    let angle = -0.05_f64;
    let (x, y) = (
        2.0f64.mul_add(angle.cos(), 2.0),
        2.0f64.mul_add(angle.sin(), 2.0),
    );
    let mut theta = angle + FRAC_PI_2 + 0.2;
    let (dt, mut turn, mut departed) = (0.01, 0.0_f64, false);
    for _ in 0..2_000 {
        p.set_turn_now(turn, true);
        p.advance_if_arrived(x, y, theta);
        let cmd = p.compute_velocity(x, y, theta);
        if cmd.linear > 0.0 {
            departed = true;
            break;
        }
        // A shaper's turn, changing no faster than the rate.
        turn += (cmd.angular - turn).clamp(-0.6 * dt, 0.6 * dt);
        theta += turn * dt;
    }
    assert_eq!(p.fault(), None);
    assert_eq!(p.leg_index(), 2);
    assert!(departed, "still turning at {theta}");
    assert!((theta - (angle + FRAC_PI_2)).abs() <= LegTuning::default().depart_rad);
}

/// Round a bend the robot's turn `ω = v·k` changes by `k·v̇` with its speed, so
/// the speed changes there no faster than the share of the turn rate a bend
/// takes allows: up from the speed it has, and down for its heading's own
/// slowing. Off the bend it speeds up as the shaper lets it.
#[test]
fn round_a_bend_the_speed_changes_no_faster_than_the_turn_follows() {
    let (mut p, (x, y, theta)) = on_the_bend(0.6, std::f64::consts::FRAC_PI_4, 0.0);
    // 0.8 of 0.6 rad/s² over a curvature of 0.5, for a period of 10 ms.
    let step = 0.8 * 0.6 / 0.5 * 0.01;
    p.set_speed_now(0.3);
    let up = p.compute_velocity(x, y, theta).linear;
    assert!((up - (0.3 + step)).abs() < 1e-9, "up from 0.3: {up}");

    let (mut p, (x, y, theta)) = on_the_bend(0.6, std::f64::consts::FRAC_PI_4, 0.2);
    // Headed 0.2 rad off, the heading's own slowing asks for about 0.94 m/s.
    p.set_speed_now(0.99);
    let down = p.compute_velocity(x, y, theta).linear;
    assert!(
        (down - (0.99 - step)).abs() < 1e-9,
        "down from 0.99 headed off: {down}"
    );

    let mut p = curving(KinematicsModel::Differential);
    p.set_turn_rate(0.6);
    p.set_waypoints(vec![Waypoint::new(5.0, 0.0).with_leg(tangent(true))]);
    p.advance_if_arrived(0.0, 0.0, 0.0);
    p.set_speed_now(0.3);
    let line = p.compute_velocity(0.0, 0.0, 0.0).linear;
    assert!(line > 1.0, "a line: {line}");
}

/// A join ahead on a bend is slowed into at the rate the bend allows, slower than
/// on a line: the turn would fall behind slowing at the line's.
#[test]
fn a_join_ahead_on_a_bend_is_slowed_into_at_the_bends_rate() {
    let (p, (x, y, theta)) = on_the_bend(0.2, 20f64.to_radians(), 0.0);
    // The join's limit and half its turn at 0.8 of 0.2 rad/s² for a step of 0.5.
    let rate = 0.8 * 0.2;
    let limit = (24.0 * rate * rate * 0.01 / 0.125_f64).powf(0.25);
    let half = limit * limit * 0.5 / (2.0 * rate);
    let room = |slowing: f64| slowing * (2.0 * 20f64.to_radians() - half);
    let cap = |slowing: f64| {
        let late = slowing * 0.01;
        (late
            .mul_add(late, limit.mul_add(limit, 2.0 * room(slowing)))
            .sqrt()
            - late)
            .max(limit)
    };
    let v = p.compute_velocity(x, y, theta).linear;
    assert!(
        v <= cap(rate / 0.5) + 1e-3,
        "{v} against {}",
        cap(rate / 0.5)
    );
    assert!(
        v < 0.9 * cap(1.2),
        "{v} slowed into at the line's {}",
        cap(1.2)
    );
}

/// A heading error is closed by a turn proportional to it near it, and farther
/// out by one the robot can still brake from at the rate allowed and not swing
/// past: `ω² / 2a` stays within the error. The two meet without a step.
#[test]
fn a_heading_error_is_closed_without_swinging_past() {
    let (gain, rate) = (2.0, 0.12);
    let edge = rate / (gain * gain);
    assert!((closing_turn(edge / 2.0, gain, rate) - gain * edge / 2.0).abs() < 1e-12);
    let (below, above) = (
        closing_turn(edge - 1e-9, gain, rate),
        closing_turn(edge + 1e-9, gain, rate),
    );
    assert!((above - below).abs() < 1e-6, "{below} | {above}");
    for error in [0.05, 0.3, 1.0, 3.0] {
        let turn = closing_turn(error, gain, rate);
        assert!(turn * turn / (2.0 * rate) <= error, "{error}: {turn}");
        assert!(turn < gain * error, "{error}: below the proportional turn");
        assert!((closing_turn(-error, gain, rate) + turn).abs() < 1e-12);
    }
    assert!((closing_turn(1.0, gain, f64::INFINITY) - gain).abs() < 1e-12);
}

/// A leg without a rule after a bend holds the join's limit only as far as the
/// robot turns out of it, not all the way to its end: past that it drives on at
/// the leg's own speed.
#[test]
fn a_leg_without_a_rule_after_a_bend_holds_the_join_only_while_turning_out() {
    let mut p = curving(KinematicsModel::Differential);
    p.set_turn_rate(0.6);
    p.set_turn_speed(0.8);
    p.set_waypoints(vec![
        Waypoint::new(2.0, 0.0).with_leg(tangent(true)),
        bend(2.0, 0.0, 0.0, tangent(false)),
        Waypoint::new(4.0, 12.0),
    ]);
    p.advance_if_arrived(0.0, 0.0, 0.0);
    p.advance_if_arrived(2.0, 0.0, 0.0);
    p.advance_if_arrived(4.0, 2.0, FRAC_PI_2);
    assert_eq!(p.remaining(), 1, "on the leg without a rule");
    // The join's limit: 0.8 of 0.6 rad/s² for a step of 0.5.
    let rate = 0.8 * 0.6;
    let limit = (24.0 * rate * rate * 0.01 / 0.125_f64).powf(0.25);
    let near = p.compute_velocity(4.0, 2.1, FRAC_PI_2).linear;
    assert!(near <= limit + 1e-9, "turning out: {near} against {limit}");
    let on = p.compute_velocity(4.0, 5.0, FRAC_PI_2).linear;
    assert!(on > 1.4, "3 m on: {on}");
}

// ── A path started on the link the robot stands on ────────────────────────

/// The leg to `(x, y)` along the link from `from` that a robot stands on, with
/// `attitude`, as the robot server builds it: turning nowhere on it.
fn on_link(x: f64, y: f64, from: (f64, f64), attitude: Attitude) -> Waypoint {
    Waypoint::new(x, y)
        .with_leg(Leg {
            attitude,
            turn_at_start: false,
            ..Leg::FREE
        })
        .with_from(from.0, from.1)
}

/// A robot standing on a link drives on along it from where it stands: it never
/// turns on the spot, and closes on the link as drawn, not on the line from where
/// it stands to the link's end, which a leg without a start would follow.
#[test]
fn a_robot_standing_on_a_link_drives_on_along_it_without_turning() {
    let joined = on_link(4.0, 0.0, (0.0, 0.0), Attitude::Tangent { offset: 0.0 });
    let start = (1.0, 0.1, 0.0);
    let mut p = planner(KinematicsModel::Differential);
    assert_eq!(
        p.check(std::slice::from_ref(&joined), start.0, start.1, start.2),
        Ok(())
    );
    p.set_waypoints(vec![joined.clone()]);
    let trace = drive(&mut p, start, 30.0);
    assert!(p.is_complete(), "{:?}", p.fault());
    for ((x, y, _), c) in &trace {
        assert!(
            c.linear > 0.0 || c.is_stopped(),
            "turned on the spot at ({x}, {y}): {c:?}"
        );
        assert!(*y >= -0.005, "swung across the link: {y} at {x}");
    }
    let (_, on, _) = last(&trace);
    assert!(on.abs() <= 0.01, "on the link at the end: {on}");

    let mut p = planner(KinematicsModel::Differential);
    p.set_waypoints(vec![Waypoint {
        from: None,
        ..joined
    }]);
    let (_, off, _) = last(&drive(&mut p, start, 30.0));
    assert!(
        on.abs() < off.abs(),
        "closer than from where it stood: {on} against {off}"
    );
}

/// A robot standing halfway round a bend, headed along it, drives on round it
/// from there: its heading is judged against the bend where it stands, not where
/// the bend begins.
#[test]
fn a_robot_standing_on_a_bend_drives_on_round_it_from_where_it_stands() {
    let quarter = bend(0.0, 0.0, 0.0, tangent(false)).with_from(0.0, 0.0);
    let half = PI / 4.0;
    let start = (2.0 * half.sin(), 2.0 - 2.0 * half.cos(), half);
    let mut p = curving(KinematicsModel::Differential);
    assert_eq!(
        p.check(std::slice::from_ref(&quarter), start.0, start.1, start.2),
        Ok(())
    );
    p.set_waypoints(vec![quarter]);
    let trace = drive_legs(&mut p, start, 30.0);
    assert!(p.is_complete(), "{:?}", p.fault());
    for (_, (x, y, _), c) in &trace {
        let radial = x.hypot(y - 2.0) - 2.0;
        assert!(radial.abs() < 0.02, "on the bend: ({x}, {y})");
        assert!(
            c.linear > 0.0 || c.is_stopped(),
            "turned on the spot: {c:?}"
        );
    }
}

/// A robot standing on a link drawn to be driven backward backs on along it, the
/// way it faces, without turning.
#[test]
fn a_robot_standing_on_a_backward_link_backs_on_along_it() {
    let path = vec![on_link(
        4.0,
        0.0,
        (0.0, 0.0),
        Attitude::Tangent { offset: PI },
    )];
    let start = (1.5, 0.0, PI);
    let mut p = planner(KinematicsModel::Differential);
    assert_eq!(p.check(&path, start.0, start.1, start.2), Ok(()));
    p.set_waypoints(path);
    let trace = drive(&mut p, start, 30.0);
    assert!(p.is_complete(), "{:?}", p.fault());
    for ((x, _, theta), c) in &trace {
        assert!(c.linear <= 0.0, "backward only: {c:?} at {x}");
        assert!(
            kinematics::delta_theta(*theta, PI).abs() <= 1.0_f64.to_radians(),
            "kept facing back: {theta} at {x}"
        );
    }
}

/// A robot on a link but turned away from how the link is driven, or not on the
/// link at all, is refused the path before it moves: it would have to turn on the
/// link, or cross open ground to it.
#[test]
fn a_path_from_a_link_the_robot_is_turned_from_or_off_is_refused() {
    let path = [on_link(
        4.0,
        0.0,
        (0.0, 0.0),
        Attitude::Tangent { offset: 0.0 },
    )];
    let p = planner(KinematicsModel::Differential);
    let refused = |x, y, theta| p.check(&path, x, y, theta).map_err(|f| (f.leg, f.fault));
    assert_eq!(refused(1.5, 0.05, 0.03), Ok(()));
    assert_eq!(refused(1.5, 0.0, 0.2), Err((0, LegFault::NoTurn)), "turned");
    assert_eq!(
        refused(1.5, 0.0, PI),
        Err((0, LegFault::NoTurn)),
        "facing back"
    );
    assert_eq!(
        refused(1.5, 0.5, 0.0),
        Err((0, LegFault::Deviated)),
        "beside it"
    );
    assert_eq!(
        refused(-0.5, 0.0, 0.0),
        Err((0, LegFault::Deviated)),
        "short of it"
    );
}

// ── Drives that do not do exactly what they are told ──────────────────────

/// How a drive ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    Done,
    Fault(LegFault),
    Timeout,
}

fn end_of(p: &PathFollower) -> End {
    match p.fault() {
        Some(f) => End::Fault(f.fault),
        None if p.is_complete() => End::Done,
        None => End::Timeout,
    }
}

/// The control periods the numbers are measured at, ms: a real-time Linux
/// robot, the least a Windows one keeps, the usual, a slow model.
const PERIODS: [u32; 4] = [5, 10, 20, 40];

/// The plants the follower's numbers are measured under at a control period of
/// `period` (s): one late is a command reaching the wheels a period after it
/// was given, one lagging a first-order lag of a period. The delays, lags and
/// slips are synthetic: no drive's measurements stand behind them.
const fn plants(period: f64) -> [(&'static str, Plant); 6] {
    [
        ("ideal", Plant::IDEAL),
        ("slip", Plant::of(0, None, true)),
        ("a period late", Plant::of(1, None, false)),
        ("a period late + slip", Plant::of(1, None, true)),
        ("lag of a period", Plant::of(0, Some(period), false)),
        ("lag of a period + slip", Plant::of(0, Some(period), true)),
    ]
}

/// The ground moves 0.97 of what the wheels drive it along and across, and turns
/// 0.95 of what they turn it.
const SLIP: (f64, f64, f64) = (0.97, 0.97, 0.95);

/// `value` scaled by `scale` for the table, marked against `limit` (unscaled)
/// and how the drive ended.
fn cell(value: f64, limit: f64, scale: f64, end: End) -> String {
    let mark = match end {
        End::Done if value <= limit => "ok".to_owned(),
        End::Done => "OVER".to_owned(),
        other => format!("{other:?}"),
    };
    format!("{:.2} {mark}", value * scale)
}

/// The precise legs and lines the follower's own tests drive, driven through
/// `plant` every `dt` (s): rows in the order of [`FOLLOWER_ROWS`].
fn follower_cells(plant: Plant, dt: f64) -> Vec<String> {
    let deg = 1.0_f64.to_radians();
    let mut cells = Vec::new();

    let mut p = planner(KinematicsModel::Differential);
    p.set_waypoints(vec![Waypoint::new(1.0, 0.0).with_leg(dock(0.0))]);
    let run = drive_through(&mut p, (0.0, 0.02, 3.0 * deg), 60.0, plant, dt);
    let end = end_of(&p);
    let (x, y, theta) = run.trace.last().unwrap().1;
    cells.push(cell((x - 1.0).abs().max(y.abs()), 0.003, 1e3, end));
    let (x, y, _) = run.rest;
    cells.push(cell((x - 1.0).abs().max(y.abs()), 0.005, 1e3, end));
    cells.push(cell(theta.abs(), 0.5 * deg, 1.0 / deg, end));

    let mut p = planner(KinematicsModel::Differential);
    p.set_waypoints(vec![Waypoint::new(1.0, 0.0).with_leg(dock(0.0))]);
    let run = drive_through(&mut p, (0.0, 0.04, 0.0), 60.0, plant, dt);
    let end = end_of(&p);
    let swing = run
        .trace
        .iter()
        .map(|(_, (_, _, t), _)| t.abs())
        .fold(0.0, f64::max);
    cells.push(cell(
        swing,
        LegTuning::default().depart_rad * 1.1,
        1.0 / deg,
        end,
    ));
    let (x, y, _) = run.trace.last().unwrap().1;
    cells.push(cell((x - 1.0).abs().max(y.abs()), 0.003, 1e3, end));

    let mut p = planner(KinematicsModel::Differential);
    p.set_waypoints(vec![Waypoint::new(0.0, 0.0).with_leg(undock(0.0))]);
    let run = drive_through(&mut p, (1.0, 0.0, 0.2 * deg), 60.0, plant, dt);
    let end = end_of(&p);
    let (x, y, _) = run.trace.last().unwrap().1;
    cells.push(cell(x.abs().max(y.abs()), 0.003, 1e3, end));
    let (x, y, _) = run.rest;
    cells.push(cell(x.abs().max(y.abs()), 0.005, 1e3, end));

    let mut p = planner(KinematicsModel::Mecanum);
    p.set_waypoints(vec![Waypoint::new(1.0, 0.0).with_leg(dock(FRAC_PI_2))]);
    let run = drive_through(&mut p, (0.0, 0.01, FRAC_PI_2), 60.0, plant, dt);
    let end = end_of(&p);
    let (x, y, _) = run.trace.last().unwrap().1;
    cells.push(cell((x - 1.0).abs().max(y.abs()), 0.003, 1e3, end));
    let swing = run
        .trace
        .iter()
        .map(|(_, (_, _, t), _)| kinematics::delta_theta(*t, FRAC_PI_2).abs())
        .fold(0.0, f64::max);
    cells.push(cell(swing, 0.5 * deg, 1.0 / deg, end));
    let (x, y, _) = run.rest;
    cells.push(cell((x - 1.0).abs().max(y.abs()), 0.005, 1e3, end));

    cells.extend(line_and_bend_cells(plant, dt));
    cells
}

/// The rows of [`FOLLOWER_ROWS`] from the long leg on, driven through `plant`
/// every `dt`.
fn line_and_bend_cells(plant: Plant, dt: f64) -> Vec<String> {
    let deg = 1.0_f64.to_radians();
    let mut cells = Vec::new();

    let mut p = planner(KinematicsModel::Differential);
    let held = Leg {
        attitude: Attitude::Fixed { heading: 0.0 },
        turn_at_start: true,
        precise: false,
        speed_limit: None,
    };
    p.set_waypoints(vec![Waypoint::new(6.0, 0.0).with_leg(held)]);
    let run = drive_through(&mut p, (0.0, 0.3, 0.0), 60.0, plant, dt);
    let end = end_of(&p);
    let past = run
        .trace
        .iter()
        .map(|(_, (_, y, _), _)| -y)
        .fold(0.0, f64::max);
    cells.push(cell(past, 0.03, 1e3, end));
    let (_, y, _) = run.trace.last().unwrap().1;
    cells.push(cell(y.abs(), 0.005, 1e3, end));

    let mut p = curving(KinematicsModel::Differential);
    p.set_slow_down(1.2, dt);
    p.set_turn_rate(0.6);
    p.set_turn_speed(0.8);
    p.set_waypoints(vec![
        Waypoint::new(2.0, 0.0).with_leg(tangent(true)),
        bend(2.0, 0.0, 0.0, tangent(false)),
        Waypoint::new(4.0, 4.0).with_leg(tangent(false)),
    ]);
    let run = drive_through(&mut p, (0.0, 0.0, 0.0), 30.0, plant, dt);
    let off = run
        .trace
        .iter()
        .filter(|(leg, pose, _)| *leg == 1 && pose.0 >= 2.0 && pose.1 <= 2.0)
        .map(|(_, pose, _)| ((pose.0 - 2.0).hypot(pose.1 - 2.0) - 2.0).abs())
        .fold(0.0, f64::max);
    cells.push(cell(off, 0.02, 1e3, end_of(&p)));

    let mut p = curving(KinematicsModel::Mecanum);
    p.set_slow_down(1.2, dt);
    let fixed = Leg {
        attitude: Attitude::Fixed { heading: 0.0 },
        turn_at_start: false,
        ..Leg::FREE
    };
    p.set_waypoints(vec![bend(0.0, 0.0, 0.0, fixed)]);
    let run = drive_through(&mut p, (0.0, 0.0, 0.0), 30.0, plant, dt);
    let end = end_of(&p);
    let off = run
        .trace
        .iter()
        .map(|(_, pose, _)| (pose.0.hypot(pose.1 - 2.0) - 2.0).abs())
        .fold(0.0, f64::max);
    cells.push(cell(off, 0.02, 1e3, end));
    let turned = run
        .trace
        .iter()
        .map(|(_, pose, _)| pose.2.abs())
        .fold(0.0, f64::max);
    cells.push(cell(turned, 0.02, 1.0 / deg, end));
    cells
}

const FOLLOWER_ROWS: [(&str, &str); 15] = [
    ("dock, differential: end at completion", "<= 3 mm"),
    ("dock, differential: at rest", "<= 5 mm"),
    ("dock, differential: heading at completion", "<= 0.5 deg"),
    ("dock closing on its line: heading swing", "<= 5.5 deg"),
    ("dock closing on its line: end at completion", "<= 3 mm"),
    ("undock backward: end at completion", "<= 3 mm"),
    ("undock backward: at rest", "<= 5 mm"),
    ("mecanum side dock: end at completion", "<= 3 mm"),
    ("mecanum side dock: heading swing", "<= 0.5 deg"),
    ("mecanum side dock: at rest", "<= 5 mm"),
    ("long leg: swung past its line", "<= 30 mm"),
    ("long leg: off its line at the end", "<= 5 mm"),
    ("bend r 2, differential follower: off the bend", "<= 20 mm"),
    ("bend r 2, mecanum follower: off the bend", "<= 20 mm"),
    ("bend r 2, mecanum follower: heading", "<= 1.15 deg"),
];

/// Measures the numbers the follower's own tests hold it to at each of
/// [`PERIODS`] under each of [`plants`] and prints them as a table, one row a
/// number on a plant, one column a period: whether a number holds on a drive
/// that is late, lags or slips, and how that changes with the control period.
/// The follower drives each command straight into the plant, without the
/// runtime's shaper. Run with
/// `cargo test -p probe-robot --release plant_table -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement printed as a table, not a check"]
fn plant_table() {
    let columns: Vec<Vec<Vec<String>>> = PERIODS
        .iter()
        .map(|&ms| {
            let dt = f64::from(ms) / 1000.0;
            plants(dt)
                .iter()
                .map(|(_, plant)| follower_cells(*plant, dt))
                .collect()
        })
        .collect();
    let periods: Vec<_> = PERIODS.iter().map(|ms| format!("{ms} ms")).collect();
    println!("| number | held to | plant | {} |", periods.join(" | "));
    println!("|---|---|---|{}", "---|".repeat(periods.len()));
    for (row, (label, limit)) in FOLLOWER_ROWS.iter().enumerate() {
        for (at, (name, _)) in plants(0.0).iter().enumerate() {
            let cells: Vec<_> = columns.iter().map(|p| p[at][row].as_str()).collect();
            println!("| {label} | {limit} | {name} | {} |", cells.join(" | "));
        }
    }
}

/// A straight line of three waypoints that join smoothly, 5 m apart, slowed down
/// for at 0.5 m/s²: nothing on it makes the robot stop short of its end.
fn line_of_three() -> PathFollower {
    let mut p = planner(KinematicsModel::Differential);
    p.set_slow_down(0.5, 0.01);
    p.set_waypoints(vec![
        Waypoint::new(5.0, 0.0),
        Waypoint::new(10.0, 0.0),
        Waypoint::new(15.0, 0.0),
    ]);
    p
}

/// Released up to a waypoint the legs drive through, the robot slows to stand on
/// it, does not go on past it, and does not take the path for done. Released
/// further, it drives the rest to the path's end.
#[test]
fn a_released_path_stands_on_its_last_released_waypoint() {
    let mut p = line_of_three();
    p.set_released(Some(2));
    let held = drive_through(&mut p, (0.0, 0.0, 0.0), 40.0, Plant::IDEAL, 0.01);
    let farthest = held
        .trace
        .iter()
        .map(|(_, pose, _)| pose.0)
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(
        (held.rest.0 - 10.0).abs() <= p.arrival_threshold,
        "stands on the second waypoint: {:?}",
        held.rest
    );
    assert!(farthest <= 10.0 + 1e-6, "never past it: {farthest}");
    assert!(p.waits() && !p.is_complete(), "the rest is still to drive");
    assert_eq!(p.leg_index(), 2, "the leg past it is the next");
    assert!(
        p.compute_velocity(held.rest.0, held.rest.1, held.rest.2)
            .is_stopped()
    );

    p.release_to(3);
    assert!(!p.waits());
    let on = drive(&mut p, held.rest, 40.0);
    assert!(p.is_complete(), "driven to the end");
    assert!(
        (last(&on).0 - 15.0).abs() <= p.arrival_threshold,
        "{:?}",
        last(&on)
    );
}

/// Released further before it reaches the end of what it held, the robot drives on
/// through that waypoint without slowing for it.
#[test]
fn a_release_ahead_of_the_stop_drives_on_without_stopping() {
    let mut p = line_of_three();
    p.set_released(Some(2));
    let mut pose = (0.0, 0.0, 0.0);
    let mut released = false;
    let mut slowest = f64::INFINITY;
    for _ in 0..4000 {
        p.advance_if_arrived(pose.0, pose.1, pose.2);
        if p.is_complete() {
            break;
        }
        if !released && pose.0 >= 6.0 {
            p.release_to(3);
            released = true;
        }
        let c = p.compute_velocity(pose.0, pose.1, pose.2);
        if (8.0..12.0).contains(&pose.0) {
            slowest = slowest.min(c.linear);
        }
        pose = moved(pose, c, 0.01);
    }
    assert!(p.is_complete(), "driven to the end: {pose:?}");
    assert!(
        slowest > 1.4,
        "no slowing at the waypoint released past: {slowest}"
    );
}

/// Released none of its path, the robot stays where it stands.
#[test]
fn a_path_released_none_of_holds_the_robot_where_it_stands() {
    let mut p = line_of_three();
    p.set_released(Some(0));
    assert!(p.waits());
    assert!(!p.advance_if_arrived(0.0, 0.0, 0.0));
    assert!(p.compute_velocity(0.0, 0.0, 0.0).is_stopped());
    assert_eq!(p.leg_index(), 0);
}

/// A release only grows, a path released whole stays so, and a new path is
/// released whole until told otherwise.
#[test]
fn a_release_only_grows() {
    let mut p = line_of_three();
    p.set_released(Some(2));
    p.release_to(1);
    assert_eq!(p.released(), Some(2));
    p.release_to(3);
    assert_eq!(p.released(), Some(3));

    p.set_released(None);
    p.release_to(1);
    assert_eq!(p.released(), None, "a whole path stays whole");

    p.set_released(Some(1));
    p.set_waypoints(vec![Waypoint::new(1.0, 0.0)]);
    assert_eq!(p.released(), None, "a new path starts whole");
}

/// How a robot at the start of the leg to `wp`, headed square to it, turns on
/// the spot and drives the leg, a tick every 10 ms. Its turn changes no faster
/// than `rate` rad/s², as a shaper's, and its speed no faster than 0.5 m/s²: a
/// synthetic drive, which no measurement stands behind. Returns how far off the
/// leg's heading, rad, and how fast still turning, rad/s, it set off, how far
/// from the leg's line it came after, m, and how far past the heading it
/// turned, rad.
fn turn_and_drive(wp: Waypoint, rate: f64) -> ((f64, f64), f64, f64) {
    const ACCEL: f64 = 0.5;
    let mut p = planner(KinematicsModel::Differential);
    p.set_turn_rate(rate);
    p.set_waypoints(vec![wp]);
    let dt = 0.01;
    let (mut x, mut y, mut theta) = (0.0_f64, 0.0_f64, FRAC_PI_2);
    let (mut turn, mut speed) = (0.0_f64, 0.0_f64);
    let (mut set_off, mut widest, mut past) = (None, 0.0_f64, 0.0_f64);
    for _ in 0..3_000 {
        p.set_turn_now(turn, set_off.is_none());
        p.advance_if_arrived(x, y, theta);
        if p.is_complete() {
            break;
        }
        let cmd = p.compute_velocity(x, y, theta);
        if cmd.linear > 0.0 && set_off.is_none() {
            set_off = Some((theta, turn));
        }
        turn += (cmd.angular - turn).clamp(-rate * dt, rate * dt);
        speed += (cmd.linear - speed).clamp(-ACCEL * dt, ACCEL * dt);
        theta += turn * dt;
        x += speed * theta.cos() * dt;
        y += speed * theta.sin() * dt;
        if set_off.is_some() {
            widest = widest.max(y.abs());
            past = past.max(-theta);
        }
    }
    assert!(p.is_complete(), "{:?}", p.fault());
    (set_off.expect("sets off"), widest, past)
}

/// Turning on the spot onto a leg that holds its line's heading, the robot sets
/// off once what is left of its turn winds down inside the departure angle,
/// well short of the alignment a precise leg asks, and closes the rest on the
/// way: it holds the line closer, and turns less past the heading, than a robot
/// steering at the leg's end without a rule. Onto a precise leg it sets off only
/// once aligned. See ADR-107.
#[test]
fn a_turn_onto_a_leg_that_is_not_precise_sets_off_inside_the_departure_angle() {
    const RATE: f64 = 0.6;
    let tuning = LegTuning::default();
    let end = Waypoint::new(3.0, 0.0);
    let (_, free_widest, free_past) = turn_and_drive(end.clone(), RATE);
    for (precise, within) in [(false, tuning.depart_rad), (true, tuning.align_rad)] {
        let case = format!("precise {precise}");
        let ((theta, turn), widest, past) = turn_and_drive(
            end.clone().with_leg(Leg {
                precise,
                ..tangent(true)
            }),
            RATE,
        );
        let wound = theta.abs() + turn * turn / (2.0 * RATE);
        assert!(wound <= within + 1e-9, "{case}: sets off {wound} rad off");
        if !precise {
            assert!(
                theta.abs() > 2.0 * tuning.align_rad,
                "{case}: sets off only {theta} rad off"
            );
        }
        assert!(widest < 0.01, "{case}: {widest} m off the line");
        assert!(
            widest <= free_widest,
            "{case}: {widest} m off, {free_widest} m without a rule"
        );
        assert!(
            past <= free_past,
            "{case}: turns {past} rad past, {free_past} rad without a rule"
        );
    }
}

/// A robot that stood a hair farther from a node's centre than it stops within,
/// sent on from that node along a straight leg it already heads along, sets off
/// along the leg's line: the millimetres between it and the centre are no heading
/// to turn to. Turning to face the centre first, it would set off as far off the
/// line as the departure angle lets and swing wide of it. See ADR-107.
#[test]
fn a_robot_standing_a_hair_off_a_nodes_centre_sets_off_along_the_line() {
    const RATE: f64 = 0.6;
    const ACCEL: f64 = 0.5;
    const DT: f64 = 0.01;
    let tuning = LegTuning::default();
    let mut p = planner(KinematicsModel::Differential);
    p.set_turn_rate(RATE);
    p.set_waypoints(vec![
        Waypoint::new(0.0, 0.0).with_leg(tangent(true)),
        Waypoint::new(3.5, 0.0).with_leg(tangent(true)),
    ]);
    let (mut x, mut y, mut theta) = (
        -1.02 * tuning.node_stop_m,
        -0.2 * tuning.node_stop_m,
        0.0_f64,
    );
    let (mut turn, mut speed, mut moved) = (0.0_f64, 0.0_f64, false);
    let (mut turned, mut widest) = (0.0_f64, 0.0_f64);
    for _ in 0..2_000 {
        p.set_turn_now(turn, !moved);
        p.advance_if_arrived(x, y, theta);
        if p.is_complete() {
            break;
        }
        let cmd = p.compute_velocity(x, y, theta);
        moved |= cmd.linear > 0.0;
        turn += (cmd.angular - turn).clamp(-RATE * DT, RATE * DT);
        speed += (cmd.linear - speed).clamp(-ACCEL * DT, ACCEL * DT);
        theta += turn * DT;
        x += speed * theta.cos() * DT;
        y += speed * theta.sin() * DT;
        if !moved {
            turned = turned.max(theta.abs());
        }
        widest = widest.max(y.abs());
    }
    assert!(p.is_complete(), "{:?}", p.fault());
    assert!(turned < tuning.align_rad, "turns {turned} rad on the spot");
    assert!(widest < 0.005, "{widest} m off the line");

    // The end of a precise leg is reached only within its stop distance, however
    // the robot heads.
    let mut p = planner(KinematicsModel::Differential);
    p.set_waypoints(vec![
        Waypoint::new(0.0, 0.0).with_leg(Leg {
            precise: true,
            ..tangent(true)
        }),
        Waypoint::new(3.5, 0.0).with_leg(tangent(true)),
    ]);
    p.advance_if_arrived(-1.02 * tuning.node_stop_m, 0.0, 0.0);
    assert_eq!(p.leg_index(), 0, "a precise leg is driven to its end");
}

/// Where two legs join bent inside the departure angle, the robot drives
/// through onto a leg that may turn at its start as onto one that may not, as it
/// would set off from there without turning anyway. A precise leg after the
/// join, or a bend wider than the angle, stands it at the node's centre to turn.
/// See ADR-107.
#[test]
fn a_join_bent_inside_the_departure_angle_is_driven_through() {
    let leg_after = |degrees: f64, precise: bool| {
        let mut p = planner(KinematicsModel::Differential);
        let (sin, cos) = degrees.to_radians().sin_cos();
        p.set_waypoints(vec![
            Waypoint::new(2.0, 0.0)
                .with_leg(tangent(true))
                .with_arrival(0.2),
            Waypoint::new(2.0f64.mul_add(cos, 2.0), 2.0 * sin).with_leg(Leg {
                precise,
                ..tangent(true)
            }),
        ]);
        p.advance_if_arrived(0.0, 0.0, 0.0);
        // Inside the node's arrival distance, short of its centre.
        p.advance_if_arrived(1.9, 0.0, 0.0);
        p.leg_index()
    };
    assert_eq!(leg_after(3.0, false), 1, "driven through");
    assert_eq!(
        leg_after(3.0, true),
        0,
        "stands to align onto a precise leg"
    );
    assert_eq!(leg_after(10.0, false), 0, "stands to turn");
}
