use std::f64::consts::{FRAC_PI_2, PI};

use probe_math::nurbs::ControlPoint;

use super::*;

/// A quarter circle of radius 2 from the origin heading +x, turning left to (2, 2).
fn quarter() -> LegCurve {
    LegCurve::new(Nurbs::arc([0.0, 0.0], 0.0, [2.0, 2.0]).unwrap()).unwrap()
}

#[test]
fn a_point_on_the_curve_stands_on_it_at_its_arc_length() {
    let curve = quarter();
    assert!((curve.length() - PI).abs() < 1e-3, "{}", curve.length());
    assert!(curve.start_heading().abs() < 1e-9);
    assert!((curve.end_heading() - FRAC_PI_2).abs() < 1e-9);
    // A third of the way round: 30° about the centre (0, 2).
    let angle = PI / 6.0;
    let (x, y) = (2.0 * angle.sin(), 2.0 - 2.0 * angle.cos());
    let at = curve.locate(x, y, 0.0);
    assert!((at.s - 2.0 * angle).abs() < 5e-3, "{at:?}");
    assert!(at.offset.abs() < 5e-3, "{at:?}");
    assert!((at.curvature - 0.5).abs() < 1e-6, "turns left: {at:?}");
    assert!((at.uy.atan2(at.ux) - angle).abs() < 5e-3, "{at:?}");
}

#[test]
fn a_point_inside_the_bend_lies_to_its_left() {
    let curve = quarter();
    let angle = PI / 4.0;
    // 0.1 m toward the centre, and 0.1 m away from it.
    let inside = curve.locate(1.9 * angle.sin(), 2.0 - 1.9 * angle.cos(), 0.0);
    let outside = curve.locate(2.1 * angle.sin(), 2.0 - 2.1 * angle.cos(), 0.0);
    assert!((inside.offset - 0.1).abs() < 5e-3, "{inside:?}");
    assert!((outside.offset + 0.1).abs() < 5e-3, "{outside:?}");
}

#[test]
fn past_either_end_the_curve_runs_on_straight() {
    let curve = quarter();
    let beyond = curve.locate(2.0, 2.5, curve.length());
    assert!(
        (beyond.s - (curve.length() + 0.5)).abs() < 5e-3,
        "{beyond:?}"
    );
    assert!(beyond.offset.abs() < 5e-3, "{beyond:?}");
    let short = curve.locate(-0.3, 0.0, 0.0);
    assert!((short.s + 0.3).abs() < 5e-3, "{short:?}");
}

/// A curve that comes back by its start does not draw a robot near its end back
/// onto the start.
#[test]
fn the_nearest_point_is_not_looked_for_far_behind_the_progress() {
    // A semicircle of radius 0.3 from the origin: it ends 0.6 m to the left.
    let curve = LegCurve::new(Nurbs::arc([0.0, 0.0], 0.0, [0.0, 0.6]).unwrap()).unwrap();
    let length = curve.length();
    // Beside the start, but the robot is almost done.
    let at = curve.locate(-0.02, 0.05, length - 0.05);
    assert!(
        at.s > length / 2.0,
        "kept to its later part: {at:?} of {length}"
    );
    let fresh = curve.locate(-0.02, 0.05, 0.0);
    assert!(fresh.s < 0.1, "{fresh:?}");
}

#[test]
fn every_piece_ahead_names_its_tightest_bend() {
    let curve = quarter();
    let bends: Vec<_> = curve.bends_from(1.0).collect();
    assert!(!bends.is_empty());
    assert!(
        (bends[0].0 - 1.0).abs() < 1e-12,
        "starts where asked: {bends:?}"
    );
    for (s, k) in &bends {
        assert!(*s >= 1.0 && *s < PI, "{s}");
        assert!((k - 0.5).abs() < 1e-6, "{k}");
    }
    let line = LegCurve::new(Nurbs::line([0.0, 0.0], [3.0, 0.0])).unwrap();
    assert!(line.bends_from(0.0).all(|(_, k)| k == 0.0));
}

