//! The curve of a route link: a NURBS (non-uniform rational B-spline) in the
//! plane, the shape a VDA5050 edge carries as its trajectory.
//!
//! One kernel for every reader of a link's shape — the fleet, the promotion
//! gate, the robot and the console — so none of them judges a curve apart from
//! the others. Evaluation works on fixed arrays and allocates nothing, so a
//! real-time loop may call it; the samplers that return a [`Vec`] are for
//! planning, not for a control tick. See ADR-096.
//!
//! Coordinates are metres in the world frame, headings radians from the +x
//! axis, counter-clockwise positive. A curve is clamped: it starts at its first
//! control point and ends at its last.

use crate::float;
use std::fmt;

use serde::{Deserialize, Serialize};

/// Highest degree a link's curve may have. A quadratic draws an exact circular
/// arc; a cubic draws a curve whose curvature starts and ends at zero.
pub const MAX_DEGREE: usize = 3;

/// Most control points a link's curve may have.
pub const MAX_CONTROL_POINTS: usize = 16;

/// How far a sampled polyline may stray from the curve unless the caller asks
/// for another bound, in metres.
pub const DEFAULT_POLYLINE_TOLERANCE_M: f64 = 0.005;

/// How far above the largest curvature met a stretch's bound may stay and the
/// stretch be done with: the tightest bend is found to a thousandth.
const CURVATURE_TOLERANCE: f64 = 1e-3;

/// A curvature bound below this, 1/m (a radius of a million kilometres), is a
/// straight stretch's rounding.
const CURVATURE_NEGLIGIBLE: f64 = 1e-9;

/// Halvings of a span before a stretch's bound stands as its curvature, as in
/// [`HODOGRAPH_DEPTH`].
const CURVATURE_DEPTH: u32 = 24;

/// Most stretches of one span halved while looking for the tightest bend; past
/// it the remaining ones count with their bounds. A smooth span needs a few
/// dozen.
const CURVATURE_BUDGET: u32 = 4096;

/// Deepest a polyline split goes: 2^16 pieces per knot span is far past any
/// tolerance a link needs and keeps a malformed curve from recursing forever.
const MAX_SPLIT_DEPTH: u32 = 16;

/// Pieces every knot span is split into at least, so a symmetric bend whose
/// midpoint happens to lie on the chord is not taken for a straight line.
const MIN_SPLIT_DEPTH: u32 = 2;

/// Smallest part of the parameter range two distinct knots may lie apart. A
/// closer pair is a repeated knot in all but name, and the derivatives across
/// the span between them run out of range.
const MIN_KNOT_GAP: f64 = 1e-9;

/// Five-point Gauss–Legendre nodes and weights on [-1, 1].
const GAUSS: [(f64, f64); 5] = [
    (0.0, 0.568_888_888_888_888_9),
    (-0.538_469_310_105_683_1, 0.478_628_670_499_366_5),
    (0.538_469_310_105_683_1, 0.478_628_670_499_366_5),
    (-0.906_179_845_938_664, 0.236_926_885_056_189_1),
    (0.906_179_845_938_664, 0.236_926_885_056_189_1),
];

fn unit_weight() -> f64 {
    1.0
}

/// One control point of a curve: where it pulls and how hard.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ControlPoint {
    pub x: f64,
    pub y: f64,
    /// How strongly the point pulls the curve; 1 when absent. Positive.
    #[serde(default = "unit_weight")]
    pub weight: f64,
}

impl ControlPoint {
    /// A control point of weight 1.
    #[must_use]
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y, weight: 1.0 }
    }

    const fn weighted(x: f64, y: f64, weight: f64) -> Self {
        Self { x, y, weight }
    }
}

/// A clamped NURBS curve in the plane — the shape of a curved link.
///
/// Field names follow VDA5050's trajectory (`degree`, `knotVector`,
/// `controlPoints`) in this project's `snake_case`, so an adapter copies the
/// fields across. [`validate`](Self::validate) states what a curve must be;
/// every other method assumes a curve that passed it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Nurbs {
    pub degree: usize,
    pub knot_vector: Vec<f64>,
    pub control_points: Vec<ControlPoint>,
}

/// Why a curve is not one a link may have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NurbsError {
    /// The degree is outside 1 ..= [`MAX_DEGREE`].
    Degree(usize),
    /// Too few control points for the degree, or more than [`MAX_CONTROL_POINTS`].
    ControlPointCount(usize),
    /// The knot vector's length is not control points + degree + 1.
    KnotCount { expected: usize, found: usize },
    /// A knot, coordinate or weight is not a finite number.
    NotFinite,
    /// A weight is zero or negative.
    Weight,
    /// The knots go down somewhere.
    KnotsDecrease,
    /// The first or last `degree + 1` knots are not equal, or another knot equals
    /// an end one, so the curve would not start and end on its end control
    /// points.
    NotClamped,
    /// The curve's parameter range is empty.
    EmptyDomain,
    /// The parameter range is too wide or too narrow to compute with, or two
    /// distinct knots lie closer than [`MIN_KNOT_GAP`] of it.
    KnotSpacing,
    /// An inner knot repeats more than `degree` times, which breaks the curve.
    KnotTooRepeated,
    /// The curve turns a corner inside: a robot stops to turn there, and a
    /// place a robot stops is a node, not a point along a link.
    Corner,
}

impl fmt::Display for NurbsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Degree(d) => write!(f, "degree {d} is outside 1 ..= {MAX_DEGREE}"),
            Self::ControlPointCount(n) => write!(
                f,
                "{n} control points: a curve takes degree + 1 to {MAX_CONTROL_POINTS}"
            ),
            Self::KnotCount { expected, found } => {
                write!(f, "{found} knots where {expected} are needed")
            }
            Self::NotFinite => f.write_str("a knot, coordinate or weight is not finite"),
            Self::Weight => f.write_str("a control point's weight is not positive"),
            Self::KnotsDecrease => f.write_str("the knot vector decreases"),
            Self::NotClamped => f.write_str(
                "the knot vector is not clamped: the curve would not end on its end points",
            ),
            Self::EmptyDomain => f.write_str("the knot vector spans no range"),
            Self::KnotSpacing => f.write_str(
                "the knots span too wide or too narrow a range, or two lie too close to tell apart",
            ),
            Self::KnotTooRepeated => {
                f.write_str("an inner knot repeats more often than the degree")
            }
            Self::Corner => {
                f.write_str("the curve turns a corner inside the link: split it at a node there")
            }
        }
    }
}

impl std::error::Error for NurbsError {}

/// A point of a curve with what the curve does there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurvePoint {
    pub x: f64,
    pub y: f64,
    /// Direction of travel, radians.
    pub heading: f64,
    /// Signed curvature, 1/m: positive turns left.
    pub curvature: f64,
}

/// One vertex of a sampled polyline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    /// Curve parameter of the vertex.
    pub u: f64,
    pub x: f64,
    pub y: f64,
    /// Arc length from the start of the curve, metres.
    pub s: f64,
}

/// The point of a curve nearest a given point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Projection {
    /// Curve parameter of the nearest point.
    pub u: f64,
    /// Arc length from the start of the curve to it, metres.
    pub s: f64,
    pub x: f64,
    pub y: f64,
    /// Direction of travel there, radians.
    pub heading: f64,
    /// Signed distance from the curve to the given point, metres: positive on
    /// the left of the direction of travel.
    pub offset: f64,
}

/// A corner rounded off between two straight links, from
/// [`Nurbs::rounded_corner`].
#[derive(Debug, Clone, PartialEq)]
pub struct RoundedCorner {
    pub curve: Nurbs,
    /// How far back from the corner along the incoming link the curve starts,
    /// and on along the outgoing link it ends, metres: the two are equal.
    pub setback: f64,
}

/// A point in homogeneous coordinates `(w·x, w·y, w)`.
type Homogeneous = [f64; 3];

const ZERO: Homogeneous = [0.0; 3];

