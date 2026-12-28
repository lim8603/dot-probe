//! The curve a leg follows when its link is drawn as one, prepared for the control
//! loop. See ADR-096.
//!
//! A [`LegCurve`] is built where the path is built, off the control thread: it
//! samples the link's NURBS once into a polyline with the arc length and the
//! tightest curvature of every piece. The control loop then only reads it: the
//! nearest point, the heading and curvature there and the bends ahead, without
//! allocating. The path's buffer goes back to be freed off the control thread
//! with the curve in it.

use std::sync::Arc;

use probe_math::nurbs::{DEFAULT_POLYLINE_TOLERANCE_M, Nurbs, NurbsError, Sample};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// How far behind the progress last found the nearest point is still looked for,
/// in metres: a robot does not drive back along its curve, and a curve that bends
/// back near itself must not draw it onto its later part.
const BACKTRACK_M: f64 = 0.25;

/// The most a bend of the table may turn as its tightest curvature reads it,
/// curvature times length, radians. A robot crosses a bend no faster than its
/// turn rate over that curvature allows, so it spends at most this over the
/// turn rate on one: a narrow peak is held to the stretch it sits on instead
/// of slowing the robot to a crawl over a whole polyline piece.
const BEND_TURN_RAD: f64 = 0.5;

/// How many times a polyline piece may be halved to bring its bends within
/// [`BEND_TURN_RAD`]. A finite peak is narrowed well within this; a curve that
/// still is not is refused rather than crawled along.
const BEND_SPLIT_DEPTH: u32 = 48;

/// What the heading may turn over a stretch beyond its curvature times its
/// length, radians: the rounding of two headings read apart.
const HEADING_SLACK_RAD: f64 = 1e-6;

/// The share the kernel's tightest curvature may fall short of the true one.
const CURVATURE_SLACK: f64 = 1e-2;

/// A link's curve with what following it needs, shared and never changed once
/// built. Serialised as its NURBS alone; read back, the rest is built again.
#[derive(Clone)]
pub struct LegCurve(Arc<Prepared>);

#[derive(Clone)]
struct Prepared {
    nurbs: Nurbs,
    /// The polyline, from the start to the end, within
    /// [`DEFAULT_POLYLINE_TOLERANCE_M`] of the curve.
    samples: Vec<Sample>,
    /// The curve from start to end in stretches, each with its tightest
    /// curvature: the polyline's pieces, halved where a peak would otherwise
    /// slow a whole piece.
    bends: Vec<Bend>,
    /// How far the heading has turned from the start at each sample, radians,
    /// counter-clockwise positive and not wrapped.
    turned: Vec<f64>,
    /// The signed curvature at the start and at the end, 1/m.
    end_curvatures: (f64, f64),
}

impl Prepared {
    /// Whether every number kept is a finite one.
    fn is_finite(&self) -> bool {
        self.samples
            .iter()
            .all(|p| [p.u, p.x, p.y, p.s].iter().all(|v| v.is_finite()))
            && self
                .bends
                .iter()
                .all(|b| [b.from, b.to, b.k, b.rise].iter().all(|v| v.is_finite()))
            && self.turned.iter().all(|t| t.is_finite())
            && self.end_curvatures.0.is_finite()
            && self.end_curvatures.1.is_finite()
    }
}

/// A stretch of the curve, its tightest unsigned curvature and how fast its
/// curvature changes.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Bend {
    /// Arc length where the stretch starts and ends, metres.
    from: f64,
    to: f64,
    /// 1/m.
    k: f64,
    /// How fast the curvature changes along the stretch at most, 1/m²: from the
    /// tightest curvatures of the stretches either side, over the shorter of the
    /// two lengths, where a robot's turn rate must change as fast at its speed
    /// squared. Not across the curve's ends, whose joins the follower slows into.
    rise: f64,
}