#[test]
fn a_curve_goes_over_the_wire_as_its_nurbs() {
    let curve = quarter();
    let json = serde_json::to_value(&curve).unwrap();
    assert_eq!(json, serde_json::to_value(curve.nurbs()).unwrap());
    let back: LegCurve = serde_json::from_value(json).unwrap();
    assert_eq!(back, curve);
    assert!((back.length() - curve.length()).abs() < 1e-12);

    let mut broken = serde_json::to_value(curve.nurbs()).unwrap();
    broken["degree"] = serde_json::json!(7);
    assert!(serde_json::from_value::<LegCurve>(broken).is_err());
}

#[test]
fn the_heading_turned_and_the_end_curvatures_are_kept() {
    let curve = quarter();
    let length = curve.length();
    assert!(curve.turned_at(0.0).abs() < 1e-9);
    assert!((curve.turned_at(length / 2.0) - PI / 4.0).abs() < 5e-3);
    assert!((curve.turned_at(length) - FRAC_PI_2).abs() < 1e-9);
    assert!(
        (curve.turned_at(length + 1.0) - FRAC_PI_2).abs() < 1e-9,
        "held past the end"
    );
    assert!(curve.turned_at(-1.0).abs() < 1e-9, "and short of the start");
    let (start, end) = curve.end_curvatures();
    assert!((start - 0.5).abs() < 1e-9 && (end - 0.5).abs() < 1e-9);
    assert!((curve.tightest() - 0.5).abs() < 1e-9);
    // Turning right is negative.
    let right = LegCurve::new(Nurbs::arc([0.0, 0.0], 0.0, [2.0, -2.0]).unwrap()).unwrap();
    assert!((right.turned_at(right.length()) + FRAC_PI_2).abs() < 1e-9);
    assert!((right.end_curvatures().0 + 0.5).abs() < 1e-9);
}

/// `nurbs` with every knot multiplied by `scale`: the same curve in the world.
fn rescaled(mut nurbs: Nurbs, scale: f64) -> Nurbs {
    for knot in &mut nurbs.knot_vector {
        *knot *= scale;
    }
    nurbs
}

/// A curve whose knots span an extreme range is either followed with its true
/// bends or refused, never followed as straight.
#[test]
fn a_curve_over_an_extreme_knot_range_keeps_its_true_bends() {
    let arc = Nurbs::arc([0.0, 0.0], 0.0, [2.0, 2.0]).unwrap();
    for scale in [1e200, 1e-200] {
        if let Ok(curve) = LegCurve::new(rescaled(arc.clone(), scale)) {
            assert!((curve.tightest() - 0.5).abs() < 1e-6, "{scale}: {curve:?}");
            let (start, end) = curve.end_curvatures();
            assert!((start - 0.5).abs() < 1e-6 && (end - 0.5).abs() < 1e-6);
        }
    }
    if let Ok(curve) = LegCurve::new(rescaled(Nurbs::line([0.0, 0.0], [1.0, 0.0]), 1e200)) {
        assert!(curve.tightest() == 0.0, "{curve:?}");
    }
}

/// A prepared curve with a number that is not finite is refused for it.
#[test]
fn a_curve_its_bends_cannot_be_computed_for_is_refused() {
    let mut poisoned = (*quarter().0).clone();
    poisoned.bends[0].k = f64::NAN;
    assert_eq!(
        LegCurve::checked(poisoned).err(),
        Some(LegCurveError::NotComputable)
    );
    assert!(LegCurve::checked((*quarter().0).clone()).is_ok());
}

#[test]
fn a_bend_that_cannot_be_computed_is_not_passed_over() {
    assert!((tightest_of([0.1, 0.3, 0.2]) - 0.3).abs() < 1e-12);
    for poisoned in [
        [f64::NAN, 0.3, 0.2],
        [0.1, f64::NAN, 0.2],
        [0.1, 0.3, f64::NAN],
    ] {
        assert!(tightest_of(poisoned).is_nan(), "{poisoned:?}");
    }
    assert!(tightest_of([0.1, f64::INFINITY]).is_infinite());
}

