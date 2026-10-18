#![allow(
    clippy::float_cmp,
    reason = "end points and weights are copied into the curve, not computed, so they compare exactly"
)]

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

use super::*;

const TOL: f64 = 1e-9;

fn on_circle(p: [f64; 2], center: [f64; 2], radius: f64) -> f64 {
    ((p[0] - center[0]).hypot(p[1] - center[1]) - radius).abs()
}

fn params(curve: &Nurbs, n: usize) -> impl Iterator<Item = f64> + '_ {
    let (u0, u1) = curve.domain();
    (0..=n).map(move |i| u0 + (u1 - u0) * small(i) / small(n))
}

#[test]
fn a_line_is_straight() {
    let line = Nurbs::line([0.0, 0.0], [3.0, 4.0]);
    assert_eq!(line.validate(), Ok(()));
    assert!((line.length() - 5.0).abs() < TOL);
    assert!((line.start_heading() - 4.0_f64.atan2(3.0)).abs() < TOL);
    assert!((line.end_heading() - line.start_heading()).abs() < TOL);
    assert!(line.at(0.5).curvature.abs() < TOL);
    assert!(line.min_radius().is_infinite());
}

/// A quarter turn left of radius 2 from the origin, heading +x: centre (0, 2).
#[test]
fn an_arc_is_exact() {
    let arc = Nurbs::arc([0.0, 0.0], 0.0, [2.0, 2.0]).expect("an arc");
    assert_eq!(arc.validate(), Ok(()));
    assert_eq!(arc.degree, 2);
    for u in params(&arc, 40) {
        let p = arc.at(u);
        assert!(on_circle([p.x, p.y], [0.0, 2.0], 2.0) < TOL, "u = {u}");
        assert!((p.curvature - 0.5).abs() < 1e-6, "u = {u}: {}", p.curvature);
    }
    assert!((arc.length() - PI).abs() < 1e-6, "{}", arc.length());
    assert!(arc.start_heading().abs() < TOL);
    assert!((arc.end_heading() - FRAC_PI_2).abs() < TOL);
    assert!((arc.min_radius() - 2.0).abs() < 1e-6);
}

#[test]
fn a_long_arc_is_split_into_quarter_turns() {
    // Three quarters of a turn left round (0, 2).
    let arc = Nurbs::arc([0.0, 0.0], 0.0, [-2.0, 2.0]).expect("an arc");
    assert_eq!(arc.validate(), Ok(()));
    assert_eq!(arc.control_points.len(), 7, "three pieces");
    assert!((arc.length() - 3.0 * PI).abs() < 1e-6);
    for u in params(&arc, 60) {
        assert!(on_circle(arc.point(u), [0.0, 2.0], 2.0) < TOL, "u = {u}");
    }
    // Round to (-2, 2) counter-clockwise, travel points down there.
    assert!((arc.end_heading() + FRAC_PI_2).abs() < TOL);
}

#[test]
fn an_arc_to_the_right_bends_negative() {
    let arc = Nurbs::arc([0.0, 0.0], 0.0, [2.0, -2.0]).expect("an arc");
    assert!((arc.at(0.5).curvature + 0.5).abs() < 1e-6);
    assert!((arc.end_heading() + FRAC_PI_2).abs() < TOL);
}

#[test]
fn an_arc_needs_an_end_off_its_heading() {
    let ahead = Nurbs::arc([0.0, 0.0], 0.0, [5.0, 0.0]).expect("a line");
    assert_eq!(ahead.degree, 1);
    assert!(Nurbs::arc([0.0, 0.0], 0.0, [-5.0, 0.0]).is_none(), "behind");
    assert!(
        Nurbs::arc([1.0, 1.0], 0.0, [1.0, 1.0]).is_none(),
        "on the start"
    );
}

