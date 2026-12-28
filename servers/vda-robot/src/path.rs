//! The way a robot drives along one edge: straight and curved legs, with a turn
//! on the spot wherever two of them meet at an angle.

use probe_math::normalize_angle;
use probe_math::nurbs::{ControlPoint, MAX_CONTROL_POINTS, MAX_DEGREE, Nurbs, NurbsError};

use crate::message::Trajectory;

/// How far a curve's leg may stray from the curve, m.
const CURVE_TOLERANCE_M: f64 = 0.000_5;
/// A leg shorter than this is none, m.
const NO_LENGTH_M: f64 = 1e-6;

/// Why a trajectory cannot be driven.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrajectoryError {
    /// It breaks a rule the standard sets a trajectory.
    Malformed(String),
    /// The standard allows it; this robot does not drive it.
    Unsupported(String),
}

/// A point of a leg: `s` m along it, and the direction the leg goes there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub s: f64,
    pub x: f64,
    pub y: f64,
    pub heading: f64,
}

/// A stretch driven without stopping to turn.
#[derive(Debug, Clone, PartialEq)]
pub struct Leg {
    /// At least two, `s` rising from 0.
    points: Vec<Pose>,
    /// Its tightest bend, 1/m; 0 on a straight leg.
    pub curvature: f64,
}

impl Leg {
    /// The straight leg from `a` to `b`; `None` where they are one point.
    #[must_use]
    pub fn straight(a: [f64; 2], b: [f64; 2]) -> Option<Self> {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let length = dx.hypot(dy);
        if length <= NO_LENGTH_M {
            return None;
        }
        let at = |s: f64, p: [f64; 2]| Pose {
            s,
            x: p[0],
            y: p[1],
            heading: dy.atan2(dx),
        };
        Some(Self {
            points: vec![at(0.0, a), at(length, b)],
            curvature: 0.0,
        })
    }

    fn curve(curve: &Nurbs) -> Self {
        Self {
            points: curve
                .polyline(CURVE_TOLERANCE_M)
                .into_iter()
                .map(|p| Pose {
                    s: p.s,
                    x: p.x,
                    y: p.y,
                    heading: curve.at(p.u).heading,
                })
                .collect(),
            curvature: curve.max_curvature_between(curve.domain().0, curve.domain().1),
        }
    }

    #[must_use]
    pub fn length(&self) -> f64 {
        self.end().s
    }

    #[must_use]
    pub fn start(&self) -> Pose {
        self.points[0]
    }

    #[must_use]
    pub fn end(&self) -> Pose {
        self.points[self.points.len() - 1]
    }

    /// The point `s` m along the leg, its ends past them.
    #[must_use]
    pub fn at(&self, s: f64) -> Pose {
        let after = self
            .points
            .partition_point(|p| p.s <= s)
            .clamp(1, self.points.len() - 1);
        let (a, b) = (self.points[after - 1], self.points[after]);
        let run = b.s - a.s;
        let part = if run > 0.0 {
            ((s - a.s) / run).clamp(0.0, 1.0)
        } else {
            1.0
        };
        Pose {
            s: a.s + run * part,
            x: a.x + (b.x - a.x) * part,
            y: a.y + (b.y - a.y) * part,
            heading: normalize_angle(a.heading + normalize_angle(b.heading - a.heading) * part),
        }
    }