/// Any number kept that is not finite makes the prepared curve one not to follow.
#[test]
fn every_number_kept_is_checked_to_be_finite() {
    let prepared = (*quarter().0).clone();
    assert!(prepared.is_finite());
    let poisons: [fn(&mut Prepared); 10] = [
        |p| p.samples[1].u = f64::NAN,
        |p| p.samples[1].x = f64::NAN,
        |p| p.samples[1].y = f64::INFINITY,
        |p| p.samples[1].s = f64::NAN,
        |p| p.bends[0].k = f64::NAN,
        |p| p.bends[0].from = f64::NAN,
        |p| p.bends.last_mut().unwrap().to = f64::INFINITY,
        |p| p.turned[1] = f64::NAN,
        |p| p.end_curvatures.0 = f64::NAN,
        |p| p.end_curvatures.1 = f64::NAN,
    ];
    for (which, poison) in poisons.iter().enumerate() {
        let mut poisoned = prepared.clone();
        poison(&mut poisoned);
        assert!(!poisoned.is_finite(), "poison {which}");
    }
}

#[test]
fn an_invalid_curve_is_refused_for_what_is_wrong_with_it() {
    let mut nurbs = Nurbs::line([0.0, 0.0], [1.0, 0.0]);
    nurbs.degree = 7;
    assert!(matches!(
        LegCurve::new(nurbs),
        Err(LegCurveError::Invalid(NurbsError::Degree(7)))
    ));
}

