use std::f64::consts::FRAC_PI_2;

use super::*;

fn path(points: &[(f64, f64)]) -> Vec<Waypoint> {
    points.iter().map(|&(x, y)| Waypoint::new(x, y)).collect()
}

/// A square corner between long legs is rounded off at the wider radius with a
/// transition into it: the leg in ends short of the node, a curve turns onto
/// the leg out, and each waypoint names the node it stands for.
#[test]
fn a_square_corner_is_rounded_off_at_the_wider_radius() {
    let rounded = round_corners(&path(&[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0)]), 1.0).unwrap();
    assert_eq!(rounded.origin, [0, 1, 2, 2]);
    let [_, start, end, last] = rounded.waypoints.as_slice() else {
        panic!("{:?}", rounded.waypoints);
    };
    assert!(start.curve.is_none());
    assert!(start.y.abs() < 1e-9 && start.x < 4.0 - 1.25, "{start:?}");
    let curve = end.curve.as_ref().expect("the rounding");
    assert!((end.x - 4.0).abs() < 1e-9, "{end:?}");
    assert!(
        (4.0 - start.x - end.y).abs() < 1e-9,
        "the same setback either side"
    );
    assert!(curve.start_heading().abs() < 1e-9);
    assert!((curve.end_heading() - FRAC_PI_2).abs() < 1e-9);
    assert!(
        curve.tightest() <= TURN_HEADROOM + 1e-6,
        "no tighter than 1 / 1.25"
    );
    assert!(!end.leg.turn_at_start);
    assert!(last.curve.is_none() && (last.x, last.y) == (4.0, 4.0));
}

/// A corner at a path's first waypoint is rounded off where the waypoint names
/// where its leg starts, as for a robot standing on the link to it, the start
/// kept on the leg in; without one it is left to the follower.
#[test]
fn a_corner_at_the_first_waypoint_is_rounded_off_when_its_leg_starts_at_a_known_point() {
    let mut joined = path(&[(4.0, 0.0), (4.0, 4.0)]);
    joined[0] = joined[0].clone().with_from(1.0, 0.0);
    let rounded = round_corners(&joined, 1.0).unwrap();
    assert_eq!(rounded.origin, [0, 1, 1]);
    let [start, end, _] = rounded.waypoints.as_slice() else {
        panic!("{:?}", rounded.waypoints);
    };
    assert_eq!(
        start.from,
        Some((1.0, 0.0)),
        "the leg in starts where it did"
    );
    assert!(start.y.abs() < 1e-9 && start.x < 4.0, "{start:?}");
    assert!(end.curve.is_some(), "the rounding");

    let unjoined = round_corners(&path(&[(4.0, 0.0), (4.0, 4.0)]), 1.0).unwrap();
    assert_eq!(unjoined.origin, [0, 1], "left to the follower");
}

/// Where the legs leave no room for the wider radius, the corner is rounded at
/// the robot's own as an exact arc; where they leave none for that, it is
/// refused.
#[test]
fn a_corner_is_rounded_as_wide_as_its_legs_allow_or_refused() {
    let rounded = round_corners(&path(&[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0)]), 1.0).unwrap();
    let curve = rounded.waypoints[2].curve.as_ref().expect("the rounding");
    assert!(
        (curve.tightest() - 1.0).abs() < 1e-6,
        "{}",
        curve.tightest()
    );
    assert!(rounded.waypoints[1].x.abs() < 1e-9, "the whole leg in");

    assert_eq!(
        round_corners(&path(&[(0.0, 0.0), (0.5, 0.0), (0.5, 0.5)]), 1.0).unwrap_err(),
        CornerRefusal::TooTight(1)
    );
    assert_eq!(
        round_corners(&path(&[(0.0, 0.0), (2.0, 0.0), (0.0, 0.0)]), 1.0).unwrap_err(),
        CornerRefusal::TooTight(1),
        "a turn back on itself"
    );
}

/// Two corners on one leg share it: each takes its setback from its own end.
#[test]
fn corners_either_end_of_a_leg_share_it() {
    let points = [(0.0, 0.0), (3.0, 0.0), (3.0, 2.2), (6.0, 2.2)];
    let rounded = round_corners(&path(&points), 1.0).unwrap();
    assert_eq!(rounded.origin, [0, 1, 2, 2, 3, 3]);
    assert_eq!(
        round_corners(
            &path(&[(0.0, 0.0), (3.0, 0.0), (3.0, 1.5), (6.0, 1.5)]),
            1.0
        )
        .unwrap_err(),
        CornerRefusal::TooTight(1),
        "1.5 m holds one corner's metre, not two"
    );
}

/// A path that goes straight on, a corner at its first waypoint, and a precise
/// leg are left as they are.
#[test]
fn what_is_not_a_corner_between_free_straight_legs_is_left_alone() {
    let straight = path(&[(0.0, 0.0), (2.0, 0.0), (4.0, 0.0)]);
    let rounded = round_corners(&straight, 1.0).unwrap();
    assert_eq!(rounded.origin, [0, 1, 2]);
    assert!(rounded.waypoints.iter().all(|w| w.curve.is_none()));

    let mut docking = path(&[(0.0, 0.0), (2.0, 0.0), (2.0, 2.0)]);
    docking[2].leg.precise = true;
    let rounded = round_corners(&docking, 1.0).unwrap();
    assert_eq!(rounded.origin, [0, 1, 2], "into a dock along its line");
}

/// A curve tighter than the robot turns is refused, however it is drawn.
#[test]
fn a_curve_tighter_than_the_robot_turns_is_refused() {
    let arc = Nurbs::arc([0.0, 0.0], 0.0, [0.5, 0.5]).unwrap();
    let mut tight = path(&[(0.0, 0.0), (0.5, 0.5)]);
    tight[1] = tight[1].clone().with_curve(LegCurve::new(arc).unwrap());
    assert_eq!(
        round_corners(&tight, 1.0).unwrap_err(),
        CornerRefusal::CurveTooTight(1)
    );
    assert!(round_corners(&tight, 0.5).is_ok(), "one it turns round");
}