/// `n` as a float. Counts here stay below [`MAX_CONTROL_POINTS`] and sample
/// counts in the thousands, far inside `f64`'s exact integers.
#[expect(
    clippy::cast_precision_loss,
    reason = "counts here are small integers, exactly representable"
)]
const fn small(n: usize) -> f64 {
    n as f64
}

impl Nurbs {
    /// The straight line from `a` to `b`.
    #[must_use]
    pub fn line(a: [f64; 2], b: [f64; 2]) -> Self {
        Self {
            degree: 1,
            knot_vector: vec![0.0, 0.0, 1.0, 1.0],
            control_points: vec![ControlPoint::new(a[0], a[1]), ControlPoint::new(b[0], b[1])],
        }
    }

    /// The circular arc that leaves `start` heading `start_heading` and ends at
    /// `end`, exact: a quadratic with weighted middle points, split into pieces
    /// of at most a quarter turn. A straight line when `end` lies straight ahead
    /// (no circle is tangent there), and `None` when `end` lies straight behind
    /// or on `start`.
    #[must_use]
    pub fn arc(start: [f64; 2], start_heading: f64, end: [f64; 2]) -> Option<Self> {
        let (cx, cy) = (end[0] - start[0], end[1] - start[1]);
        let chord = float::hypot(cx, cy);
        if chord <= crate::LENGTH_EPSILON {
            return None;
        }
        let (hs, hc) = float::sin_cos(start_heading);
        // Signed angle from the heading to the chord; the arc sweeps twice it.
        let lean = float::atan2(hc * cy - hs * cx, hc * cx + hs * cy);
        if lean.abs() <= crate::ANGLE_EPSILON {
            return Some(Self::line(start, end));
        }
        if std::f64::consts::PI - lean.abs() <= crate::ANGLE_EPSILON {
            return None;
        }
        let sweep = 2.0 * lean;
        let radius = chord / (2.0 * float::sin(lean).abs());
        let side = lean.signum();
        let center = [start[0] - side * radius * hs, start[1] + side * radius * hc];
        let from = float::atan2(start[1] - center[1], start[0] - center[0]);

        let quarter = std::f64::consts::FRAC_PI_2;
        let pieces = (1..=4)
            .find(|&n| sweep.abs() / small(n) <= quarter + crate::ANGLE_EPSILON)
            .unwrap_or(4);
        let step = sweep / small(pieces);
        let half = float::cos(step.abs() / 2.0);
        let at = |angle: f64, reach: f64| {
            [
                center[0] + reach * float::cos(angle),
                center[1] + reach * float::sin(angle),
            ]
        };

        let mut control_points = vec![ControlPoint::new(start[0], start[1])];
        let mut knot_vector = vec![0.0; 3];
        for piece in 0..pieces {
            let a0 = from + step * small(piece);
            let middle = at(a0 + step / 2.0, radius / half);
            control_points.push(ControlPoint::weighted(middle[0], middle[1], half));
            let last = piece + 1 == pieces;
            let tip = if last { end } else { at(a0 + step, radius) };
            control_points.push(ControlPoint::new(tip[0], tip[1]));
            let knot = small(piece + 1) / small(pieces);
            if last {
                knot_vector.extend([1.0; 3]);
            } else {
                knot_vector.extend([knot; 2]);
            }
        }
        Some(Self {
            degree: 2,
            knot_vector,
            control_points,
        })
    }

    /// A cubic that leaves `start` heading `start_heading` and arrives at `end`
    /// heading `end_heading`, with zero curvature at both ends, so it joins
    /// straight links on either side without a jump in curvature.
    ///
    /// `reach_start` and `reach_end` (metres, positive) set how far the curve
    /// keeps to each end's heading: the three control points at each end lie on
    /// that end's heading, `reach` apart. Longer reaches make a gentler,
    /// longer curve. This draws a lane change between parallel lanes and a
    /// rounded corner between two straight links.
    #[must_use]
    pub fn blend(
        start: [f64; 2],
        start_heading: f64,
        end: [f64; 2],
        end_heading: f64,
        reach_start: f64,
        reach_end: f64,
    ) -> Self {
        let (ss, sc) = float::sin_cos(start_heading);
        let (es, ec) = float::sin_cos(end_heading);
        let out = |k: f64| {
            ControlPoint::new(
                start[0] + k * reach_start * sc,
                start[1] + k * reach_start * ss,
            )
        };
        let back =
            |k: f64| ControlPoint::new(end[0] - k * reach_end * ec, end[1] - k * reach_end * es);
        Self {
            degree: 3,
            knot_vector: vec![0.0, 0.0, 0.0, 0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0, 1.0, 1.0, 1.0],
            control_points: vec![
                out(0.0),
                out(1.0),
                out(2.0),
                back(2.0),
                back(1.0),
                back(0.0),
            ],
        }
    }

    /// The straight line from `a` to `b` as a cubic, its two inner control
    /// points at the thirds: a straight link made ready to be bent by moving
    /// them.
    #[must_use]
    pub fn bendable_line(a: [f64; 2], b: [f64; 2]) -> Self {
        let at = |k: f64| {
            ControlPoint::new(
                float::mul_add(k, b[0] - a[0], a[0]),
                float::mul_add(k, b[1] - a[1], a[1]),
            )
        };
        Self {
            degree: 3,
            knot_vector: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
            control_points: vec![at(0.0), at(1.0 / 3.0), at(2.0 / 3.0), at(1.0)],
        }
    }

    /// The cubic that joins `start`, heading `start_heading`, to `end`, heading
    /// `end_heading`: a [`blend`](Self::blend) whose reach at both ends is a
    /// quarter of the distance between them, so its control points spread
    /// evenly when the ends face the same way. This is a lane change between
    /// parallel lanes, and a smooth join between any two headings.
    #[must_use]
    pub fn joining(start: [f64; 2], start_heading: f64, end: [f64; 2], end_heading: f64) -> Self {
        let reach = float::hypot(end[0] - start[0], end[1] - start[1]) / 4.0;
        Self::blend(start, start_heading, end, end_heading, reach, reach)
    }

    /// The curve that rounds off the corner at `corner`, where a straight link
    /// arriving with `heading_in` turns onto one leaving with `heading_out`,
    /// with how far back from the corner it meets each of them.
    ///
    /// Its tightest radius is `radius`. With `transition` zero it is an exact
    /// circular arc, whose curvature jumps where it meets the straight links.
    /// Otherwise its curvature grows from zero to `1 / radius` over
    /// `transition` metres at each end before the arc, so a robot's turn rate
    /// builds up instead of jumping: each transition is one cubic that matches
    /// a clothoid's ends, heading and curvature. A transition turns at most an
    /// eighth of a circle, past which one cubic strays from the clothoid and
    /// bends tighter than `radius`; a longer one is shortened to that, and to
    /// half the turn, the arc taking the rest.
    ///
    /// `None` when the links go straight on or turn back on themselves, or
    /// `radius` is not positive.
    #[must_use]
    pub fn rounded_corner(
        corner: [f64; 2],
        heading_in: f64,
        heading_out: f64,
        radius: f64,
        transition: f64,
    ) -> Option<RoundedCorner> {
        use std::f64::consts::{FRAC_PI_4, PI};

        let turn = crate::normalize_angle(heading_out - heading_in);
        let sweep = turn.abs();
        if !(radius.is_finite() && radius > crate::LENGTH_EPSILON && transition.is_finite())
            || sweep <= crate::ANGLE_EPSILON
            || PI - sweep <= crate::ANGLE_EPSILON
        {
            return None;
        }
        // A transition over `s` metres turns s / (2 · radius).
        let spiral = transition
            .max(0.0)
            .min(radius * sweep)
            .min(2.0 * radius * FRAC_PI_4);
        // Built turning left from the origin along +x, then placed.
        let (local, setback) = if spiral <= crate::LENGTH_EPSILON {
            let setback = radius * float::tan(sweep / 2.0);
            let end = [
                setback * (1.0 + float::cos(sweep)),
                setback * float::sin(sweep),
            ];
            (Self::arc([0.0, 0.0], 0.0, end)?, setback)
        } else {
            transition_arc_transition(radius, sweep, spiral)?
        };
        let side = turn.signum();
        let (hs, hc) = float::sin_cos(heading_in);
        let origin = [corner[0] - setback * hc, corner[1] - setback * hs];
        let control_points = local
            .control_points
            .iter()
            .map(|c| {
                let y = side * c.y;
                ControlPoint {
                    x: origin[0] + float::mul_add(hc, c.x, -(hs * y)),
                    y: origin[1] + float::mul_add(hs, c.x, hc * y),
                    weight: c.weight,
                }
            })
            .collect();
        Some(RoundedCorner {
            curve: Self {
                control_points,
                ..local
            },
            setback,
        })
    }