/// A cubic of height `h` whose derivative nearly vanishes at `t0`, by `e·h`,
/// where it turns: a hairpin whose curvature peaks at `3 / (e²·h)` over a
/// stretch far narrower than a polyline piece.
fn hairpin(t0: f64, e: f64, h: f64) -> Nurbs {
    // Bernstein coefficients of `a·t² + b·t + c`: c, c + b/2, a + b + c.
    let bernstein = |a: f64, b: f64, c: f64| [c, b.mul_add(0.5, c), a + b + c];
    let dx = bernstein(3.0 * h, -6.0 * h * t0, (3.0 * h * t0).mul_add(t0, e * h));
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

/// The bends cover the curve end to end, one after another.
fn assert_contiguous(curve: &LegCurve) {
    let bends = &curve.0.bends;
    assert!(bends[0].from.abs() < 1e-12, "{:?}", bends[0]);
    for pair in bends.windows(2) {
        assert!((pair[1].from - pair[0].to).abs() < 1e-12, "{pair:?}");
    }
    let end = bends.last().unwrap().to;
    assert!(
        (end - curve.length()).abs() < 1e-9,
        "{end} against {}",
        curve.length()
    );
}

/// A hairpin's peak is read at its true curvature, wherever it falls between
/// the polyline's vertices, and slows the robot only over a stretch it crosses
/// at its turn rate in bounded time.
#[test]
fn a_narrow_peak_is_read_true_and_held_to_its_stretch() {
    for (t0, e, h) in [
        (0.37, 0.01, 0.3),
        (0.618, 0.01, 0.3),
        (0.4321, 0.01, 0.3),
        (0.4321, 0.0001, 3.0),
    ] {
        let curve = LegCurve::new(hairpin(t0, e, h)).unwrap();
        let peak = 3.0 / (e * e * h);
        let found = curve.tightest();
        assert!(
            (found - peak).abs() <= peak * 1e-3,
            "t0 = {t0}, e = {e}, h = {h}: {found} against {peak}"
        );
        assert_contiguous(&curve);
        for bend in &curve.0.bends {
            assert!(bend.k * (bend.to - bend.from) <= BEND_TURN_RAD, "{bend:?}");
        }
        // At a turn rate of 1 rad/s the crossing takes this many seconds: a few
        // times the heading's turn whatever the peak, not the peak over a whole
        // piece.
        let seconds: f64 = curve.0.bends.iter().map(|b| b.k * (b.to - b.from)).sum();
        let turned = curve.turned_at(curve.length()).abs();
        assert!(
            seconds < 4.0 * turned,
            "t0 = {t0}, e = {e}, h = {h}: {seconds} against a turn of {turned}"
        );
    }
}

/// A gentle curve is not cut finer than its polyline.
#[test]
fn a_gentle_bend_keeps_its_polyline_pieces() {
    let curve = quarter();
    assert_eq!(curve.0.bends.len(), curve.0.samples.len() - 1);
    assert_contiguous(&curve);
}

/// A curve that stops at a knot and leaves it another way turns a corner there
/// that no curvature shows, each side being straight: refused, not driven
/// through at full speed. The kernel refuses a corner of any size it can tell
/// from a curve bending on through its stop; below that, the robot's own check
/// on the headings still does.
#[test]
fn a_curve_that_turns_where_it_stops_is_refused() {
    let kink = |last: [f64; 2]| Nurbs {
        degree: 2,
        knot_vector: vec![0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0],
        control_points: vec![
            ControlPoint::new(0.0, 0.0),
            ControlPoint::new(1.0, 0.0),
            ControlPoint::new(1.0, 0.0),
            ControlPoint::new(last[0], last[1]),
        ],
    };
    assert_eq!(
        LegCurve::new(kink([2.0, 1.0])).err(),
        Some(LegCurveError::Invalid(NurbsError::Corner))
    );
    // A corner of 5 mrad, under what the kernel tells apart.
    let slight = kink([2.0, 0.005]);
    assert_eq!(slight.validate(), Ok(()));
    assert!(slight.max_curvature_between(0.0, 1.0) < 1e-9);
    assert_eq!(LegCurve::new(slight).err(), Some(LegCurveError::Kink));
}

/// A straight curve that only slows to a stop, at an end or inside, keeps its
/// heading there: it is taken whichever way and wherever it is drawn, leaving
/// and arriving along it, not refused as a corner along some axes.
#[test]
fn a_straight_curve_that_stops_on_its_way_is_taken_any_way_round() {
    let straight = |degree: usize, along: &[f64], heading: f64| {
        let (uy, ux) = heading.sin_cos();
        Nurbs {
            degree,
            knot_vector: [vec![0.0; degree + 1], vec![1.0; degree + 1]].concat(),
            control_points: along
                .iter()
                .map(|&t| ControlPoint::new(t.mul_add(ux, 31.5), t.mul_add(uy, -12.25)))
                .collect(),
        }
    };
    // Stopped at the start, at the end, and halfway along without turning.
    let stops: [(usize, &[f64]); 3] = [
        (2, &[0.0, 0.0, 1.0]),
        (2, &[0.0, 1.0, 1.0]),
        (3, &[0.0, 1.0, 0.0, 1.0]),
    ];
    for (degree, along) in stops {
        for k in 0..8 {
            let heading = f64::from(k) * PI / 4.0;
            let nurbs = straight(degree, along, heading);
            assert_eq!(nurbs.validate(), Ok(()), "{along:?} at {heading}");
            let curve =
                LegCurve::new(nurbs).unwrap_or_else(|e| panic!("{along:?} at {heading}: {e:?}"));
            for end in [curve.start_heading(), curve.end_heading()] {
                assert!(
                    crate::kinematics::delta_theta(end, heading).abs() < 1e-9,
                    "{along:?} at {heading}: {end}"
                );
            }
        }
    }
}

/// Where the curvature grows steadily, as over a rounded corner's transition,
/// each stretch says how fast: the growth over the transition's length. A
/// circle's curvature does not change.
#[test]
fn each_stretch_says_how_fast_its_curvature_changes() {
    let rounded = Nurbs::rounded_corner([4.0, 0.0], 0.0, FRAC_PI_2, 1.0, 0.5).unwrap();
    let curve = LegCurve::new(rounded.curve).unwrap();
    let steepest = curve
        .stretches_from(0.0)
        .map(|st| st.rise)
        .fold(0.0, f64::max);
    // From straight to 1/m over half a metre: about 2 /m², a cubic standing in for
    // the clothoid.
    assert!((1.5..3.0).contains(&steepest), "{steepest}");
    assert!(quarter().stretches_from(0.0).all(|st| st.rise < 1e-6));
}