#[test]
fn a_reversed_curve_is_the_same_road_the_other_way() {
    let arc = Nurbs::arc([0.0, 0.0], 0.0, [2.0, 2.0]).expect("an arc");
    let back = arc.reversed();
    assert_eq!(back.validate(), Ok(()));
    assert_eq!(back.start(), arc.end());
    assert_eq!(back.end(), arc.start());
    assert!((back.length() - arc.length()).abs() < 1e-9);
    let turned = crate::normalize_angle(back.start_heading() - (arc.end_heading() + PI));
    assert!(turned.abs() < TOL);
    assert!((back.at(0.5).curvature + 0.5).abs() < 1e-6, "turns right");
}

/// A lane change from y = 0 to y = 3 over 10 m, both lanes heading +x.
#[test]
fn a_blend_leaves_and_arrives_straight() {
    let s = Nurbs::blend([0.0, 0.0], 0.0, [10.0, 3.0], 0.0, 2.0, 2.0);
    assert_eq!(s.validate(), Ok(()));
    let (u0, u1) = s.domain();
    assert_eq!(s.start(), [0.0, 0.0]);
    assert_eq!(s.end(), [10.0, 3.0]);
    assert!(s.start_heading().abs() < TOL);
    assert!(s.end_heading().abs() < TOL);
    assert!(
        s.at(u0).curvature.abs() < TOL,
        "no jump from the lane before"
    );
    assert!(s.at(u1).curvature.abs() < TOL, "nor into the lane after");
    assert!(s.min_radius().is_finite());
    assert!(s.length() > 10.0_f64.hypot(3.0));
    assert!(!s.crosses_itself(DEFAULT_POLYLINE_TOLERANCE_M));
}

/// Rounding a right-angle corner at (10, 0) from +x to +y, 3 m each side.
#[test]
fn a_blend_rounds_a_corner() {
    let corner = Nurbs::blend([7.0, 0.0], 0.0, [10.0, 3.0], FRAC_PI_2, 1.0, 1.0);
    assert_eq!(corner.validate(), Ok(()));
    assert!((corner.end_heading() - FRAC_PI_2).abs() < TOL);
    let mid = corner.at(0.5);
    assert!(mid.curvature > 0.0, "turns left");
    assert!(mid.x < 10.0 && mid.y < 3.0, "cuts inside the corner");
}

#[test]
fn a_polyline_keeps_to_its_tolerance() {
    let arc = Nurbs::arc([0.0, 0.0], 0.0, [2.0, 2.0]).expect("an arc");
    for tolerance in [0.05, 0.005, 0.0005] {
        let line = arc.polyline(tolerance);
        assert_eq!(line.first().map(|s| [s.x, s.y]), Some(arc.start()));
        assert_eq!(line.last().map(|s| [s.x, s.y]), Some(arc.end()));
        for pair in line.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let mid = [f64::midpoint(a.x, b.x), f64::midpoint(a.y, b.y)];
            // A chord of a circle sags most at its middle.
            assert!(on_circle(mid, [0.0, 2.0], 2.0) <= tolerance, "{tolerance}");
            assert!(b.s > a.s);
        }
        let last = line.last().map_or(0.0, |s| s.s);
        assert!((last - arc.length()).abs() < 1e-9);
    }
    let finer = arc.polyline(0.0005).len();
    assert!(finer > arc.polyline(0.05).len());
}

#[test]
fn a_projection_finds_the_nearest_point_and_its_side() {
    let arc = Nurbs::arc([0.0, 0.0], 0.0, [2.0, 2.0]).expect("an arc");
    // Half a metre inside the arc, an eighth of a turn along it.
    let inside = [1.5 * FRAC_PI_4.cos(), 2.0 - 1.5 * FRAC_PI_4.sin()];
    let p = arc.project(inside[0], inside[1]);
    assert!(
        (p.offset - 0.5).abs() < 1e-6,
        "left of travel: {}",
        p.offset
    );
    assert!((p.s - FRAC_PI_2).abs() < 1e-6, "{}", p.s);
    assert!(on_circle([p.x, p.y], [0.0, 2.0], 2.0) < 1e-9);
    assert!((p.heading - FRAC_PI_4).abs() < 1e-6);

    let outside = [2.5 * FRAC_PI_4.cos(), 2.0 - 2.5 * FRAC_PI_4.sin()];
    assert!((arc.project(outside[0], outside[1]).offset + 0.5).abs() < 1e-6);

    let past_the_end = arc.project(5.0, 5.0);
    assert!(
        (past_the_end.s - arc.length()).abs() < 1e-6,
        "clamped to the end"
    );
}