    /// The same curve driven the other way.
    #[must_use]
    pub fn reversed(&self) -> Self {
        let first = self.knot_vector.first().copied().unwrap_or(0.0);
        let last = self.knot_vector.last().copied().unwrap_or(0.0);
        Self {
            degree: self.degree,
            knot_vector: self
                .knot_vector
                .iter()
                .rev()
                .map(|k| first + last - k)
                .collect(),
            control_points: self.control_points.iter().rev().copied().collect(),
        }
    }

    /// The same shape moved, turned and scaled as one so that it starts at
    /// `start` and ends at `end`: what a link's curve does when a node it joins
    /// moves. Its bends keep their angles and the curve stays clear of itself;
    /// its radii scale with the distance between the ends. The end points come
    /// out exactly as given.
    ///
    /// `None` when the curve's own ends, or the new ones, are the same point: no
    /// turn or scale then takes the one onto the other.
    #[must_use]
    pub fn with_ends(&self, start: [f64; 2], end: [f64; 2]) -> Option<Self> {
        let (a, b) = (self.start(), self.end());
        let (ox, oy) = (b[0] - a[0], b[1] - a[1]);
        let (nx, ny) = (end[0] - start[0], end[1] - start[1]);
        let old2 = float::mul_add(ox, ox, oy * oy);
        if old2 <= crate::SQUARED_LENGTH_EPSILON
            || float::hypot(nx, ny) <= crate::LENGTH_EPSILON
            || float::hypot(ox, oy) <= crate::LENGTH_EPSILON
        {
            return None;
        }
        // The turn and scale as one complex factor: new chord / old chord.
        let re = float::mul_add(nx, ox, ny * oy) / old2;
        let im = float::mul_add(ny, ox, -(nx * oy)) / old2;
        let last = self.control_points.len().saturating_sub(1);
        let control_points = self
            .control_points
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let (px, py) = (c.x - a[0], c.y - a[1]);
                let [x, y] = match i {
                    0 => start,
                    i if i == last => end,
                    _ => [
                        start[0] + float::mul_add(re, px, -(im * py)),
                        start[1] + float::mul_add(im, px, re * py),
                    ],
                };
                ControlPoint { x, y, ..*c }
            })
            .collect();
        Some(Self {
            degree: self.degree,
            knot_vector: self.knot_vector.clone(),
            control_points,
        })
    }

    /// Checks the curve is one a link may have.
    ///
    /// # Errors
    /// The first rule the curve breaks, as a [`NurbsError`].
    #[expect(
        clippy::float_cmp,
        reason = "knots repeat by being written equal; a near-equal knot is a different knot"
    )]
    pub fn validate(&self) -> Result<(), NurbsError> {
        let p = self.degree;
        if !(1..=MAX_DEGREE).contains(&p) {
            return Err(NurbsError::Degree(p));
        }
        let n = self.control_points.len();
        if n < p + 1 || n > MAX_CONTROL_POINTS {
            return Err(NurbsError::ControlPointCount(n));
        }
        let knots = &self.knot_vector;
        if knots.len() != n + p + 1 {
            return Err(NurbsError::KnotCount {
                expected: n + p + 1,
                found: knots.len(),
            });
        }
        let finite = knots.iter().all(|k| k.is_finite())
            && self
                .control_points
                .iter()
                .all(|c| c.x.is_finite() && c.y.is_finite() && c.weight.is_finite());
        if !finite {
            return Err(NurbsError::NotFinite);
        }
        if self.control_points.iter().any(|c| c.weight <= 0.0) {
            return Err(NurbsError::Weight);
        }
        if knots.windows(2).any(|w| w[1] < w[0]) {
            return Err(NurbsError::KnotsDecrease);
        }
        let m = knots.len() - 1;
        let clamped = knots[..=p].iter().all(|&k| k == knots[0])
            && knots[m - p..].iter().all(|&k| k == knots[m]);
        if !clamped {
            return Err(NurbsError::NotClamped);
        }
        if knots[p] >= knots[m - p] {
            return Err(NurbsError::EmptyDomain);
        }
        let inner = &knots[p + 1..m - p];
        if inner.iter().any(|&k| k <= knots[p] || k >= knots[m - p]) {
            return Err(NurbsError::NotClamped);
        }
        let range = knots[m - p] - knots[p];
        if !range.is_normal()
            || knots[p..=m - p]
                .windows(2)
                .any(|w| w[1] > w[0] && (w[1] - w[0]) / range < MIN_KNOT_GAP)
        {
            return Err(NurbsError::KnotSpacing);
        }
        // Each run of equal inner knots, from its first index.
        let mut first = p + 1;
        while first < m - p {
            let run = knots[first..m - p]
                .iter()
                .take_while(|&&k| k == knots[first])
                .count();
            if run > p {
                return Err(NurbsError::KnotTooRepeated);
            }
            if run == p && !self.goes_straight_on(first - 1) {
                return Err(NurbsError::Corner);
            }
            first += run;
        }
        if self.turns_where_it_stops() {
            return Err(NurbsError::Corner);
        }
        Ok(())
    }

    /// Whether the curve turns a corner where it stops: its derivative falls to
    /// zero and points another way after, a cusp when it turns back, a corner
    /// when it turns less, whether inside a knot span or at a knot that is not
    /// repeated (the derivative is continuous there, so it stops to turn). A
    /// curve that only slows to a stop and goes on keeps its heading and is a
    /// link like any other.
    ///
    /// Exact, not sampled, since a cusp can hide between any samples: on a span
    /// the derivative points along `N = A'·w − A·w'` (`A` the weighted point,
    /// `w` the weight), a polynomial ([`hodograph`](Self::hodograph)). Where its
    /// Bernstein control vectors all lie in one open half-plane, `N` cannot
    /// vanish; elsewhere the stretch is halved until only tiny stretches that
    /// may hold a zero are left. Across each, the heading just before is
    /// compared with the heading just after; a stretch at the end of a span
    /// reads the next span's heading after it.
    ///
    /// That comparison sees one turn, so a stretch must be too short to drive
    /// to hold two: a curve left with one it may move [`HODOGRAPH_STILL_M`] or
    /// more along counts as turning, as nothing tells it does not.
    fn turns_where_it_stops(&self) -> bool {
        let (u0, u1) = self.domain();
        // The weight never falls below the least control weight, so `N / w²`,
        // the derivative, is never longer than `N` over that weight squared.
        let lightest = self
            .control_points
            .iter()
            .map(|c| c.weight)
            .fold(f64::INFINITY, f64::min);
        for (lo, hi) in self.spans() {
            let control = self.hodograph(lo, hi);
            let scale = control
                .iter()
                .map(|c| float::hypot(c[0], c[1]))
                .fold(0.0, f64::max);
            // Metres the curve can move per unit of `N` along a span parameter.
            let reach = (hi - lo) / (u1 - u0) / (lightest * lightest);
            let mut stretches = Vec::new();
            let mut budget = HODOGRAPH_BUDGET;
            may_vanish(
                &control,
                (0.0, 1.0),
                scale * HODOGRAPH_FLOOR,
                0,
                &mut budget,
                &mut stretches,
            );
            let stretches = merged(stretches);
            if stretches
                .iter()
                .any(|&(_, _, travel)| travel * reach >= HODOGRAPH_STILL_M)
            {
                return true;
            }
            for (k, &(a, b, _)) in stretches.iter().enumerate() {
                // Just outside the stretch, short of the next one in this span.
                let before = match k.checked_sub(1) {
                    Some(prev) => (a - HODOGRAPH_REACH).max(f64::midpoint(stretches[prev].1, a)),
                    None => a - HODOGRAPH_REACH,
                };
                let after = match stretches.get(k + 1) {
                    Some(next) => (b + HODOGRAPH_REACH).min(f64::midpoint(b, next.0)),
                    None => b + HODOGRAPH_REACH,
                };
                // A stretch at an end of the domain reads the end itself there,
                // where nothing comes before or after to turn from.
                let heading = |s: f64| {
                    self.at(float::mul_add(hi - lo, s, lo).clamp(u0, u1))
                        .heading
                };
                let turn = crate::normalize_angle(heading(after) - heading(before));
                if turn.abs() > STOP_TURN_RAD {
                    return true;
                }
            }
        }
        false
    }

    /// The direction of the derivative on the span `lo..hi`, as the Bernstein
    /// control vectors over that span of `N = A'·w − A·w'`: it points where the
    /// curve's derivative points, the weight being positive.
    ///
    /// `N` is a polynomial of degree under `2 · degree` on a span, so its values
    /// at `2 · degree` points fix it. They are taken inside the span: at a knot
    /// the curve's derivative belongs to the next span.
    fn hodograph(&self, lo: f64, hi: f64) -> Vec<[f64; 2]> {
        let count = 2 * self.degree;
        let samples: Vec<(f64, [f64; 2])> = (0..count)
            .map(|k| {
                let s = (small(k) + 0.5) / small(count);
                let u = float::mul_add(hi - lo, s, lo);
                let [ax, ay, w] = self.homogeneous(0, u);
                let [dx, dy, dw] = self.homogeneous(1, u);
                (
                    s,
                    [
                        float::mul_add(dx, w, -(ax * dw)),
                        float::mul_add(dy, w, -(ay * dw)),
                    ],
                )
            })
            .collect();
        bernstein_through(&samples)
    }

    /// The weight on the span `lo..hi`, as its Bernstein control values over
    /// that span: a polynomial of the curve's degree, positive throughout.
    fn weights(&self, lo: f64, hi: f64) -> Vec<[f64; 1]> {
        let count = self.degree + 1;
        let samples: Vec<(f64, [f64; 2])> = (0..count)
            .map(|k| {
                let s = (small(k) + 0.5) / small(count);
                (
                    s,
                    [self.homogeneous(0, float::mul_add(hi - lo, s, lo))[2], 0.0],
                )
            })
            .collect();
        bernstein_through(&samples)
            .into_iter()
            .map(|[w, _]| [w])
            .collect()
    }

    /// Whether the curve keeps its heading through control point `at`, which it
    /// passes through where an inner knot repeats `degree` times: the control
    /// polygon's sides either side of it, which the curve leaves and arrives
    /// along there, point the same way.
    fn goes_straight_on(&self, at: usize) -> bool {
        let c = &self.control_points;
        let (before, here, after) = (c[at - 1], c[at], c[at + 1]);
        let (ax, ay) = (here.x - before.x, here.y - before.y);
        let (bx, by) = (after.x - here.x, after.y - here.y);
        let (a, b) = (float::hypot(ax, ay), float::hypot(bx, by));
        if a <= crate::LENGTH_EPSILON || b <= crate::LENGTH_EPSILON {
            return false;
        }
        let cross = float::mul_add(ax, by, -(ay * bx)) / (a * b);
        let dot = float::mul_add(ax, bx, ay * by);
        dot > 0.0 && cross.abs() <= crate::ANGLE_EPSILON
    }

    /// The curve's parameter range.
    #[must_use]
    pub fn domain(&self) -> (f64, f64) {
        let p = self.degree;
        let m = self.knot_vector.len().saturating_sub(1);
        (self.knot_vector[p], self.knot_vector[m - p])
    }

    /// Where the curve starts.
    #[must_use]
    pub fn start(&self) -> [f64; 2] {
        let c = self.control_points[0];
        [c.x, c.y]
    }

    /// Where the curve ends.
    #[must_use]
    pub fn end(&self) -> [f64; 2] {
        let c = self.control_points[self.control_points.len() - 1];
        [c.x, c.y]
    }

    /// The point at parameter `u`, clamped into the domain.
    #[must_use]
    pub fn point(&self, u: f64) -> [f64; 2] {
        let [x, y, w] = self.homogeneous(0, u);
        [x / w, y / w]
    }

    /// The point at parameter `u` with the heading and curvature there.
    ///
    /// Where the derivative vanishes it points nowhere, so the heading there is
    /// the one the curve leaves `u` with, or arrives with at the end of the
    /// domain. A curve that only slows to a stop keeps its heading through it,
    /// so either side reads the same; a corner too slight for
    /// [`validate`](Self::validate) to refuse reads the heading after it, as
    /// at a knot the derivative is the next span's.
    #[must_use]
    pub fn at(&self, u: f64) -> CurvePoint {
        let (c, d1, d2) = self.unit_derivatives(u);
        let speed2 = float::mul_add(d1[0], d1[0], d1[1] * d1[1]);
        let (heading, curvature) = if speed2 <= crate::SQUARED_LENGTH_EPSILON {
            (self.heading_from_stop(u, d2), 0.0)
        } else {
            (
                float::atan2(d1[1], d1[0]),
                float::mul_add(d1[0], d2[1], -(d1[1] * d2[0])) / (speed2 * speed2.sqrt()),
            )
        };
        CurvePoint {
            x: c[0],
            y: c[1],
            heading,
            curvature,
        }
    }

    /// The heading the curve leaves `u` with, where its derivative vanishes, or
    /// arrives with at the end of the domain; `d2` is the second derivative
    /// there.
    ///
    /// Just past such a zero the derivative points along the second
    /// derivative, and just before it back along it. Where that vanishes too,
    /// the derivative is read [`HODOGRAPH_REACH`] of the span off instead,
    /// near enough that the curve has not turned on the way.
    fn heading_from_stop(&self, u: f64, d2: [f64; 2]) -> f64 {
        let (u0, u1) = self.domain();
        let u = u.clamp(u0, u1);
        let arriving = u >= u1;
        let direction =
            if float::mul_add(d2[0], d2[0], d2[1] * d2[1]) > crate::SQUARED_LENGTH_EPSILON {
                if arriving { [-d2[0], -d2[1]] } else { d2 }
            } else {
                let (lo, hi) = self
                    .spans()
                    .find(|&(lo, hi)| if arriving { hi >= u } else { lo <= u && u < hi })
                    .unwrap_or((u0, u1));
                let reach = HODOGRAPH_REACH * (hi - lo);
                self.unit_derivatives(if arriving { u - reach } else { u + reach })
                    .1
            };
        float::atan2(direction[1], direction[0])
    }

    /// The heading the curve leaves its start with.
    #[must_use]
    pub fn start_heading(&self) -> f64 {
        self.at(self.domain().0).heading
    }

    /// The heading the curve arrives at its end with.
    #[must_use]
    pub fn end_heading(&self) -> f64 {
        self.at(self.domain().1).heading
    }

    /// The curve's length, metres.
    #[must_use]
    pub fn length(&self) -> f64 {
        let (u0, u1) = self.domain();
        self.length_between(u0, u1)
    }

    /// The arc length from parameter `a` to `b` (`a ≤ b`), metres.
    #[must_use]
    pub fn length_between(&self, a: f64, b: f64) -> f64 {
        let (u0, u1) = self.domain();
        let range = u1 - u0;
        let mut total = 0.0;
        for (lo, hi) in self.spans() {
            let (lo, hi) = (lo.max(a), hi.min(b));
            if hi <= lo {
                continue;
            }
            // Four Gauss pieces a span: a quarter-turn arc comes out exact to
            // well under a micrometre.
            for piece in 0..4 {
                // The fraction first: the span times 4 may not fit an f64.
                let pa = float::mul_add(hi - lo, small(piece) / 4.0, lo);
                let pb = float::mul_add(hi - lo, small(piece + 1) / 4.0, lo);
                let (mid, half) = (f64::midpoint(pa, pb), (pb - pa) / 2.0);
                for (node, weight) in GAUSS {
                    let d1 = self.unit_derivatives(float::mul_add(half, node, mid)).1;
                    total += weight * (half / range) * float::hypot(d1[0], d1[1]);
                }
            }
        }
        total
    }

    /// The radius of the curve's tightest bend, metres; infinite for a straight
    /// curve. See [`max_curvature_between`](Self::max_curvature_between).
    #[must_use]
    pub fn min_radius(&self) -> f64 {
        let (u0, u1) = self.domain();
        let tightest = self.max_curvature_between(u0, u1);
        if tightest <= crate::ZERO_DENOMINATOR_EPSILON {
            f64::INFINITY
        } else {
            1.0 / tightest
        }
    }

    /// The largest curvature between parameters `a` and `b` (`a ≤ b`), 1/m: the
    /// true one to a thousandth, or more where a stretch that may hold a zero of
    /// the derivative cannot be narrowed further; infinite where the derivative
    /// vanishes while the heading turns.
    ///
    /// Not sampled: a bend where the curve nearly stops can be far tighter than
    /// any sample shows, its curvature peaking over a stretch the samples step
    /// over. On a span the curvature is `w²·|N × N'| / |N|³`, with `N` the
    /// derivative's direction ([`hodograph`](Self::hodograph)) and `w` the
    /// weight, all polynomials; their Bernstein control values bound it from
    /// above on any stretch. Stretches whose bound could still beat the largest
    /// curvature met are halved until none can. A straight span bends nowhere,
    /// though it may stop on the way; a span that is not straight and stops
    /// bends without limit there.
    #[must_use]
    pub fn max_curvature_between(&self, a: f64, b: f64) -> f64 {
        let (u0, u1) = self.domain();
        let range = u1 - u0;
        let mut best: f64 = 0.0;
        for (j, lo, hi) in self.indexed_spans() {
            let (lo, hi) = (lo.max(a), hi.min(b));
            if hi <= lo || self.straight_span(j) {
                continue;
            }
            let at = |t: f64| self.at(float::mul_add(hi - lo, t, lo)).curvature.abs();
            best = best.max(at(0.0)).max(at(1.0));
            let mut pending = vec![(0.0, 1.0, self.hodograph(lo, hi), self.weights(lo, hi), 0)];
            let mut budget = CURVATURE_BUDGET;
            while let Some((t0, t1, n, w, depth)) = pending.pop() {
                // Unit parameter per stretch parameter, the derivatives' scale.
                let scale = (t1 - t0) * ((hi - lo) / range);
                let bound = curvature_bound(&n, &w, scale);
                if bound <= (best * (1.0 + CURVATURE_TOLERANCE)).max(CURVATURE_NEGLIGIBLE) {
                    continue;
                }
                if depth >= CURVATURE_DEPTH || budget == 0 {
                    best = best.max(bound);
                    continue;
                }
                budget -= 1;
                let middle = f64::midpoint(t0, t1);
                best = best.max(at(middle));
                let (n_left, n_right) = halves(&n);
                let (w_left, w_right) = halves(&w);
                pending.push((t0, middle, n_left, w_left, depth + 1));
                pending.push((middle, t1, n_right, w_right, depth + 1));
            }
        }
        best
    }

    /// The curve as a polyline that strays from it by at most `tolerance`
    /// metres, from start to end, with the arc length at each vertex.
    #[must_use]
    pub fn polyline(&self, tolerance: f64) -> Vec<Sample> {
        let (u0, _) = self.domain();
        let start = self.point(u0);
        let mut out = vec![Sample {
            u: u0,
            x: start[0],
            y: start[1],
            s: 0.0,
        }];
        for (lo, hi) in self.spans() {
            self.split(lo, hi, tolerance.max(crate::LENGTH_EPSILON), 0, &mut out);
        }
        out
    }

    /// Pushes the vertices after `lo` up to `hi`, halving until each piece lies
    /// within `tolerance` of its chord.
    fn split(&self, lo: f64, hi: f64, tolerance: f64, depth: u32, out: &mut Vec<Sample>) {
        let a = self.point(lo);
        let b = self.point(hi);
        let mid = f64::midpoint(lo, hi);
        let straight = [0.25, 0.5, 0.75].iter().all(|f| {
            let p = self.point(lo + (hi - lo) * f);
            crate::point_to_segment(p[0], p[1], a[0], a[1], b[0], b[1]) <= tolerance
        });
        if depth >= MAX_SPLIT_DEPTH || (depth >= MIN_SPLIT_DEPTH && straight) {
            let s = out
                .last()
                .map_or(0.0, |prev| prev.s + self.length_between(prev.u, hi));
            out.push(Sample {
                u: hi,
                x: b[0],
                y: b[1],
                s,
            });
            return;
        }
        self.split(lo, mid, tolerance, depth + 1, out);
        self.split(mid, hi, tolerance, depth + 1, out);
    }

    /// The point of the curve nearest `(x, y)`: the nearest vertex piece of a
    /// fine polyline, refined by Newton's method on the curve itself.
    ///
    /// Builds that polyline on every call, so it allocates: a control loop
    /// keeps its own polyline and refines from there.
    #[must_use]
    pub fn project(&self, x: f64, y: f64) -> Projection {
        let (u0, u1) = self.domain();
        let line = self.polyline(DEFAULT_POLYLINE_TOLERANCE_M);
        let mut best = (f64::INFINITY, u0);
        for pair in line.windows(2) {
            let (from, to) = (pair[0], pair[1]);
            let (dx, dy) = (to.x - from.x, to.y - from.y);
            let len2 = float::mul_add(dx, dx, dy * dy);
            let along = if len2 <= crate::SQUARED_LENGTH_EPSILON {
                0.0
            } else {
                (float::mul_add(x - from.x, dx, (y - from.y) * dy) / len2).clamp(0.0, 1.0)
            };
            let gap = float::hypot(
                float::mul_add(along, dx, from.x - x),
                float::mul_add(along, dy, from.y - y),
            );
            if gap < best.0 {
                best = (gap, float::mul_add(to.u - from.u, along, from.u));
            }
        }
        let mut u = best.1;
        let range = u1 - u0;
        for _ in 0..8 {
            let (point, d1, d2) = self.unit_derivatives(u);
            let (ex, ey) = (point[0] - x, point[1] - y);
            let slope = float::mul_add(ex, d1[0], ey * d1[1]);
            let bend =
                float::mul_add(d1[0], d1[0], d1[1] * d1[1]) + float::mul_add(ex, d2[0], ey * d2[1]);
            if bend.abs() <= crate::ZERO_DENOMINATOR_EPSILON {
                break;
            }
            let step = slope / bend;
            let next = float::mul_add(step, -range, u).clamp(u0, u1);
            if step.abs() <= crate::ZERO_DENOMINATOR_EPSILON {
                u = next;
                break;
            }
            u = next;
        }
        let here = self.at(u);
        let (hs, hc) = float::sin_cos(here.heading);
        let offset = float::mul_add(hc, y - here.y, -(hs * (x - here.x)));
        Projection {
            u,
            s: self.length_between(u0, u),
            x: here.x,
            y: here.y,
            heading: here.heading,
            offset,
        }
    }

    /// Whether the curve crosses itself, judged on its polyline at `tolerance`.
    #[must_use]
    pub fn crosses_itself(&self, tolerance: f64) -> bool {
        let line = self.polyline(tolerance);
        let segments: Vec<([f64; 2], [f64; 2])> = line
            .windows(2)
            .map(|w| ([w[0].x, w[0].y], [w[1].x, w[1].y]))
            .collect();
        // Neighbouring pieces share a vertex by construction; only pieces two or
        // more apart may not meet.
        segments.iter().enumerate().any(|(i, a)| {
            segments
                .get(i + 2..)
                .unwrap_or(&[])
                .iter()
                .any(|b| segments_touch(a.0, a.1, b.0, b.1))
        })
    }

    /// The knot spans the curve passes through, as parameter ranges.
    fn spans(&self) -> impl Iterator<Item = (f64, f64)> + '_ {
        self.indexed_spans().map(|(_, lo, hi)| (lo, hi))
    }

    /// [`spans`](Self::spans), each with the index of the knot it starts at.
    fn indexed_spans(&self) -> impl Iterator<Item = (usize, f64, f64)> + '_ {
        let (u0, u1) = self.domain();
        self.knot_vector
            .windows(2)
            .enumerate()
            .map(|(j, w)| (j, w[0], w[1]))
            .filter(move |&(_, a, b)| b > a && a >= u0 && b <= u1)
    }

    /// Whether the knot span starting at knot `j` is straight: the control
    /// points that shape it, `j − degree` to `j`, lie on one line to the
    /// rounding of their coordinates. The weights being positive, the span stays
    /// among those points, so on that line, whether it slows, stops or goes on.
    fn straight_span(&self, j: usize) -> bool {
        let points = self
            .control_points
            .get(j.saturating_sub(self.degree)..=j)
            .unwrap_or(&[]);
        let Some(first) = points.first() else {
            return false;
        };
        let size = points
            .iter()
            .fold(0.0, |most: f64, c| most.max(c.x.abs()).max(c.y.abs()));
        let rounding = size * LINE_ROUNDING;
        let away = |c: &ControlPoint| [c.x - first.x, c.y - first.y];
        let far = points
            .iter()
            .map(away)
            .max_by(|a, b| float::hypot(a[0], a[1]).total_cmp(&float::hypot(b[0], b[1])))
            .unwrap_or([0.0, 0.0]);
        let reach = float::hypot(far[0], far[1]);
        if reach <= rounding {
            return true;
        }
        points
            .iter()
            .map(away)
            .all(|v| float::mul_add(v[0], far[1], -(v[1] * far[0])).abs() <= rounding * reach)
    }

    /// The point, first and second derivatives at `u`, in world coordinates,
    /// taken along the parameter rescaled to run 0 to 1 over the domain. Their
    /// size is then the shape's, metres, and not that of whatever range the
    /// knots span: a threshold on them means the same for every curve, and no
    /// range overflows them on the way.
    fn unit_derivatives(&self, u: f64) -> ([f64; 2], [f64; 2], [f64; 2]) {
        // The quotient rule on C = A / w, with A the weighted point.
        let [ax, ay, w] = self.homogeneous(0, u);
        let first = self.homogeneous(1, u);
        let second = self.homogeneous(2, u);
        let c = [ax / w, ay / w];
        let d1 = [
            (first[0] - first[2] * c[0]) / w,
            (first[1] - first[2] * c[1]) / w,
        ];
        let d2 = [
            (second[0] - 2.0 * first[2] * d1[0] - second[2] * c[0]) / w,
            (second[1] - 2.0 * first[2] * d1[1] - second[2] * c[1]) / w,
        ];
        (c, d1, d2)
    }

    /// The `order`-th derivative (0 ..= 2) of the homogeneous curve at `u`,
    /// along the parameter rescaled to run 0 to 1 over the domain.
    ///
    /// Differentiates the control net instead of the basis: the derivative of a
    /// degree-`p` B-spline is a degree-`p − 1` B-spline on the inner knots.
    /// Each span is measured as its part of the range, so the net keeps the
    /// shape's size whatever range the knots span.
    fn homogeneous(&self, order: usize, u: f64) -> Homogeneous {
        let p = self.degree;
        let n = self.control_points.len().min(MAX_CONTROL_POINTS);
        if order > p {
            return ZERO;
        }
        let mut net = [ZERO; MAX_CONTROL_POINTS];
        for (slot, c) in net.iter_mut().zip(&self.control_points) {
            *slot = [c.x * c.weight, c.y * c.weight, c.weight];
        }
        let knots = &self.knot_vector;
        let (u0, u1) = self.domain();
        let range = u1 - u0;
        for step in 0..order {
            let degree = p - step;
            let count = n - step;
            for i in 0..count - 1 {
                let span = (knots[i + degree + 1 + step] - knots[i + 1 + step]) / range;
                net[i] = if span <= 0.0 {
                    ZERO
                } else {
                    let k = small(degree) / span;
                    [
                        k * (net[i + 1][0] - net[i][0]),
                        k * (net[i + 1][1] - net[i][1]),
                        k * (net[i + 1][2] - net[i][2]),
                    ]
                };
            }
        }
        de_boor(
            p - order,
            &knots[order..knots.len() - order],
            &net[..n - order],
            u.clamp(u0, u1),
        )
    }
}

