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
    /// The tightest unsigned curvature of each piece, 1/m: of its two ends and its
    /// middle, so a bend between two vertices is not missed. One fewer than the
    /// samples.
    bends: Vec<f64>,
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
            && self.bends.iter().all(|k| k.is_finite())
            && self.turned.iter().all(|t| t.is_finite())
            && self.end_curvatures.0.is_finite()
            && self.end_curvatures.1.is_finite()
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
    /// [`LegCurveError::Invalid`] for a curve that is not a valid one, and
    /// [`LegCurveError::NotComputable`] for one whose points, headings or
    /// curvatures do not come out as finite numbers.
    pub fn new(nurbs: Nurbs) -> Result<Self, LegCurveError> {
        nurbs.validate()?;
        let samples = nurbs.polyline(DEFAULT_POLYLINE_TOLERANCE_M);
        let bends = samples
            .windows(2)
            .map(|pair| {
                let mid = f64::midpoint(pair[0].u, pair[1].u);
                tightest_of(
                    [pair[0].u, mid, pair[1].u]
                        .iter()
                        .map(|&u| nurbs.at(u).curvature.abs()),
                )
            })
            .collect();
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
        self.0.bends.iter().copied().fold(0.0, f64::max)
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

    /// The pieces of the curve from `from_s` on: the arc length each starts at
    /// and its tightest curvature, for the speed its bends allow.
    pub fn bends_from(&self, from_s: f64) -> impl Iterator<Item = (f64, f64)> + '_ {
        self.0
            .samples
            .windows(2)
            .zip(&self.0.bends)
            .filter(move |(pair, _)| pair[1].s > from_s)
            .map(move |(pair, &k)| (pair[0].s.max(from_s), k))
    }
}

/// Why a link's curve is not one a robot follows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LegCurveError {
    /// The curve is not a valid one.
    Invalid(NurbsError),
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
