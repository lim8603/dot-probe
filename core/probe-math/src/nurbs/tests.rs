#![allow(
    clippy::float_cmp,
    reason = "end points and weights are copied into the curve, not computed, so they compare exactly"
)]

use crate::float;
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

use super::*;

const TOL: f64 = 1e-9;

fn on_circle(p: [f64; 2], center: [f64; 2], radius: f64) -> f64 {
    (float::hypot(p[0] - center[0], p[1] - center[1]) - radius).abs()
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
    assert!((line.start_heading() - float::atan2(4.0_f64, 3.0)).abs() < TOL);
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
    assert!(s.length() > float::hypot(10.0_f64, 3.0));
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
    let inside = [
        1.5 * float::cos(FRAC_PI_4),
        2.0 - 1.5 * float::sin(FRAC_PI_4),
    ];
    let p = arc.project(inside[0], inside[1]);
    assert!(
        (p.offset - 0.5).abs() < 1e-6,
        "left of travel: {}",
        p.offset
    );
    assert!((p.s - FRAC_PI_2).abs() < 1e-6, "{}", p.s);
    assert!(on_circle([p.x, p.y], [0.0, 2.0], 2.0) < 1e-9);
    assert!((p.heading - FRAC_PI_4).abs() < 1e-6);

    let outside = [
        2.5 * float::cos(FRAC_PI_4),
        2.0 - 2.5 * float::sin(FRAC_PI_4),
    ];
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

/// Knots that are each finite may still span a range `f64` cannot measure, or
/// lie so close that the span between them is a repeated knot in all but name.
#[test]
fn knots_too_far_apart_or_too_close_are_refused() {
    let good = Nurbs::blend([0.0, 0.0], 0.0, [10.0, 3.0], 0.0, 2.0, 2.0);
    let with = |knots: Vec<f64>| {
        Nurbs {
            knot_vector: knots,
            ..good.clone()
        }
        .validate()
    };
    let (lo, hi) = (-1e308, 1e308);
    assert_eq!(
        with(vec![lo, lo, lo, lo, 0.0, 1.0, hi, hi, hi, hi]),
        Err(NurbsError::KnotSpacing),
        "a range past f64"
    );
    assert_eq!(
        with(good.knot_vector.iter().map(|k| k * 1e-310).collect()),
        Err(NurbsError::KnotSpacing),
        "a subnormal range"
    );
    assert_eq!(
        with(vec![
            0.0,
            0.0,
            0.0,
            0.0,
            0.5,
            0.5 + 1e-12,
            1.0,
            1.0,
            1.0,
            1.0
        ]),
        Err(NurbsError::KnotSpacing),
        "two knots a trillionth apart"
    );
    assert_eq!(
        with(vec![
            0.0,
            0.0,
            0.0,
            0.0,
            0.5,
            0.5 + 1e-6,
            1.0,
            1.0,
            1.0,
            1.0
        ]),
        Ok(()),
        "two knots a millionth apart"
    );
}

/// An end knot repeated past `degree + 1` passes the first and last
/// `degree + 1` knots' check, yet the curve then starts at another control
/// point than the first.
#[test]
fn an_end_knot_repeated_past_the_degree_is_refused() {
    let points = vec![
        ControlPoint::new(0.0, 0.0),
        ControlPoint::new(0.0, 1.0),
        ControlPoint::new(1.0, 1.0),
    ];
    let curve = |knot_vector: Vec<f64>| Nurbs {
        degree: 1,
        knot_vector,
        control_points: points.clone(),
    };
    assert_eq!(
        curve(vec![0.0, 0.0, 0.0, 1.0, 1.0]).validate(),
        Err(NurbsError::NotClamped)
    );
    assert_eq!(
        curve(vec![0.0, 0.0, 1.0, 1.0, 1.0]).validate(),
        Err(NurbsError::NotClamped)
    );
}

/// Every curve a link may have is driven from its first control point to its
/// last, which is what the save checks against the link's nodes.
#[test]
fn an_accepted_curve_starts_and_ends_on_its_end_points() {
    let curves = [
        Nurbs::line([0.0, 0.0], [3.0, 4.0]),
        Nurbs::arc([0.0, 0.0], 0.0, [2.0, 2.0]).expect("an arc"),
        Nurbs::arc([0.0, 0.0], 0.0, [-2.0, 2.0]).expect("an arc"),
        Nurbs::blend([0.0, 0.0], 0.0, [10.0, 3.0], 0.0, 2.0, 2.0),
    ];
    for curve in curves {
        assert_eq!(curve.validate(), Ok(()));
        let (u0, u1) = curve.domain();
        let (start, end) = (curve.point(u0), curve.point(u1));
        let (want_start, want_end) = (curve.start(), curve.end());
        assert!(float::hypot(start[0] - want_start[0], start[1] - want_start[1]) < TOL);
        assert!(float::hypot(end[0] - want_end[0], end[1] - want_end[1]) < TOL);
    }
}

/// An inner knot repeated `degree` times lets the curve turn a corner there.
/// A link is refused one: a corner is where a robot stops to turn, and that
/// is a node. Where the curve goes straight on through such a knot, as a long
/// arc does between its quarter turns, it is a link like any other.
#[test]
fn a_corner_inside_a_link_is_refused() {
    let points = |xy: &[(f64, f64)]| {
        xy.iter()
            .map(|&(x, y)| ControlPoint::new(x, y))
            .collect::<Vec<_>>()
    };
    let l_shape = Nurbs {
        degree: 1,
        knot_vector: vec![0.0, 0.0, 0.5, 1.0, 1.0],
        control_points: points(&[(0.0, 0.0), (2.0, 0.0), (2.0, 2.0)]),
    };
    assert_eq!(l_shape.validate(), Err(NurbsError::Corner));
    let back_on_itself = Nurbs {
        control_points: points(&[(0.0, 0.0), (2.0, 0.0), (1.0, 0.0)]),
        ..l_shape.clone()
    };
    assert_eq!(back_on_itself.validate(), Err(NurbsError::Corner));
    let straight_on = Nurbs {
        control_points: points(&[(0.0, 0.0), (1.0, 0.0), (2.0, 0.0)]),
        ..l_shape
    };
    assert_eq!(straight_on.validate(), Ok(()));

    let quadratic = Nurbs {
        degree: 2,
        knot_vector: vec![0.0, 0.0, 0.0, 0.5, 0.5, 1.0, 1.0, 1.0],
        control_points: points(&[(0.0, 0.0), (1.0, 0.0), (2.0, 0.0), (2.0, 1.0), (2.0, 2.0)]),
    };
    assert_eq!(quadratic.validate(), Err(NurbsError::Corner));
    let cubic = Nurbs {
        degree: 3,
        knot_vector: vec![0.0, 0.0, 0.0, 0.0, 0.5, 0.5, 0.5, 1.0, 1.0, 1.0, 1.0],
        control_points: points(&[
            (0.0, 0.0),
            (1.0, 0.0),
            (2.0, 0.0),
            (3.0, 0.0),
            (3.0, 1.0),
            (3.0, 2.0),
            (3.0, 3.0),
        ]),
    };
    assert_eq!(cubic.validate(), Err(NurbsError::Corner));

    let long_arc = Nurbs::arc([0.0, 0.0], 0.0, [-2.0, 2.0]).expect("an arc");
    assert_eq!(long_arc.validate(), Ok(()));
}

/// A curve can turn back on itself where its derivative falls to zero inside a
/// knot span, with no knot to mark the place: x = 3t², y = t³ comes in along
/// -x and leaves along +x at the origin. It does not cross itself, so only the
/// direction check sees it. A curve that only slows to a stop there and goes
/// on the same way, x = t³, is a straight link.
#[test]
fn a_cusp_inside_a_span_is_refused() {
    let single_span = |points: [(f64, f64); 4]| Nurbs {
        degree: 3,
        knot_vector: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
        control_points: points
            .iter()
            .map(|&(x, y)| ControlPoint::new(x, y))
            .collect(),
    };
    let cusp = single_span([(3.0, -1.0), (-1.0, 1.0), (-1.0, -1.0), (3.0, 1.0)]);
    assert!(!cusp.crosses_itself(DEFAULT_POLYLINE_TOLERANCE_M));
    assert_eq!(cusp.validate(), Err(NurbsError::Corner));
    let moved = cusp
        .with_ends([5.0, 5.0], [9.0, 2.0])
        .expect("distinct ends");
    assert_eq!(moved.validate(), Err(NurbsError::Corner));

    // Back 50 mm along its own chord and on again, closer to the chord than
    // any polyline tolerance: x = 100u³ − 45u² + 6u turns at u = 0.1 and 0.2.
    let along_the_chord =
        single_span([(0.0, 0.0), (2.0, -0.0002), (-11.0, 0.0006), (61.0, 0.0024)]);
    assert!(!along_the_chord.crosses_itself(DEFAULT_POLYLINE_TOLERANCE_M));
    assert_eq!(along_the_chord.validate(), Err(NurbsError::Corner));

    let pauses = single_span([(-1.0, 0.0), (1.0, 0.0), (-1.0, 0.0), (1.0, 0.0)]);
    assert!(pauses.at(0.5).curvature.abs() < TOL);
    assert_eq!(pauses.validate(), Ok(()));
}

/// Where the derivative vanishes the heading is the curve's own, the way it
/// leaves or arrives, not the direction of a zero vector: a straight line that
/// stops at an end or on its way reads its own heading there whichever way it
/// is drawn, also where the second derivative vanishes too, and on a rational
/// curve.
#[test]
fn a_curve_that_stops_reads_the_heading_it_goes_on_with() {
    // Parts of the way along each control point lies, and its weight.
    let stops: [&[(f64, f64)]; 6] = [
        &[(0.0, 1.0), (0.0, 1.0), (1.0, 1.0)],
        &[(0.0, 1.0), (1.0, 1.0), (1.0, 1.0)],
        &[(0.0, 1.0), (0.0, 3.0), (1.0, 1.0)],
        &[(0.0, 1.0), (0.0, 1.0), (0.0, 1.0), (1.0, 1.0)],
        &[(0.0, 1.0), (1.0, 1.0), (1.0, 1.0), (1.0, 1.0)],
        &[(0.0, 1.0), (1.0, 1.0), (0.0, 1.0), (1.0, 1.0)],
    ];
    for along in stops {
        let degree = along.len() - 1;
        for k in 0..8 {
            let heading = f64::from(k) * FRAC_PI_4;
            let (uy, ux) = float::sin_cos(heading);
            let line = Nurbs {
                degree,
                knot_vector: [vec![0.0; degree + 1], vec![1.0; degree + 1]].concat(),
                control_points: along
                    .iter()
                    .map(|&(t, w)| ControlPoint::weighted(5.0 + t * ux, -3.0 + t * uy, w))
                    .collect(),
            };
            assert_eq!(line.validate(), Ok(()), "{along:?} at {heading}");
            for u in [0.0, 0.5, 1.0] {
                let turned = crate::normalize_angle(line.at(u).heading - heading);
                assert!(
                    turned.abs() < TOL,
                    "{along:?} at {heading}, u = {u}: {turned}"
                );
            }
        }
    }
}

/// Curvature and length are the shape's, whatever range the knots happen to
/// span, out to ranges whose square overflows or underflows `f64`.
#[test]
fn curvature_does_not_depend_on_the_knot_range() {
    let original = Nurbs::arc([0.0, 0.0], 0.0, [2.0, 2.0]).expect("an arc");
    for scale in [1e-200, 1e-6, 1e6, 1e16, 1e200, 1e308] {
        let mut line = Nurbs::line([0.0, 0.0], [1.0, 0.0]);
        for knot in &mut line.knot_vector {
            *knot *= scale;
        }
        assert_eq!(line.validate(), Ok(()));
        let middle = line.at(0.5 * scale);
        assert!(
            middle.curvature.abs() < TOL,
            "line x{scale}: {}",
            middle.curvature
        );
        assert!((line.length() - 1.0).abs() < TOL, "line x{scale}");

        let mut scaled = original.clone();
        for knot in &mut scaled.knot_vector {
            *knot *= scale;
        }
        assert_eq!(scaled.validate(), Ok(()));
        let here = scaled.at(0.5 * scale);
        assert!(
            (here.curvature - 0.5).abs() < 1e-9,
            "x{scale}: {}",
            here.curvature
        );
        assert!((scaled.min_radius() - 2.0).abs() < 1e-6, "x{scale}");
        assert!(
            (scaled.length() - original.length()).abs() < TOL,
            "x{scale}"
        );
        let near = scaled.project(1.5, 0.5);
        let want = original.project(1.5, 0.5);
        assert!(
            float::hypot(near.x - want.x, near.y - want.y) < 1e-9,
            "x{scale}"
        );
    }
}

/// A curve whose node moves keeps its shape: a quarter arc of radius 2 whose
/// end node moves out to double the chord, turned a quarter, is a quarter arc
/// of radius 4 that still leaves its start along the turned heading.
#[test]
fn a_curve_follows_its_ends_as_one_shape() {
    let arc = Nurbs::arc([0.0, 0.0], 0.0, [2.0, 2.0]).expect("an arc");
    let moved = arc.with_ends([1.0, 1.0], [-3.0, 5.0]).expect("ends apart");
    assert_eq!(moved.validate(), Ok(()));
    assert_eq!(moved.start(), [1.0, 1.0]);
    assert_eq!(moved.end(), [-3.0, 5.0]);
    assert_eq!(moved.knot_vector, arc.knot_vector);
    for (a, b) in arc.control_points.iter().zip(&moved.control_points) {
        assert_eq!(a.weight, b.weight);
    }
    // Turned a quarter left and doubled: centre (1, 1) + 2 x (0, 2) turned = (-3, 1).
    for u in params(&moved, 40) {
        assert!(
            on_circle(moved.point(u), [-3.0, 1.0], 4.0) < 1e-9,
            "u = {u}"
        );
    }
    assert!((moved.start_heading() - FRAC_PI_2).abs() < TOL);
    assert!((moved.min_radius() - 4.0).abs() < 1e-6);

    let only_moved = arc.with_ends([5.0, 0.0], [7.0, 2.0]).expect("ends apart");
    for (a, b) in arc.control_points.iter().zip(&only_moved.control_points) {
        assert!((b.x - a.x - 5.0).abs() < TOL && (b.y - a.y).abs() < TOL);
    }
    assert_eq!(arc.with_ends([1.0, 1.0], [1.0, 1.0]), None);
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

/// A rounded corner leaves the incoming link where it is set back from the
/// corner and arrives on the outgoing one as far on, along both links'
/// headings, and bends no tighter than the radius asked for, turning either
/// way. With a transition it starts and ends straight; without one it is the
/// exact arc, a transition longer than the turn allows included.
#[test]
fn a_rounded_corner_keeps_to_its_links_and_its_radius() {
    let corner = [10.0, 5.0];
    let heading_in = 0.3;
    for degrees in [10.0_f64, 60.0, 90.0, 135.0, 178.0] {
        for side in [1.0_f64, -1.0] {
            let heading_out = float::mul_add(side, degrees.to_radians(), heading_in);
            let arc =
                Nurbs::rounded_corner(corner, heading_in, heading_out, 2.0, 0.0).expect("a corner");
            for transition in [0.0, 1.0, 50.0] {
                let label = format!("{degrees} deg, side {side}, transition {transition}");
                let rounded =
                    Nurbs::rounded_corner(corner, heading_in, heading_out, 2.0, transition)
                        .expect("a corner");
                let curve = &rounded.curve;
                let d = rounded.setback;
                assert_eq!(curve.validate(), Ok(()), "{label}");
                assert!(
                    !curve.crosses_itself(DEFAULT_POLYLINE_TOLERANCE_M),
                    "{label}"
                );
                assert!(
                    d >= arc.setback - TOL,
                    "{label}: a transition sets the curve back"
                );
                let (hs, hc) = float::sin_cos(heading_in);
                let (os, oc) = float::sin_cos(heading_out);
                let start = curve.start();
                let end = curve.end();
                assert!(
                    float::hypot(
                        start[0] - (corner[0] - d * hc),
                        start[1] - (corner[1] - d * hs)
                    ) < TOL,
                    "{label}"
                );
                assert!(
                    float::hypot(end[0] - (corner[0] + d * oc), end[1] - (corner[1] + d * os))
                        < TOL,
                    "{label}"
                );
                assert!(
                    crate::delta_theta(curve.start_heading(), heading_in).abs() < TOL,
                    "{label}"
                );
                assert!(
                    crate::delta_theta(curve.end_heading(), heading_out).abs() < TOL,
                    "{label}"
                );
                assert!(
                    (curve.min_radius() - 2.0).abs() < 1e-3,
                    "{label}: {}",
                    curve.min_radius()
                );
                let (u0, u1) = curve.domain();
                let end_bend = if transition > 0.0 { 0.0 } else { side * 0.5 };
                for u in [u0, u1] {
                    assert!((curve.at(u).curvature - end_bend).abs() < 1e-9, "{label}");
                }
            }
        }
    }
}

#[test]
fn a_corner_that_does_not_turn_is_not_rounded() {
    assert!(
        Nurbs::rounded_corner([0.0, 0.0], 0.0, 0.0, 2.0, 0.0).is_none(),
        "straight on"
    );
    assert!(
        Nurbs::rounded_corner([0.0, 0.0], 0.0, PI, 2.0, 0.0).is_none(),
        "back the way it came"
    );
    assert!(
        Nurbs::rounded_corner([0.0, 0.0], 0.0, FRAC_PI_2, 0.0, 0.0).is_none(),
        "no radius"
    );
}

/// A join between parallel lanes is an S: it leaves and arrives straight along
/// the lanes, bending one way and then the other.
#[test]
fn a_join_between_parallel_lanes_is_an_s_bend() {
    let s = Nurbs::joining([0.0, 0.0], 0.0, [8.0, 2.0], 0.0);
    assert_eq!(s.validate(), Ok(()));
    let (u0, u1) = s.domain();
    for u in [u0, u1] {
        let here = s.at(u);
        assert!(here.heading.abs() < TOL && here.curvature.abs() < TOL);
    }
    assert!(s.at(0.25).curvature > 0.0 && s.at(0.75).curvature < 0.0);
    assert!(s.min_radius().is_finite());
}

/// A bendable line is the straight link it replaces, until a control point moves.
#[test]
fn a_bendable_line_is_straight_until_bent() {
    let mut line = Nurbs::bendable_line([1.0, 2.0], [7.0, 10.0]);
    assert_eq!(line.validate(), Ok(()));
    assert_eq!(line.start(), [1.0, 2.0]);
    assert_eq!(line.end(), [7.0, 10.0]);
    assert!(line.min_radius().is_infinite());
    assert!((line.length() - 10.0).abs() < TOL);
    line.control_points[1].x += 2.0;
    assert_eq!(line.validate(), Ok(()));
    assert!(line.min_radius().is_finite());
}

/// A cusp is found wherever it falls, not only where a sample lands: cubics
/// whose derivative is `(u − r)·(p·u + q)` in each coordinate stop at `r` and
/// leave the way they came, for a thousand random `r`, `p` and `q`; with the
/// factor squared they stop and go on the same way, and are links.
#[test]
fn a_cusp_is_found_wherever_it_falls() {
    let mut seed: u64 = 0x5eed_cafe;
    let mut next = || {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        // The top 53 bits as a fraction in [0, 1).
        small(usize::try_from(seed >> 11).expect("53 bits fit")) / small(1 << 53)
    };
    // The cubic through 0 whose derivative is `slope` on each axis, as Bezier
    // control points: a power series turned into Bernstein form.
    let cubic = |slope: [[f64; 3]; 2]| {
        let coefficients = slope.map(|[c2, c1, c0]| [0.0, c0, c1 / 2.0, c2 / 3.0]);
        let point = |k: usize| {
            let [x, y] = coefficients.map(|[a0, a1, a2, a3]| match k {
                0 => a0,
                1 => a0 + a1 / 3.0,
                2 => a0 + 2.0 * a1 / 3.0 + a2 / 3.0,
                _ => a0 + a1 + a2 + a3,
            });
            ControlPoint::new(x, y)
        };
        Nurbs {
            degree: 3,
            knot_vector: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
            control_points: (0..4).map(point).collect(),
        }
    };
    for _ in 0..1000 {
        let r = float::mul_add(next(), 0.96, 0.02);
        let mut factor = || {
            let (p, q) = (
                float::mul_add(next(), 20.0, -10.0),
                float::mul_add(next(), 20.0, -10.0),
            );
            // (u − r)(p·u + q) = p·u² + (q − r·p)·u − r·q
            [p, float::mul_add(r, -p, q), -r * q]
        };
        let (fx, fy) = (factor(), factor());
        let curve = cubic([fx, fy]);
        let stops_there =
            |f: [f64; 3]| float::mul_add(f[0] * r, r, float::mul_add(f[1], r, f[2])).abs();
        // `p·r + q` = `f[1] + 2r·f[0]` clear of zero on some axis: the derivative
        // changes sign at `r` rather than stopping twice there.
        let past = |f: [f64; 3]| float::mul_add(2.0 * r, f[0], f[1]).abs();
        let leaves = past(fx) > 1e-3 || past(fy) > 1e-3;
        assert!(stops_there(fx) < 1e-9 && stops_there(fy) < 1e-9);
        if leaves {
            assert_eq!(curve.validate(), Err(NurbsError::Corner), "r = {r}");
        }
        // (u − r)² · (a, b): a stop with the heading kept.
        let (a, b) = (
            float::mul_add(next(), 20.0, -10.0),
            float::mul_add(next(), 20.0, -10.0),
        );
        let pause = cubic([[a, -2.0 * a * r, a * r * r], [b, -2.0 * b * r, b * r * r]]);
        assert_eq!(pause.validate(), Ok(()), "r = {r}");
        // A rational cubic of random points and weights has no cusp but by chance.
        let mut point = || {
            ControlPoint::weighted(
                float::mul_add(next(), 20.0, -10.0),
                float::mul_add(next(), 20.0, -10.0),
                float::mul_add(next(), 4.8, 0.2),
            )
        };
        let mut random = cubic([[1.0, 0.0, 0.0], [0.0, 0.0, 1.0]]);
        random.control_points = (0..4).map(|_| point()).collect();
        assert_ne!(random.validate(), Err(NurbsError::Corner), "{random:?}");
    }
}

/// A cubic whose derivative is `D(t) = (3h·(t − t0)² + e·h, −3h·(t − t0))`: a
/// hairpin that nearly stops at `t0` and turns there, its curvature peaking at
/// `3 / (e²·h)` over a stretch far narrower than any sampling step.
fn hairpin(t0: f64, e: f64, h: f64) -> Nurbs {
    // Bernstein coefficients of `a·t² + b·t + c`: c, c + b/2, a + b + c.
    let bernstein = |a: f64, b: f64, c: f64| [c, float::mul_add(b, 0.5, c), a + b + c];
    let dx = bernstein(
        3.0 * h,
        -6.0 * h * t0,
        float::mul_add(3.0 * h * t0, t0, e * h),
    );
    let dy = bernstein(0.0, -3.0 * h, 3.0 * h * t0);
    let mut points = vec![ControlPoint::new(0.0, 0.0)];
    for i in 0..3 {
        let last = points[i];
        points.push(ControlPoint::new(
            last.x + dx[i] / 3.0,
            last.y + dy[i] / 3.0,
        ));
    }
    Nurbs {
        degree: 3,
        knot_vector: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
        control_points: points,
    }
}

/// The tightest bend is found where it is, not where a sample lands: a
/// hairpin's curvature peak, however narrow, to a thousandth.
#[test]
fn the_tightest_bend_is_found_however_narrow() {
    for (t0, e, h) in [
        (0.37, 0.01, 0.3),
        (0.618, 0.01, 0.3),
        (0.4321, 0.01, 0.3),
        (0.4321, 0.0001, 3.0),
    ] {
        let curve = hairpin(t0, e, h);
        assert_eq!(curve.validate(), Ok(()), "t0 = {t0}, e = {e}");
        let peak = 3.0 / (e * e * h);
        let found = curve.max_curvature_between(0.0, 1.0);
        assert!(
            (found - peak).abs() <= peak * 1e-3,
            "t0 = {t0}, e = {e}, h = {h}: {found} against {peak}"
        );
        assert!((curve.min_radius() - 1.0 / found).abs() <= 1e-12 / found);
        // Away from the peak only the gentle part counts.
        let before = curve.max_curvature_between(0.0, t0 - 0.2);
        assert!(before < peak * 1e-3, "{before}");
    }
}

/// An arc's curvature is its radius's inverse wherever the stretch asked for.
#[test]
fn an_arcs_tightest_bend_is_its_radius_on_any_stretch() {
    let arc = Nurbs::arc([0.0, 0.0], 0.0, [2.0, 2.0]).expect("an arc");
    let (u0, u1) = arc.domain();
    for (a, b) in [
        (u0, u1),
        (u0, f64::midpoint(u0, u1)),
        (float::mul_add(0.3_f64, u1 - u0, u0), u1),
    ] {
        let found = arc.max_curvature_between(a, b);
        assert!((found - 0.5).abs() < 1e-6, "{a}..{b}: {found}");
    }
    let line = Nurbs::bendable_line([1.0, 2.0], [7.0, 10.0]);
    assert!(line.max_curvature_between(0.0, 1.0) < 1e-12);
    assert!(line.min_radius().is_infinite());
}

/// Two zeros of the derivative so close that their stretch looks like one
/// point beside the rest of the span still hide a turn back of 125 mm: a
/// stretch the curve may travel along is never taken for a point.
#[test]
fn a_turn_back_between_two_close_stops_is_refused() {
    // `x' = 3K·(u − a)·(u − b)` with K = 2^58, a = 2^-20, b = 2^-19.
    let curve = Nurbs {
        degree: 3,
        knot_vector: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
        control_points: [
            0.0,
            524_288.0,
            -412_315_811_840.0,
            288_229_139_202_703_360.0,
        ]
        .map(|x| ControlPoint::new(x, 0.0))
        .to_vec(),
    };
    let (a, b) = (float::powi(2.0_f64, -20), float::powi(2.0_f64, -19));
    assert!((curve.point(a)[0] - 0.625).abs() < 1e-6);
    assert!((curve.point(b)[0] - 0.5).abs() < 1e-6);
    assert!(!curve.crosses_itself(DEFAULT_POLYLINE_TOLERANCE_M));
    assert_eq!(curve.validate(), Err(NurbsError::Corner));
}

/// The bound never cuts off a bend: on random rational cubics, and on random
/// hairpins, nothing dense samples meet is tighter than what is found, and a
/// hairpin's peak is found to a thousandth.
#[test]
fn no_sampled_bend_is_tighter_than_the_one_found() {
    let mut seed: u64 = 0x0b0e_7d1e;
    let mut next = || {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        small(usize::try_from(seed >> 40).unwrap_or(0)) / small(1 << 24)
    };
    for _ in 0..300 {
        let mut curve = hairpin(0.5, 1.0, 1.0);
        curve.control_points = (0..4)
            .map(|_| {
                ControlPoint::weighted(
                    float::mul_add(next(), 20.0, -10.0),
                    float::mul_add(next(), 20.0, -10.0),
                    float::mul_add(next(), 4.8, 0.2),
                )
            })
            .collect();
        if curve.validate().is_err() {
            continue;
        }
        let found = curve.max_curvature_between(0.0, 1.0);
        let sampled = (0..=4000)
            .map(|i| curve.at(small(i) / 4000.0).curvature.abs())
            .fold(0.0, f64::max);
        assert!(
            found >= sampled * (1.0 - 1e-3),
            "{curve:?}: {found} below {sampled}"
        );

        let (t0, e, h) = (
            float::mul_add(next(), 0.8, 0.1),
            float::powf(10f64, float::mul_add(next(), -3.0, -1.0)),
            float::mul_add(next(), 3.0, 0.1),
        );
        let pin = hairpin(t0, e, h);
        let peak = 3.0 / (e * e * h);
        let found = pin.max_curvature_between(0.0, 1.0);
        assert!(
            (found - peak).abs() <= peak * 1e-3,
            "t0 = {t0}, e = {e}, h = {h}: {found}"
        );
    }
}

/// A bend whose derivative strays from a line by far less than its own size
/// is a bend all the same: `x' = (u − r)² + e`, `y' = d` dips to a 30 mm
/// radius though its derivative's cross is under a millionth of a millionth
/// of its square.
#[test]
fn a_bend_far_smaller_than_its_curve_is_found() {
    let (r, e, d) = (
        0.375_f64,
        float::powi(2.0_f64, -20),
        float::powi(2.0_f64, -44),
    );
    let a = float::mul_add(r, r, e);
    let curve = Nurbs {
        degree: 3,
        knot_vector: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
        control_points: [
            [0.0, 0.0],
            [a / 3.0, d / 3.0],
            [float::mul_add(2.0_f64, a, -r) / 3.0, 2.0 * d / 3.0],
            [a - r + 1.0 / 3.0, d],
        ]
        .map(|[x, y]| ControlPoint::new(x, y))
        .to_vec(),
    };
    assert_eq!(curve.validate(), Ok(()));
    let met = curve.at(r + (e / 5.0).sqrt()).curvature.abs();
    assert!(met > 33.0, "{met}");
    assert!(curve.max_curvature_between(0.0, 1.0) >= met * (1.0 - 1e-3));
    assert!(curve.min_radius() < 0.05);
}

/// Scaling every weight alike leaves the shape as it is, and its tightest bend
/// with it, however small the weights.
#[test]
fn the_tightest_bend_does_not_change_with_the_weights_scale() {
    let pin = hairpin(0.37, 0.01, 0.3);
    let peak = pin.max_curvature_between(0.0, 1.0);
    for scale in [1e-90, 1e-30, 1e30] {
        let mut light = pin.clone();
        for c in &mut light.control_points {
            c.weight *= scale;
        }
        assert_eq!(light.validate(), Ok(()), "x{scale}");
        let found = light.max_curvature_between(0.0, 1.0);
        assert!(
            (found - peak).abs() <= peak * 1e-9,
            "x{scale}: {found} against {peak}"
        );
        assert!(
            (light.min_radius() - pin.min_radius()).abs() <= 1e-12,
            "x{scale}"
        );
    }
}

/// A straight curve that stops and goes on the same way bends nowhere, whichever
/// way it is drawn and wherever it stops: at an end, as where a control point
/// is repeated, or on its way.
#[test]
fn a_straight_curve_that_stops_bends_nowhere() {
    for k in 0..8 {
        let angle = small(k) * std::f64::consts::FRAC_PI_4;
        let (dx, dy) = (float::cos(angle), float::sin(angle));
        let at =
            |s: f64| ControlPoint::new(float::mul_add(s, dx, 5.0), float::mul_add(s, dy, -3.0));
        let starts_still = Nurbs {
            degree: 2,
            knot_vector: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            control_points: vec![at(0.0), at(0.0), at(1.0)],
        };
        let ends_still = Nurbs {
            degree: 2,
            knot_vector: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            control_points: vec![at(0.0), at(1.0), at(1.0)],
        };
        // `s(u) = u³/3 − 0.3u² + 0.09u`, whose derivative `(u − 0.3)²` stops
        // at 0.3, where no halving lands.
        let pauses = Nurbs {
            degree: 3,
            knot_vector: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
            control_points: vec![at(0.0), at(0.03), at(-0.04), at(0.37 / 3.0)],
        };
        for curve in [starts_still, ends_still, pauses] {
            assert!(curve.min_radius().is_infinite(), "{k}: {curve:?}");
        }
    }
}

/// A curve whose derivative falls to zero at a knot that is not repeated stops
/// there; turning a corner at that stop is refused, going straight on is not.
#[test]
fn a_corner_where_the_curve_stops_at_a_knot_is_refused() {
    let quadratic = |last: [f64; 2]| Nurbs {
        degree: 2,
        knot_vector: vec![0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0],
        control_points: [[0.0, 0.0], [1.0, 0.0], [1.0, 0.0], last]
            .map(|[x, y]| ControlPoint::new(x, y))
            .to_vec(),
    };
    // A quarter-way turn (45°) and one past a right angle (135°).
    for last in [[2.0, 1.0], [0.0, 1.0]] {
        let corner = quadratic(last);
        assert_eq!(corner.validate(), Err(NurbsError::Corner), "{last:?}");
    }
    assert_eq!(quadratic([2.0, 0.0]).validate(), Ok(()));
}