/// A left turn of `sweep` radians from the origin along +x as one cubic NURBS:
/// a transition of `spiral` metres from straight to `1 / radius`, the arc of
/// `radius` between, and the same transition mirrored back to straight; with
/// the distance from the origin to the corner its two straight ends meet at.
///
/// Pieces meet on a knot repeated three times, so each is a Bézier piece of
/// its own; they share tangent and curvature where they meet. `None` should a
/// transition cubic fold back on itself.
fn transition_arc_transition(radius: f64, sweep: f64, spiral: f64) -> Option<(Nurbs, f64)> {
    let phi = spiral / (2.0 * radius);
    let tip = clothoid_end(radius, spiral);
    let (sp, cp) = float::sin_cos(phi);
    // The first three control points lie on +x, so the cubic starts straight;
    // the last two lie along the clothoid's end heading. The second one's
    // place then sets the curvature at the end to 1 / radius.
    let reach = tip[1] / sp;
    let third = float::mul_add(reach, -cp, tip[0]);
    let second = third - 3.0 * reach * reach / (2.0 * radius * sp);
    if !(second > 0.0 && second < third) {
        return None;
    }
    let entry = [[0.0, 0.0], [second, 0.0], [third, 0.0], tip];
    let center = [
        float::mul_add(radius, -sp, tip[0]),
        float::mul_add(radius, cp, tip[1]),
    ];
    let turn_about = |p: [f64; 2], angle: f64| {
        let (s, c) = float::sin_cos(angle);
        let (dx, dy) = (p[0] - center[0], p[1] - center[1]);
        [
            center[0] + float::mul_add(c, dx, -(s * dy)),
            center[1] + float::mul_add(s, dx, c * dy),
        ]
    };
    let arc_sweep = sweep - 2.0 * phi;
    let leave = turn_about(tip, arc_sweep);
    // The turn is symmetric about the line from the arc's centre through the
    // arc's middle; the corner lies on it, where it crosses +x.
    let middle = turn_about(tip, arc_sweep / 2.0);
    let (ax, ay) = (
        (middle[0] - center[0]) / radius,
        (middle[1] - center[1]) / radius,
    );
    let mirror = |p: [f64; 2]| {
        let (dx, dy) = (p[0] - center[0], p[1] - center[1]);
        let along = 2.0 * float::mul_add(dx, ax, dy * ay);
        [
            center[0] + float::mul_add(along, ax, -dx),
            center[1] + float::mul_add(along, ay, -dy),
        ]
    };
    let setback = center[0] - center[1] * ax / ay;
    let exit = [leave, mirror(entry[2]), mirror(entry[1]), mirror(entry[0])];

    let plain = |p: [f64; 2]| ControlPoint::new(p[0], p[1]);
    let mut pieces = vec![(entry.map(plain), spiral)];
    if arc_sweep > 2.0 * crate::ANGLE_EPSILON {
        let arc = Nurbs::arc(tip, phi, leave).filter(|arc| arc.degree == 2)?;
        let count = (arc.control_points.len() - 1) / 2;
        for piece in arc.control_points.windows(3).step_by(2) {
            // The quadratic raised to a cubic: the same curve, weights and all.
            let (q0, q1, q2) = (piece[0], piece[1], piece[2]);
            let pull = 2.0 * q1.weight;
            let k = 1.0 + pull;
            let near = ControlPoint::weighted(
                float::mul_add(pull, q1.x, q0.x) / k,
                float::mul_add(pull, q1.y, q0.y) / k,
                k / 3.0,
            );
            let far = ControlPoint::weighted(
                float::mul_add(pull, q1.x, q2.x) / k,
                float::mul_add(pull, q1.y, q2.y) / k,
                k / 3.0,
            );
            pieces.push(([q0, near, far, q2], radius * arc_sweep / small(count)));
        }
    }
    pieces.push((exit.map(plain), spiral));

    // Knots by arc length, so the parameter runs about evenly along the curve.
    let total: f64 = pieces.iter().map(|piece| piece.1).sum();
    let mut control_points = vec![pieces[0].0[0]];
    let mut knot_vector = vec![0.0; 4];
    let mut along = 0.0;
    for (i, (points, length)) in pieces.iter().enumerate() {
        control_points.extend_from_slice(&points[1..]);
        along += length;
        let knot = if i + 1 == pieces.len() {
            1.0
        } else {
            along / total
        };
        knot_vector.extend([knot; 3]);
    }
    knot_vector.push(1.0);
    Some((
        Nurbs {
            degree: 3,
            knot_vector,
            control_points,
        },
        setback,
    ))
}