#[test]
fn a_looping_curve_crosses_itself() {
    let looped = Nurbs {
        degree: 3,
        knot_vector: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
        control_points: vec![
            ControlPoint::new(0.0, 0.0),
            ControlPoint::new(4.0, 3.0),
            ControlPoint::new(-1.0, 3.0),
            ControlPoint::new(3.0, 0.0),
        ],
    };
    assert_eq!(looped.validate(), Ok(()));
    assert!(looped.crosses_itself(DEFAULT_POLYLINE_TOLERANCE_M));
    let arc = Nurbs::arc([0.0, 0.0], 0.0, [-2.0, 2.0]).expect("an arc");
    assert!(!arc.crosses_itself(DEFAULT_POLYLINE_TOLERANCE_M));
}

#[test]
fn validation_names_what_is_wrong() {
    let good = Nurbs::blend([0.0, 0.0], 0.0, [10.0, 3.0], 0.0, 2.0, 2.0);
    let with = |edit: &dyn Fn(&mut Nurbs)| {
        let mut c = good.clone();
        edit(&mut c);
        c.validate()
    };
    assert_eq!(with(&|c| c.degree = 0), Err(NurbsError::Degree(0)));
    assert_eq!(with(&|c| c.degree = 4), Err(NurbsError::Degree(4)));
    assert_eq!(
        with(&|c| {
            c.control_points = vec![ControlPoint::new(0.0, 0.0); MAX_CONTROL_POINTS + 1];
        }),
        Err(NurbsError::ControlPointCount(MAX_CONTROL_POINTS + 1))
    );
    assert_eq!(
        with(&|c| {
            c.knot_vector.pop();
        }),
        Err(NurbsError::KnotCount {
            expected: 10,
            found: 9
        })
    );
    assert_eq!(
        with(&|c| c.control_points[2].x = f64::NAN),
        Err(NurbsError::NotFinite)
    );
    assert_eq!(
        with(&|c| c.control_points[2].weight = 0.0),
        Err(NurbsError::Weight)
    );
    assert_eq!(
        with(&|c| c.knot_vector[5] = 0.1),
        Err(NurbsError::KnotsDecrease)
    );
    assert_eq!(
        with(&|c| c.knot_vector[0] = -1.0),
        Err(NurbsError::NotClamped)
    );
    assert_eq!(
        with(&|c| c.knot_vector = vec![1.0; 10]),
        Err(NurbsError::EmptyDomain)
    );
    assert_eq!(
        with(&|c| c.knot_vector = vec![0.0, 0.0, 0.0, 0.0, 0.5, 0.5, 0.5, 1.0, 1.0, 1.0]),
        Err(NurbsError::NotClamped)
    );
    let mut repeated = Nurbs::arc([0.0, 0.0], 0.0, [-2.0, 2.0]).expect("an arc");
    repeated.knot_vector = vec![0.0, 0.0, 0.0, 0.5, 0.5, 0.5, 0.5, 1.0, 1.0, 1.0];
    assert_eq!(repeated.validate(), Err(NurbsError::KnotTooRepeated));
}

#[test]
fn the_wire_names_follow_the_trajectory_and_weight_defaults_to_one() {
    let wire = serde_json::json!({
        "degree": 1,
        "knot_vector": [0.0, 0.0, 1.0, 1.0],
        "control_points": [{"x": 0.0, "y": 0.0}, {"x": 1.0, "y": 0.0, "weight": 2.0}],
    });
    let curve: Nurbs = serde_json::from_value(wire).expect("a curve");
    assert_eq!(curve.control_points[0].weight, 1.0);
    assert_eq!(curve.control_points[1].weight, 2.0);
    let back = serde_json::to_value(&curve).expect("serialised");
    assert!(back.get("knot_vector").is_some());
    assert!(back.get("control_points").is_some());
}