    /// The leg's point nearest `p` and how far it is, m.
    fn nearest(&self, p: [f64; 2]) -> (f64, f64) {
        self.points
            .windows(2)
            .map(|w| {
                let (dx, dy) = (w[1].x - w[0].x, w[1].y - w[0].y);
                let square = dx * dx + dy * dy;
                let part = if square > 0.0 {
                    (((p[0] - w[0].x) * dx + (p[1] - w[0].y) * dy) / square).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let off = (p[0] - w[0].x - dx * part).hypot(p[1] - w[0].y - dy * part);
                (w[0].s + (w[1].s - w[0].s) * part, off)
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap_or((0.0, f64::INFINITY))
    }

    /// The leg from `s` m along it on; `None` where nothing is left.
    fn from(&self, s: f64) -> Option<Self> {
        if self.length() - s <= NO_LENGTH_M {
            return None;
        }
        let first = self.at(s);
        let mut points = vec![Pose { s: 0.0, ..first }];
        points.extend(
            self.points
                .iter()
                .filter(|p| p.s > s + NO_LENGTH_M)
                .map(|p| Pose { s: p.s - s, ..*p }),
        );
        Some(Self {
            points,
            curvature: self.curvature,
        })
    }
}

/// The legs of `trajectory`, from its first control point to its last.
///
/// A trajectory of degree 1, the standard's default, is a chain of straight
/// lines: each is a leg.
///
/// # Errors
/// It breaks a rule of the standard's `trajectory` table, or is past what the
/// robot's curves take.
pub fn legs_of(trajectory: &Trajectory) -> Result<Vec<Leg>, TrajectoryError> {
    let points = &trajectory.control_points;
    let degree = usize::try_from(trajectory.degree.unwrap_or(1)).unwrap_or(usize::MAX);
    if degree == 0 || points.len() <= degree {
        return Err(TrajectoryError::Malformed(format!(
            "{} control points for degree {degree}",
            points.len()
        )));
    }
    let knots = trajectory
        .knot_vector
        .clone()
        .unwrap_or_else(|| uniform_knots(points.len(), degree));
    if knots.iter().any(|k| !(0.0..=1.0).contains(k)) {
        return Err(TrajectoryError::Malformed("a knot outside 0 to 1".into()));
    }
    if degree > MAX_DEGREE || points.len() > MAX_CONTROL_POINTS {
        return Err(TrajectoryError::Unsupported(format!(
            "degree {degree} with {} control points: at most {MAX_DEGREE} and {MAX_CONTROL_POINTS}",
            points.len()
        )));
    }
    let curve = Nurbs {
        degree,
        knot_vector: knots,
        control_points: points
            .iter()
            .map(|p| ControlPoint {
                x: p.x,
                y: p.y,
                weight: p.weight.unwrap_or(1.0),
            })
            .collect(),
    };
    match curve.validate() {
        Err(NurbsError::Corner) if degree == 1 => {}
        Ok(()) if degree > 1 => return Ok(vec![Leg::curve(&curve)]),
        Ok(()) => {}
        Err(e @ (NurbsError::Corner | NurbsError::KnotSpacing)) => {
            return Err(TrajectoryError::Unsupported(e.to_string()));
        }
        Err(e) => return Err(TrajectoryError::Malformed(e.to_string())),
    }
    Ok(points
        .windows(2)
        .filter_map(|w| Leg::straight([w[0].x, w[0].y], [w[1].x, w[1].y]))
        .collect())
}

/// The knots the standard has a trajectory without any take: evenly spaced from
/// 0 to 1, the first and last `degree + 1` times over.
fn uniform_knots(points: usize, degree: usize) -> Vec<f64> {
    let spans = u32::try_from(points - degree).unwrap_or(u32::MAX);
    let mut knots = vec![0.0; degree];
    knots.extend((0..=spans).map(|k| f64::from(k) / f64::from(spans)));
    knots.extend(std::iter::repeat_n(1.0, degree));
    knots
}

/// The point of a chain of legs nearest some place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Nearest {
    /// The leg it is on, and how far along that, m.
    pub leg: usize,
    pub s: f64,
    /// How far the place is from it, m.
    pub off: f64,
    /// Whether it is the end of the last leg.
    pub is_end: bool,
}

/// The point of `legs` nearest `here`; `None` without a leg.
pub fn nearest<'a>(here: [f64; 2], legs: impl IntoIterator<Item = &'a Leg>) -> Option<Nearest> {
    let mut best: Option<Nearest> = None;
    for (leg, l) in legs.into_iter().enumerate() {
        if let Some(best) = &mut best {
            best.is_end = false;
        }
        let (s, off) = l.nearest(here);
        if best.is_none_or(|b| off < b.off) {
            best = Some(Nearest {
                leg,
                s,
                off,
                is_end: l.length() - s <= NO_LENGTH_M,
            });
        }
    }
    best
}

/// What is left of `legs`, which lead to `end`, for a robot that was put at `here`: a
/// straight leg back to their nearest point, left out within `reach` m of it, and
/// the way from there on.
#[must_use]
pub fn taken_up(here: [f64; 2], legs: &[Leg], end: [f64; 2], reach: f64) -> Vec<Leg> {
    let Some(at) = nearest(here, legs) else {
        return Leg::straight(here, end).into_iter().collect();
    };
    let on = legs[at.leg].at(at.s);
    let back = (at.off > reach)
        .then(|| Leg::straight(here, [on.x, on.y]))
        .flatten();
    back.into_iter()
        .chain(legs[at.leg].from(at.s))
        .chain(legs[at.leg + 1..].iter().cloned())
        .collect()
}

/// `legs` as driven from `here`: whole where `here` is within `reach` m of their
/// start, from the nearest point on where `here` lies on them, and else after a
/// straight leg to their start.
#[must_use]
pub fn joined_from(here: [f64; 2], legs: Vec<Leg>, reach: f64) -> Vec<Leg> {
    let Some(start) = legs.first().map(Leg::start) else {
        return legs;
    };
    if (start.x - here[0]).hypot(start.y - here[1]) <= reach {
        return legs;
    }
    match nearest(here, &legs) {
        Some(at) if at.off <= reach => taken_up(here, &legs, here, reach),
        _ => Leg::straight(here, [start.x, start.y])
            .into_iter()
            .chain(legs)
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::ControlPoint as Point;
    use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2};

    fn trajectory(degree: Option<u32>, knots: Option<&[f64]>, points: &[[f64; 3]]) -> Trajectory {
        Trajectory {
            degree,
            knot_vector: knots.map(<[f64]>::to_vec),
            control_points: points
                .iter()
                .map(|p| Point {
                    x: p[0],
                    y: p[1],
                    weight: Some(p[2]),
                })
                .collect(),
        }
    }

    /// A quarter circle of radius 2 m about the origin, from +x to +y.
    fn quarter() -> Trajectory {
        trajectory(
            Some(2),
            Some(&[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]),
            &[[2.0, 0.0, 1.0], [2.0, 2.0, FRAC_1_SQRT_2], [0.0, 2.0, 1.0]],
        )
    }

    #[test]
    fn a_weighted_quadratic_is_driven_as_the_circle_it_is() {
        let legs = legs_of(&quarter()).unwrap();
        assert_eq!(legs.len(), 1);
        let leg = &legs[0];
        assert!((leg.length() - 2.0 * FRAC_PI_2).abs() < 1e-3);
        assert!((leg.curvature - 0.5).abs() < 1e-3);
        for k in 0..=20 {
            let along = leg.length() * f64::from(k) / 20.0;
            let p = leg.at(along);
            assert!((p.x.hypot(p.y) - 2.0).abs() < 2e-3, "on the circle at {k}");
            let tangent = p.y.atan2(p.x) + FRAC_PI_2;
            assert!(
                normalize_angle(p.heading - tangent).abs() < 0.02,
                "heading {} at {k}",
                p.heading
            );
        }
    }

    #[test]
    fn a_trajectory_without_degree_or_knots_is_a_chain_of_lines() {
        let legs = legs_of(&trajectory(
            None,
            None,
            &[[0.0, 0.0, 1.0], [3.0, 0.0, 1.0], [3.0, 4.0, 1.0]],
        ))
        .unwrap();
        let lengths: Vec<f64> = legs.iter().map(Leg::length).collect();
        assert_eq!(lengths, vec![3.0, 4.0]);
        assert!((legs[1].start().heading - FRAC_PI_2).abs() < 1e-12);
    }

    #[test]
    fn missing_knots_are_even_and_clamped() {
        assert_eq!(
            uniform_knots(5, 2),
            vec![0.0, 0.0, 0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0, 1.0, 1.0]
        );
        assert_eq!(uniform_knots(2, 1), vec![0.0, 0.0, 1.0, 1.0]);
    }

    #[test]
    fn a_broken_trajectory_is_told_from_one_past_the_robot() {
        let four = [[0.0, 0.0, 1.0], [1.0, 1.0, 1.0], [2.0, 0.0, 1.0]];
        for broken in [
            trajectory(Some(0), None, &four),
            trajectory(Some(3), None, &four),
            trajectory(Some(2), Some(&[0.0, 0.0, 1.0, 1.0]), &four),
            trajectory(Some(2), Some(&[0.0, 0.0, 0.1, 1.0, 1.0, 1.0]), &four),
            trajectory(Some(2), Some(&[0.0, 0.0, 0.0, 2.0, 2.0, 2.0]), &four),
            trajectory(Some(2), None, &[four[0], [1.0, 1.0, 0.0], four[2]]),
        ] {
            assert!(
                matches!(legs_of(&broken), Err(TrajectoryError::Malformed(_))),
                "{broken:?}"
            );
        }
        let five: Vec<[f64; 3]> = (0..6).map(|i| [f64::from(i), 0.0, 1.0]).collect();
        assert!(matches!(
            legs_of(&trajectory(Some(5), None, &five)),
            Err(TrajectoryError::Unsupported(_))
        ));
    }

    #[test]
    fn a_robot_put_beside_its_way_goes_back_to_it_and_on() {
        let legs: Vec<Leg> = [[[0.0, 0.0], [4.0, 0.0]], [[4.0, 0.0], [4.0, 4.0]]]
            .into_iter()
            .filter_map(|[a, b]| Leg::straight(a, b))
            .collect();
        let lengths = |here| -> Vec<f64> {
            let left = taken_up(here, &legs, [4.0, 4.0], 0.05);
            left.iter()
                .map(|l| (l.length() * 100.0).round() / 100.0)
                .collect()
        };
        assert_eq!(lengths([1.0, 0.3]), [0.3, 3.0, 4.0]);
        assert_eq!(lengths([3.7, 1.0]), [0.3, 3.0]);
        assert_eq!(lengths([1.0, 0.03]), [3.0, 4.0]);
        assert_eq!(lengths([4.0, 4.4]), [0.4], "past its end it goes back");
        assert!(nearest([4.0, 4.4], &legs).unwrap().is_end);
        assert!(!nearest([4.4, 0.0], &legs).unwrap().is_end);

        let to_the_end = taken_up([1.0, 0.0], &[], [0.0, 0.0], 0.05);
        assert!((to_the_end[0].length() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn a_robot_part_way_along_goes_on_from_there() {
        let legs = legs_of(&quarter()).unwrap();
        let middle = legs[0].at(legs[0].length() / 2.0);
        let rest = joined_from([middle.x, middle.y], legs.clone(), 0.05);
        let left: f64 = rest.iter().map(Leg::length).sum();
        assert!((left - legs[0].length() / 2.0).abs() < 1e-3, "{left}");

        let off = joined_from([5.0, 0.0], legs.clone(), 0.05);
        assert_eq!(off.len(), 2, "a straight leg to the start, then the curve");
        assert!((off[0].length() - 3.0).abs() < 1e-9);

        assert_eq!(joined_from([2.01, 0.0], legs.clone(), 0.05), legs);
    }
}