/// Where a clothoid ends that leaves the origin along +x turning left, its
/// curvature growing evenly from zero to `1 / radius` over `length` metres:
/// its heading at `s` is `s² / (2 · radius · length)`. Sixteen Gauss pieces
/// put the end well within a micrometre for any turn under half a circle.
fn clothoid_end(radius: f64, length: f64) -> [f64; 2] {
    const PIECES: usize = 16;
    let mut end = [0.0, 0.0];
    for piece in 0..PIECES {
        let a = length * small(piece) / small(PIECES);
        let b = length * small(piece + 1) / small(PIECES);
        let (mid, half) = (f64::midpoint(a, b), (b - a) / 2.0);
        for (node, weight) in GAUSS {
            let s = float::mul_add(half, node, mid);
            let (sin, cos) = float::sin_cos(s * s / (2.0 * radius * length));
            end[0] += weight * half * cos;
            end[1] += weight * half * sin;
        }
    }
    end
}

/// Halvings of a span's parameter before a stretch is left as one that may
/// hold a zero of the derivative: 2⁻²⁴ of the span, far below any length a
/// robot drives, and shallow enough that what keeps a zero inside the control
/// vectors' hull (a part growing with the stretch's square) stays clear of
/// rounding.
const HODOGRAPH_DEPTH: u32 = 24;