/// The bends of `nurbs` along its polyline `samples`.
///
/// Each piece's tightest curvature is the kernel's true one, not a sample's: a
/// bend where the curve nearly stops peaks over a stretch far narrower than a
/// piece. A piece whose curvature times length exceeds [`BEND_TURN_RAD`] is
/// halved until its halves are within it.
///
/// A smooth curve's heading turns no more over a stretch than its tightest
/// curvature times the stretch's length. One that turns more has a corner its
/// curvature does not show, as where it stops at a knot and leaves it another
/// way, each side straight; that is refused like an infinite curvature.
///
/// # Errors
/// [`LegCurveError::Kink`] where the curvature is infinite, the heading turns
/// more than the curvature allows, or a peak cannot be narrowed within
/// [`BEND_SPLIT_DEPTH`] halvings.
fn bends_along(nurbs: &Nurbs, samples: &[Sample]) -> Result<Vec<Bend>, LegCurveError> {
    let mut bends = Vec::with_capacity(samples.len());
    for pair in samples.windows(2) {
        split_bend(
            nurbs,
            (pair[0].u, pair[1].u),
            (pair[0].s, pair[1].s),
            0,
            &mut bends,
        )?;
    }
    Ok(bends)
}

/// Pushes the bends from parameter `lo` to `hi`, which run from `from` to `to`
/// metres along.
fn split_bend(
    nurbs: &Nurbs,
    (lo, hi): (f64, f64),
    (from, to): (f64, f64),
    depth: u32,
    out: &mut Vec<Bend>,
) -> Result<(), LegCurveError> {
    let (start, end) = (nurbs.at(lo), nurbs.at(hi));
    // The ends as well, so a NaN there is kept: the kernel's maximum would pass
    // over one.
    let k = tightest_of([
        start.curvature.abs(),
        end.curvature.abs(),
        nurbs.max_curvature_between(lo, hi),
    ]);
    if k == f64::INFINITY {
        return Err(LegCurveError::Kink);
    }
    let length = to - from;
    if k.is_nan() || k * length <= BEND_TURN_RAD {
        let turn = crate::kinematics::delta_theta(start.heading, end.heading).abs();
        if turn > k.mul_add(length, HEADING_SLACK_RAD) * (1.0 + CURVATURE_SLACK) {
            return Err(LegCurveError::Kink);
        }
        out.push(Bend {
            from,
            to,
            k,
            rise: 0.0,
        });
        return Ok(());
    }
    let mid = f64::midpoint(lo, hi);
    if depth >= BEND_SPLIT_DEPTH || mid <= lo || mid >= hi {
        return Err(LegCurveError::Kink);
    }
    let half = (from + nurbs.length_between(lo, mid)).clamp(from, to);
    split_bend(nurbs, (lo, mid), (from, half), depth + 1, out)?;
    split_bend(nurbs, (mid, hi), (half, to), depth + 1, out)
}

/// Sets each bend's [`Bend::rise`] from its neighbours: on a curvature that grows
/// or falls steadily, the tightest curvature of a stretch is at one of its ends,
/// so two stretches' differ by the change across the one between their peaks.
fn rises(bends: &mut [Bend]) {
    let between = |a: &Bend, b: &Bend| {
        let length = (a.to - a.from).min(b.to - b.from);
        if length > 0.0 {
            (b.k - a.k).abs() / length
        } else {
            0.0
        }
    };
    for i in 0..bends.len() {
        let before = i
            .checked_sub(1)
            .map_or(0.0, |j| between(&bends[j], &bends[i]));
        let after = bends
            .get(i + 1)
            .map_or(0.0, |next| between(&bends[i], next));
        bends[i].rise = tightest_of([before, after]);
    }
}

/// The largest of `curvatures`, and NaN when any of them is: `f64::max` passes
/// over a NaN, which would hide a bend that could not be computed.
fn tightest_of(curvatures: impl IntoIterator<Item = f64>) -> f64 {
    curvatures.into_iter().fold(0.0, |tightest, k| {
        if tightest.is_nan() || k.is_nan() {
            f64::NAN
        } else {
            tightest.max(k)
        }
    })
}

/// Where a point stands against a curve: at the nearest point of its polyline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OnCurve {
    /// Arc length from the start to the nearest point, metres; past the ends the
    /// first and last pieces run on straight, so it may be negative or longer than
    /// the curve.
    pub s: f64,
    /// Unit vector of the direction of travel there.
    pub ux: f64,
    pub uy: f64,
    /// Signed curvature there, 1/m: positive turns left.
    pub curvature: f64,
    /// Signed distance from the curve, metres: positive on the left of the
    /// direction of travel.
    pub offset: f64,
}

