//! The corners of a path rounded off for a robot that cannot turn on the spot.
//!
//! A single-steer robot whose wheel steers short of across turns no tighter than
//! its corner radius `R` ([`RobotRuntimeConfig::corner_radius`]). Where two
//! straight legs meet at a node at an angle `θ`, it rounds the corner off: it
//! leaves the leg in `R·tan(θ/2)` short of the node and joins the leg out as far
//! past it, as the promotion gate's turning radius check lays the links out for.
//! The path is rounded where it is built, off the control thread: the follower
//! then drives the rounding as a curve like any other. See ADR-096.
//!
//! [`RobotRuntimeConfig::corner_radius`]: crate::runtime::RobotRuntimeConfig::corner_radius

use probe_math::nurbs::Nurbs;
use thiserror::Error;

use crate::curve::LegCurve;
use crate::path_follower::TURN_HEADROOM;
use crate::types::{Leg, Waypoint};

/// Below this turn at a node, radians, the robot steers through without a
/// rounding.
const STRAIGHT_ON_RAD: f64 = 1e-3;

/// A path with its corners rounded off.
#[derive(Debug, Clone)]
pub struct Rounded {
    pub waypoints: Vec<Waypoint>,
    /// For each waypoint, the index of the one in the path it was built from that
    /// it stands for: a corner's start stands for its node, and the end of the
    /// rounding for the node after, which the robot then drives to.
    pub origin: Vec<usize>,
}

/// Why a path cannot be rounded off for the robot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum CornerRefusal {
    /// The legs either side of the corner at this waypoint are too short to
    /// round it off at the robot's corner radius, or turn back on themselves.
    #[error("the corner at waypoint {0} is too tight to round off")]
    TooTight(usize),
    /// The leg to this waypoint curves tighter than the robot turns.
    #[error("the curve to waypoint {0} bends tighter than the robot turns")]
    CurveTooTight(usize),
}

/// `path` with its corners rounded off at no less than `radius` (m).
///
/// A corner is rounded where a straight leg that is not precise meets another
/// such leg: at the widest radius its legs leave room for, from
/// `radius / TURN_HEADROOM` with a transition into it, so the robot keeps
/// steering left to bring itself back onto the line, down to `radius` as an
/// exact arc. A corner at the first waypoint is rounded only when the waypoint
/// names where its leg starts ([`Waypoint::from`]), as for a robot standing on
/// the link to it: otherwise the robot drives to it from wherever it stands, and
/// a turn there is the follower's to refuse.
///
/// # Errors
/// [`CornerRefusal`] for a corner its legs leave too little room to round, or a
/// curve tighter than `radius`.
pub fn round_corners(path: &[Waypoint], radius: f64) -> Result<Rounded, CornerRefusal> {
    for (i, wp) in path.iter().enumerate() {
        if wp
            .curve
            .as_ref()
            .is_some_and(|c| c.tightest() * radius > 1.0 + 1e-9)
        {
            return Err(CornerRefusal::CurveTooTight(i));
        }
    }
    let mut waypoints = Vec::with_capacity(path.len() * 2);
    let mut origin = Vec::with_capacity(path.len() * 2);
    // How much of the leg into the next corner the corner before it took, m.
    let mut taken = 0.0;
    for (i, wp) in path.iter().enumerate() {
        let (Some(_), Some(before)) = (turn_at(path, i), leg_start(path, i)) else {
            waypoints.push(wp.clone());
            origin.push(i);
            taken = 0.0;
            continue;
        };
        let next = &path[i + 1];
        let (into, into_m) = direction(before, (wp.x, wp.y));
        let (out, out_m) = direction((wp.x, wp.y), (next.x, next.y));
        // The corner at the leg out's end keeps the least it needs of it.
        let ahead = turn_at(path, i + 1).map_or(0.0, |t| radius * (t.abs() / 2.0).tan());
        let room = (into_m - taken).min(out_m - ahead);
        let wide = radius / TURN_HEADROOM;
        let rounding = [(wide, wide / 2.0), (wide, 0.0), (radius, 0.0)]
            .into_iter()
            .filter_map(|(r, transition)| {
                Nurbs::rounded_corner([wp.x, wp.y], into, out, r, transition)
            })
            .find(|rounded| rounded.setback <= room)
            .ok_or(CornerRefusal::TooTight(i))?;
        let curve = LegCurve::new(rounding.curve).map_err(|_| CornerRefusal::TooTight(i))?;
        let (ux, uy) = (into.cos(), into.sin());
        let start = Waypoint {
            x: rounding.setback.mul_add(-ux, wp.x),
            y: rounding.setback.mul_add(-uy, wp.y),
            theta: None,
            ..wp.clone()
        };
        let [ex, ey] = curve.end();
        let along = Leg {
            turn_at_start: false,
            ..next.leg
        };
        waypoints.push(start);
        origin.push(i);
        waypoints.push(Waypoint::new(ex, ey).with_leg(along).with_curve(curve));
        origin.push(i + 1);
        taken = rounding.setback;
    }
    Ok(Rounded { waypoints, origin })
}

/// The turn at `path[i]` where it is a corner to round off: between two straight
/// legs, at a waypoint whose leg in starts at a known point
/// ([`leg_start`]), by more than [`STRAIGHT_ON_RAD`].
fn turn_at(path: &[Waypoint], i: usize) -> Option<f64> {
    let (before, wp, next) = (leg_start(path, i)?, path.get(i)?, path.get(i + 1)?);
    if !straight(wp) || !straight(next) {
        return None;
    }
    let turn = crate::kinematics::delta_theta(
        direction(before, (wp.x, wp.y)).0,
        direction((wp.x, wp.y), (next.x, next.y)).0,
    );
    (turn.abs() > STRAIGHT_ON_RAD).then_some(turn)
}

/// Where the leg to `path[i]` starts: the waypoint before it, or for the first
/// the start it names. `None` for a first leg that starts wherever the robot
/// stands.
fn leg_start(path: &[Waypoint], i: usize) -> Option<(f64, f64)> {
    match i.checked_sub(1) {
        Some(before) => path.get(before).map(|wp| (wp.x, wp.y)),
        None => path.first()?.from,
    }
}

/// Whether the leg to `wp` is a straight one the robot may round off at its end.
fn straight(wp: &Waypoint) -> bool {
    wp.curve.is_none() && !wp.leg.precise
}

/// The heading from `a` to `b` and how far apart they are.
fn direction(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    (dy.atan2(dx), dx.hypot(dy))
}

#[cfg(test)]
mod tests;