/// How much more than half a turn the gap in the control vectors' directions
/// must be for a stretch to be cleared, in radians. Near a zero the vectors lie
/// along one line both ways, so the gap is half a turn give or take the
/// stretch's width; this keeps such a stretch, whichever way rounding tips it.
const HODOGRAPH_MARGIN_RAD: f64 = 1e-5;

/// Most stretches of one span examined; past it the remaining ones are judged
/// as they stand. A derivative with a few zeros needs a few hundred.
const HODOGRAPH_BUDGET: u32 = 4096;

/// Below this part of a span's largest control vector, a control vector counts
/// as zero and has no direction. Rounding moves a vector by about 1e-15 of that
/// largest one, so any longer vector's direction is off by under 1e-6 rad, well
/// inside [`HODOGRAPH_MARGIN_RAD`]; a shorter one, next to a zero, keeps its
/// stretch for the headings either side to judge.
const HODOGRAPH_FLOOR: f64 = 1e-9;

/// How far outside a stretch that may hold a zero the headings either side are
/// read, as a part of the span: far enough past a zero that rounding does not
/// decide the heading, near enough that no other turn comes between.
const HODOGRAPH_REACH: f64 = 1e-4;

/// Most a curve may turn across a stop and still go on, in radians. The
/// headings either side are read [`HODOGRAPH_REACH`] of a span apart, where a
/// curve that stops and keeps bending smoothly has turned well under this; a
/// corner turns all of its angle in no length at all.
const STOP_TURN_RAD: f64 = 1e-2;