impl LegCurve {
    /// Prepares `nurbs` for following.
    ///
    /// Every number kept is checked to be finite: a curvature that is not would
    /// otherwise be taken for a straight piece and set no speed limit on its bend.
    ///
    /// # Errors
    /// [`LegCurveError::Invalid`] for a curve that is not a valid one,
    /// [`LegCurveError::Kink`] for one that turns where it stops, and
    /// [`LegCurveError::NotComputable`] for one whose points, headings or
    /// curvatures do not come out as finite numbers.
    pub fn new(nurbs: Nurbs) -> Result<Self, LegCurveError> {
        nurbs.validate()?;
        let samples = nurbs.polyline(DEFAULT_POLYLINE_TOLERANCE_M);
        let mut bends = bends_along(&nurbs, &samples)?;
        rises(&mut bends);
        let mut turned = Vec::with_capacity(samples.len());
        let mut heading = nurbs.at(samples[0].u).heading;
        let mut total = 0.0;
        for sample in &samples {
            let next = nurbs.at(sample.u).heading;
            total += crate::kinematics::delta_theta(heading, next);
            heading = next;
            turned.push(total);
        }
        let (u0, u1) = nurbs.domain();
        let end_curvatures = (nurbs.at(u0).curvature, nurbs.at(u1).curvature);
        Self::checked(Prepared {
            nurbs,
            samples,
            bends,
            turned,
            end_curvatures,
        })
    }

    /// `prepared`, when every number it keeps is finite.
    fn checked(prepared: Prepared) -> Result<Self, LegCurveError> {
        if !prepared.is_finite() {
            return Err(LegCurveError::NotComputable);
        }
        Ok(Self(Arc::new(prepared)))
    }

    /// The curve as drawn.
    #[must_use]
    pub fn nurbs(&self) -> &Nurbs {
        &self.0.nurbs
    }

    /// The curve's length along its polyline, metres.
    #[must_use]
    pub fn length(&self) -> f64 {
        self.0.samples.last().map_or(0.0, |s| s.s)
    }

    /// The heading the curve leaves its start with, radians.
    #[must_use]
    pub fn start_heading(&self) -> f64 {
        self.0.nurbs.start_heading()
    }

    /// The heading the curve arrives at its end with, radians.
    #[must_use]
    pub fn end_heading(&self) -> f64 {
        self.0.nurbs.end_heading()
    }

    /// The curve's end.
    #[must_use]
    pub fn end(&self) -> [f64; 2] {
        self.0.nurbs.end()
    }

    /// The signed curvature where the curve starts and where it ends, 1/m.
    #[must_use]
    pub fn end_curvatures(&self) -> (f64, f64) {
        self.0.end_curvatures
    }

    /// The tightest unsigned curvature anywhere on the curve, 1/m.
    #[must_use]
    pub fn tightest(&self) -> f64 {
        self.0.bends.iter().map(|b| b.k).fold(0.0, f64::max)
    }

    /// How far the heading has turned from the start `s` metres along, radians,
    /// counter-clockwise positive and not wrapped; held at the ends past them.
    /// Allocates nothing.
    #[must_use]
    pub fn turned_at(&self, s: f64) -> f64 {
        let samples = &self.0.samples;
        let turned = &self.0.turned;
        let next = samples.partition_point(|sample| sample.s <= s);
        if next == 0 {
            return turned[0];
        }
        if next == samples.len() {
            return turned[next - 1];
        }
        let (lo, hi) = (samples[next - 1].s, samples[next].s);
        let share = if hi > lo { (s - lo) / (hi - lo) } else { 0.0 };
        share.mul_add(turned[next] - turned[next - 1], turned[next - 1])
    }