/// Metres of travel under which a stretch that may hold a zero of the
/// derivative is one point: a turn back inside it is shorter than any robot
/// drives. A stretch that may travel further may hide two turns, which the
/// headings either side cancel; its vectors are near zero only beside far
/// longer ones on the same span, a range of speeds no drawn curve has.
const HODOGRAPH_STILL_M: f64 = 1e-3;

/// Pushes onto `out` the stretches of `range` where the polynomial with
/// Bernstein control vectors `control` may vanish, each with its travel: its
/// width times its longest control vector, more than the polynomial's
/// integral over it can reach.
///
/// Halving does not narrow a stretch whose vectors are all within `floor` of
/// zero, as they have no direction to clear it by; it stands as it is.
fn may_vanish(
    control: &[[f64; 2]],
    range: (f64, f64),
    floor: f64,
    depth: u32,
    budget: &mut u32,
    out: &mut Vec<(f64, f64, f64)>,
) {
    if in_open_half_plane(control, floor) {
        return;
    }
    let longest = control
        .iter()
        .map(|c| float::hypot(c[0], c[1]))
        .fold(0.0, f64::max);
    if longest <= floor || depth >= HODOGRAPH_DEPTH || *budget == 0 {
        out.push((range.0, range.1, (range.1 - range.0) * longest));
        return;
    }
    *budget -= 1;
    let (left, right) = halves(control);
    let middle = f64::midpoint(range.0, range.1);
    may_vanish(&left, (range.0, middle), floor, depth + 1, budget, out);
    may_vanish(&right, (middle, range.1), floor, depth + 1, budget, out);
}

/// Whether every vector lies clearly on one side of some line through the
/// origin: their directions leave a gap of more than half a turn by
/// [`HODOGRAPH_MARGIN_RAD`]. A vector within `floor` of zero has no direction
/// and fails it.
fn in_open_half_plane(vectors: &[[f64; 2]], floor: f64) -> bool {
    let mut angles = Vec::with_capacity(vectors.len());
    for v in vectors {
        if float::hypot(v[0], v[1]) <= floor {
            return false;
        }
        angles.push(float::atan2(v[1], v[0]));
    }
    angles.sort_by(f64::total_cmp);
    let (Some(first), Some(last)) = (angles.first(), angles.last()) else {
        return false;
    };
    let wrap = first + std::f64::consts::TAU - last;
    let widest = angles.windows(2).map(|w| w[1] - w[0]).fold(wrap, f64::max);
    widest > std::f64::consts::PI + HODOGRAPH_MARGIN_RAD
}

/// The two halves of a Bernstein polynomial, by de Casteljau at the middle.
fn halves<const D: usize>(control: &[[f64; D]]) -> (Vec<[f64; D]>, Vec<[f64; D]>) {
    let mut work = control.to_vec();
    let mut left = Vec::with_capacity(work.len());
    let mut right = Vec::with_capacity(work.len());
    while let (Some(first), Some(last)) = (work.first().copied(), work.last().copied()) {
        left.push(first);
        right.push(last);
        work = work
            .windows(2)
            .map(|w| std::array::from_fn(|i| f64::midpoint(w[0][i], w[1][i])))
            .collect();
    }
    right.reverse();
    (left, right)
}

/// Within this part of the largest coordinate, control points lie on one line:
/// a few dozen roundings of a coordinate, and a hundred-thousandth of the
/// smallest bend of a curve drawn on purpose.
const LINE_ROUNDING: f64 = 1e-14;

/// An upper bound on the curvature `w²·|N × N'| / |N|³` over a stretch, from
/// the Bernstein control values of `N` and `w` there; `scale` is the unit
/// parameter per stretch parameter, the one `N'` is taken along. Infinite
/// where `N` may vanish.
fn curvature_bound(n: &[[f64; 2]], w: &[[f64; 1]], scale: f64) -> f64 {
    let longest = n
        .iter()
        .fold(0.0, |most: f64, c| most.max(float::hypot(c[0], c[1])));
    if longest.is_nan() {
        return f64::INFINITY;
    }
    if longest <= 0.0 {
        return 0.0;
    }
    // The bound does not change as `N` scales, so it is taken on `N` over its
    // longest vector: neither the cross nor the cube underflows where small
    // weights make `N` tiny.
    let n: Vec<[f64; 2]> = n.iter().map(|c| [c[0] / longest, c[1] / longest]).collect();
    let cross = cross_with_derivative(&n)
        .iter()
        .fold(0.0, |most: f64, c| most.max(c.abs()));
    let shortest = least_length(&n);
    if shortest <= 0.0 {
        return f64::INFINITY;
    }
    let heaviest = w.iter().fold(0.0, |most: f64, c| most.max(c[0]));
    let bound = (heaviest / longest) * heaviest * cross / (scale * float::powi(shortest, 3));
    // An overflow on the way is no bound at all.
    if bound.is_nan() { f64::INFINITY } else { bound }
}

/// A lower bound on the length of a polynomial's values over its stretch: no
/// value reaches less far along the direction of the control vectors' sum
/// than the least of them does. Zero where that does not keep them off the
/// origin.
fn least_length(control: &[[f64; 2]]) -> f64 {
    let sum = control
        .iter()
        .fold([0.0, 0.0], |s, c| [s[0] + c[0], s[1] + c[1]]);
    let size = float::hypot(sum[0], sum[1]);
    if size.is_nan() || size <= 0.0 {
        return 0.0;
    }
    let toward = [sum[0] / size, sum[1] / size];
    control
        .iter()
        .map(|c| float::mul_add(c[0], toward[0], c[1] * toward[1]))
        .fold(f64::INFINITY, f64::min)
        .max(0.0)
}

/// The Bernstein control values of `f × f'` over `f`'s stretch, `f'` taken
/// along the stretch's parameter: the product of two Bernstein polynomials.
fn cross_with_derivative(f: &[[f64; 2]]) -> Vec<f64> {
    let m = f.len().saturating_sub(1);
    if m == 0 {
        return vec![0.0];
    }
    let derivative: Vec<[f64; 2]> = f
        .windows(2)
        .map(|w| {
            [
                small(m) * (w[1][0] - w[0][0]),
                small(m) * (w[1][1] - w[0][1]),
            ]
        })
        .collect();
    let n = m - 1;
    let mut out = vec![0.0; m + n + 1];
    for (i, a) in f.iter().enumerate() {
        for (j, b) in derivative.iter().enumerate() {
            out[i + j] += choose(m, i) * choose(n, j) * float::mul_add(a[0], b[1], -(a[1] * b[0]));
        }
    }
    for (k, value) in out.iter_mut().enumerate() {
        *value /= choose(m + n, k);
    }
    out
}

/// The binomial coefficient `n` over `k`, for the small degrees here.
fn choose(n: usize, k: usize) -> f64 {
    (0..k).fold(1.0, |c, j| c * small(n - j) / small(j + 1))
}

/// Stretches in order, those that touch joined with their travels added.
fn merged(mut stretches: Vec<(f64, f64, f64)>) -> Vec<(f64, f64, f64)> {
    stretches.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(f64, f64, f64)> = Vec::with_capacity(stretches.len());
    for (a, b, travel) in stretches {
        match out.last_mut() {
            Some(last) if a <= last.1 => {
                last.1 = last.1.max(b);
                last.2 += travel;
            }
            _ => out.push((a, b, travel)),
        }
    }
    out
}

/// The Bernstein control vectors over 0..1 of the polynomial through
/// `samples` (parameter, value), of degree one less than their count: the
/// square system solved by elimination with partial pivoting.
fn bernstein_through(samples: &[(f64, [f64; 2])]) -> Vec<[f64; 2]> {
    let n = samples.len();
    let degree = n.saturating_sub(1);
    let choose = |k: usize| (0..k).fold(1.0, |c, j| c * small(degree - j) / small(j + 1));
    let mut rows: Vec<Vec<f64>> = samples
        .iter()
        .map(|&(s, value)| {
            let mut row: Vec<f64> = (0..n)
                .map(|i| {
                    choose(i)
                        * float::powi(s, exponent(i))
                        * float::powi(1.0 - s, exponent(degree - i))
                })
                .collect();
            row.extend(value);
            row
        })
        .collect();
    for col in 0..n {
        let pivot = (col..n)
            .max_by(|&a, &b| rows[a][col].abs().total_cmp(&rows[b][col].abs()))
            .unwrap_or(col);
        rows.swap(col, pivot);
        let head = rows[col][col];
        if head == 0.0 {
            continue;
        }
        let pivot_row = rows[col].clone();
        for (row, values) in rows.iter_mut().enumerate() {
            if row != col {
                let factor = values[col] / head;
                for (value, pivot) in values[col..].iter_mut().zip(&pivot_row[col..]) {
                    *value = float::mul_add(factor, -pivot, *value);
                }
            }
        }
    }
    rows.iter()
        .enumerate()
        .map(|(i, row)| {
            let head = row[i];
            if head == 0.0 {
                [0.0, 0.0]
            } else {
                [row[n] / head, row[n + 1] / head]
            }
        })
        .collect()
}

/// `n` as a power's exponent. Bernstein degrees here are below 2 · [`MAX_DEGREE`].
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "degrees here are single digits"
)]
const fn exponent(n: usize) -> i32 {
    n as i32
}

/// Whether segments `a1`–`a2` and `b1`–`b2` have a point in common.
fn segments_touch(a1: [f64; 2], a2: [f64; 2], b1: [f64; 2], b2: [f64; 2]) -> bool {
    let side = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        float::mul_add(a[0] - o[0], b[1] - o[1], -((a[1] - o[1]) * (b[0] - o[0])))
    };
    let within = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| {
        r[0] >= p[0].min(q[0])
            && r[0] <= p[0].max(q[0])
            && r[1] >= p[1].min(q[1])
            && r[1] <= p[1].max(q[1])
    };
    let eps = crate::LENGTH_EPSILON;
    // Where each end of one segment lies against the line of the other.
    let of_b = (side(a1, a2, b1), side(a1, a2, b2));
    let of_a = (side(b1, b2, a1), side(b1, b2, a2));
    let apart = |x: f64, y: f64| (x > eps && y < -eps) || (x < -eps && y > eps);
    (apart(of_b.0, of_b.1) && apart(of_a.0, of_a.1))
        || (of_b.0.abs() <= eps && within(a1, a2, b1))
        || (of_b.1.abs() <= eps && within(a1, a2, b2))
        || (of_a.0.abs() <= eps && within(b1, b2, a1))
        || (of_a.1.abs() <= eps && within(b1, b2, a2))
}

/// The point at `u` of the B-spline of `degree` over `knots` with control
/// points `ctrl` (homogeneous), by de Boor's algorithm.
fn de_boor(degree: usize, knots: &[f64], ctrl: &[Homogeneous], param: f64) -> Homogeneous {
    let count = ctrl.len();
    if count == 0 {
        return ZERO;
    }
    // The span holding `param`: knots[span] ≤ param < knots[span + 1], the last
    // span for the domain's end.
    let mut span = degree;
    while span + 1 < count && param >= knots[span + 1] {
        span += 1;
    }
    let mut work = [ZERO; MAX_DEGREE + 1];
    for (j, slot) in work.iter_mut().enumerate().take(degree + 1) {
        *slot = ctrl[j + span - degree];
    }
    for r in 1..=degree {
        for j in (r..=degree).rev() {
            let lo = knots[j + span - degree];
            let hi = knots[j + 1 + span - r];
            let alpha = if hi > lo {
                (param - lo) / (hi - lo)
            } else {
                0.0
            };
            let before = work[j - 1];
            for (value, earlier) in work[j].iter_mut().zip(before) {
                *value = float::mul_add(1.0 - alpha, earlier, alpha * *value);
            }
        }
    }
    work[degree]
}

#[cfg(test)]
mod tests;