    /// Where `(x, y)` stands against the curve, looking no farther back than a
    /// little behind `from_s`, the progress last found. Allocates nothing.
    #[must_use]
    pub fn locate(&self, x: f64, y: f64, from_s: f64) -> OnCurve {
        let samples = &self.0.samples;
        let last = samples.len().saturating_sub(2);
        // The nearest piece, its index, and how far along it the point projects.
        let mut best = (f64::INFINITY, 0, 0.0);
        for (piece, pair) in samples.windows(2).enumerate() {
            // The last piece always counts: a robot past the end is still beside it.
            if piece != last && pair[1].s < from_s - BACKTRACK_M {
                continue;
            }
            let (dx, dy) = (pair[1].x - pair[0].x, pair[1].y - pair[0].y);
            let length_sq = dx.mul_add(dx, dy * dy);
            if length_sq <= 0.0 {
                continue;
            }
            let along = (x - pair[0].x).mul_add(dx, (y - pair[0].y) * dy) / length_sq;
            let share = along.clamp(0.0, 1.0);
            let distance =
                (x - share.mul_add(dx, pair[0].x)).hypot(y - share.mul_add(dy, pair[0].y));
            if distance < best.0 {
                best = (distance, piece, along);
            }
        }
        let (_, piece, along) = best;
        let (first, second) = (samples[piece], samples[piece + 1]);
        // Short of the start or past the end the curve runs on straight along its
        // own tangent there, not its first or last chord.
        let beyond = if piece == 0 && along < 0.0 {
            Some((first, self.0.nurbs.start_heading()))
        } else if piece == last && along > 1.0 {
            Some((second, self.0.nurbs.end_heading()))
        } else {
            None
        };
        if let Some((end, heading)) = beyond {
            let (ux, uy) = (heading.cos(), heading.sin());
            let (rx, ry) = (x - end.x, y - end.y);
            return OnCurve {
                s: rx.mul_add(ux, ry.mul_add(uy, end.s)),
                ux,
                uy,
                curvature: 0.0,
                offset: ux.mul_add(ry, -(uy * rx)),
            };
        }
        let share = along.clamp(0.0, 1.0);
        let point = self.0.nurbs.at(share.mul_add(second.u - first.u, first.u));
        let (ux, uy) = (point.heading.cos(), point.heading.sin());
        let px = share.mul_add(second.x - first.x, first.x);
        let py = share.mul_add(second.y - first.y, first.y);
        OnCurve {
            s: share.mul_add(second.s - first.s, first.s),
            ux,
            uy,
            curvature: point.curvature,
            offset: ux.mul_add(y - py, -(uy * (x - px))),
        }
    }

    /// The stretches of the curve from `from_s` on: the arc length each starts
    /// at and its tightest curvature, for the speed its bends allow.
    pub fn bends_from(&self, from_s: f64) -> impl Iterator<Item = (f64, f64)> + '_ {
        self.0
            .bends
            .iter()
            .filter(move |b| b.to > from_s)
            .map(move |b| (b.from.max(from_s), b.k))
    }

    /// The stretches of the curve from `from_s` on, each as where it starts and
    /// ends, metres along, its tightest curvature and how fast its curvature
    /// changes at most (1/m²): what slowing down across them allows. Contiguous,
    /// the first cut at `from_s`.
    pub fn stretches_from(&self, from_s: f64) -> impl Iterator<Item = Stretch> + '_ {
        self.0
            .bends
            .iter()
            .filter(move |b| b.to > from_s)
            .map(move |b| Stretch {
                from: b.from.max(from_s),
                to: b.to,
                k: b.k,
                rise: b.rise,
            })
    }
}

/// A stretch of a curve as the follower reads it ([`LegCurve::stretches_from`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stretch {
    /// Arc length where it starts and ends, metres.
    pub from: f64,
    pub to: f64,
    /// Its tightest unsigned curvature, 1/m.
    pub k: f64,
    /// How fast its curvature changes at most, 1/m².
    pub rise: f64,
}

/// Why a link's curve is not one a robot follows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LegCurveError {
    /// The curve is not a valid one.
    Invalid(NurbsError),
    /// The curve turns where it stops: its curvature is infinite there, or
    /// peaks so sharply that the bend cannot be held to a stretch short enough
    /// to cross at the turn rate. A robot would stand there; the link wants a
    /// node, where it turns on the spot as the layout allows.
    Kink,
    /// The curve is valid, but its points, headings or curvatures do not come out
    /// as finite numbers. The kernel's own checks on the knots are meant to keep
    /// this from happening; this is the robot's line behind them.
    NotComputable,
}

impl From<NurbsError> for LegCurveError {
    fn from(error: NurbsError) -> Self {
        Self::Invalid(error)
    }
}

impl std::fmt::Display for LegCurveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(error) => error.fmt(f),
            Self::Kink => f.write_str("the curve turns where it stops"),
            Self::NotComputable => {
                f.write_str("the curve's bends do not compute as finite numbers over its knots")
            }
        }
    }
}

impl std::error::Error for LegCurveError {}

impl std::fmt::Debug for LegCurve {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("LegCurve").field(&self.0.nurbs).finish()
    }
}

impl PartialEq for LegCurve {
    fn eq(&self, other: &Self) -> bool {
        self.0.nurbs == other.0.nurbs
    }
}

impl Serialize for LegCurve {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.nurbs.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for LegCurve {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let nurbs = Nurbs::deserialize(deserializer)?;
        Self::new(nurbs).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests;
