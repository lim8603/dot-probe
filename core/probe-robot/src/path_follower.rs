use std::cell::Cell;

use crate::curve::{LegCurve, Stretch};
use crate::kinematics;
use crate::motion;
use crate::types::{Attitude, DriveProfile, KinematicsModel, VelocityCommand, Waypoint};
use crate::vibration_band::out_of_bands;
use probe_motion::drive_limits::VibrationBand;

/// Path follower — waypoint-following motion controller.
///
/// This is *path following*, not path planning. It receives a
/// pre-computed waypoint list (typically from a `NavigationPort` global
/// planner such as A*) and generates velocity commands to follow them
/// sequentially.
///
/// For Mecanum robots, the follower exploits omnidirectional movement:
/// it can strafe laterally instead of always turning first.
///
/// A leg with an [`Attitude`] is followed as a straight line with the heading
/// the rule gives ([`Leg`](crate::types::Leg)): the robot turns on the spot only at the start of the
/// leg, then holds the heading while a distance-error term pulls it back onto
/// the line. A differential robot drives such a leg forward or backward; an
/// omnidirectional one in any direction. Docking legs and the attitude a path
/// network's links carry share this one mode. See ADR-089.
///
/// A leg along a curve ([`Waypoint::curve`]) is followed the same way with the
/// curve in the line's place: the distance left is the arc length, the pull
/// back is along the curve's normal, a tangent heading turns with the curve, and
/// the turn rate is fed forward from the curvature. Its bends are driven no
/// faster than the lateral acceleration allowed, and slowed into ahead like a
/// slower leg. See ADR-096.
///
/// Dynamic obstacle avoidance and local re-planning are the responsibility
/// of `NavigationPort` implementations (e.g. MPPI under
/// `plugins/strategies/navigations/`). This module only handles the kinematics-aware
/// waypoint following layer.
///
/// The robot may not stray from a leg: farther from it, or heading further off
/// it, than its [`LegDeviation`] allows, the path is dropped with
/// [`LegFault::Deviated`]. That holds on every leg, except while the navigation
/// strategy steers round an obstacle and back ([`PathFollower::set_avoiding`]).
/// Without limits the robot does not watch for it.
///
/// Nothing here allocates once a path is set, so the control thread can run it.
#[derive(Debug)]
pub struct PathFollower {
    waypoints: Vec<Waypoint>,
    current_index: usize,
    kinematics: KinematicsModel,
    /// Arrival threshold (meters) for a waypoint that names none of its own.
    /// Default: 0.15.
    pub arrival_threshold: f64,
    /// Heading arrival threshold (radians). Default: 0.1 (~5.7°).
    pub heading_threshold: f64,
    /// Maximum linear velocity (m/s).
    pub max_linear: f64,
    /// Maximum angular velocity (rad/s).
    pub max_angular: f64,
    /// Angular proportional gain for non-holonomic control. Default: 2.0.
    pub angular_gain: f64,
    /// Gentle heading gain for Mecanum facing control. Default: 0.5.
    pub gentle_heading_gain: f64,
    /// Drive profile for arrival deceleration. When `Some`, the follower
    /// caps velocity using physics-based arrival deceleration.
    arrival_profile: Option<DriveProfile>,
    /// How the robot slows down: a leg slower than the one driven is slowed into at
    /// this rate, so the robot is down to its limit as it begins. `None` slows only
    /// once the slower leg has begun.
    slow_down: Option<SlowDown>,
    /// How fast the deceleration builds up, m/s³; infinite when it comes at once.
    slow_jerk: f64,
    /// How fast the robot's speed along its way changes as this cycle begins,
    /// m/s²; negative slowing down.
    slow_accel: f64,
    /// The step the last command was planned as, under a jerk: the speed, m/s,
    /// and the acceleration, m/s², to reach it at. See [`Self::planned_step`].
    planned: Cell<Option<(f64, f64)>>,
    /// The last command's limit but for the points ahead that planned its step,
    /// m/s. See [`Self::planned_step`].
    ceiling: Cell<f64>,
    /// The limit, m/s, of the point ahead that planned the last command's step.
    /// See [`Self::planned_goal`].
    goal: Cell<f64>,
    /// The speed bands the load shakes in, sorted low to high and apart. See
    /// [`Self::set_bands`].
    bands: Vec<VibrationBand>,
    /// The low end, m/s, of the lowest band the last command found a robot
    /// crossing up could not come back down from in time. See
    /// [`Self::band_blocked`].
    band_blocked: Cell<f64>,
    /// The speed, m/s, the last command's bound on a bend levels off at. See
    /// [`Self::levels_off_at`].
    levels_off: Cell<f64>,
    /// The fastest, m/s, the points ahead let the robot drive a period on as of the
    /// last command. See [`Self::braking_top`].
    braking_top: Cell<f64>,
    /// Whether the last command found a point ahead no step the jerk allows lands
    /// on, and how many commands have. See [`Self::braking_overruns`].
    overran: Cell<bool>,
    overruns: Cell<u64>,
    tuning: LegTuning,
    /// Where the current leg starts: the previous waypoint, or where the robot
    /// stood on the first cycle of the path. `None` until that cycle.
    origin: Option<(f64, f64)>,
    /// The robot has taken the current leg's heading.
    aligned: bool,
    /// How fast the robot turns as this cycle begins, rad/s, and whether it
    /// stands. See [`Self::set_turn_now`].
    turn_now: (f64, bool),
    /// Why the current leg cannot be driven, once found. The follower then
    /// commands no motion until a new path is set.
    fault: Option<PathFault>,
    /// The robot steers round an obstacle and back, off its legs by design.
    avoiding: bool,
    /// How far along the current leg's curve the robot was last found (m), where
    /// the nearest point is looked for next.
    progress_s: f64,
    /// What the motion envelope allows of the model's lateral acceleration this
    /// cycle (m/s²).
    lateral_cap: f64,
    /// The lateral acceleration a load holds the robot to this cycle (m/s²); see
    /// [`Self::set_lateral_hold`]. Infinite until set.
    lateral_hold: f64,
    /// The fastest the robot may drive this cycle beside [`Self::max_linear`]
    /// (m/s); infinite until set.
    speed_cap: f64,
    /// How fast the robot's turn rate may change this cycle (rad/s²); infinite
    /// until set, turning into a bend where it begins.
    turn_rate: f64,
    /// How fast the robot's turn rate may change whatever its speed (rad/s²), and
    /// the lateral jerk a load holds it to (m/s³); see [`Self::set_turn_reach`].
    /// `None` until set: the bends' limits take [`Self::turn_rate`] as it is.
    turn_reach: Option<(f64, f64)>,
    /// The fastest the robot may turn this cycle beside [`Self::max_angular`]
    /// (rad/s); infinite until set.
    turn_speed: f64,
    /// How fast the robot moves as this cycle begins (m/s); infinite until set.
    speed_now: f64,
    /// How much faster than the robot's centre its outer wheel runs per rad/s of
    /// turn (m); see [`Self::set_wheel_lever`].
    wheel_lever: f64,
    /// The robot can turn on the spot; see [`Self::set_pivots`].
    pivots: bool,
    /// How fast the robot's velocity may change along either axis this cycle
    /// (m/s²); see [`Self::set_slide_rate`]. Infinite until set.
    slide_rate: f64,
    /// How fast the turn of the robot's velocity may change sliding round a bend
    /// (rad/s²) where its way of travel is held; see [`Self::set_slide_turn`].
    /// `None` until set.
    slide_turn: Option<f64>,
    /// The robot's velocity as this cycle begins, in its own frame (m/s); `None`
    /// until set. See [`Self::set_velocity_now`].
    velocity_now: Option<(f64, f64)>,
    /// How many of the path's waypoints, from its first, the robot may drive to;
    /// `None` = all of them. See [`Self::set_released`].
    released: Option<usize>,
}

/// The speed, m/s, below which a sliding robot's way of travel is not turned at a
/// rate but sent as wanted: standing or nearly, it has no way to turn from.
const SLIDE_MIN_MPS: f64 = 0.005;

/// The precise position on a node, m: a robot this close to its centre stands on
/// it. Where a robot stands at a node to turn or end there, it comes to within
/// [`LegTuning::node_stop_m`] of the centre, which may be no farther than this.
/// See ADR-107.
pub const NODE_PRECISE_M: f64 = 0.05;

/// The model's settings for legs with an attitude rule, and how far the robot
/// may stray from any leg.
///
/// The defaults (slow inside the last 0.25 m, a 0.5° alignment before entering,
/// a 5° check before leaving without a turn) are starting points to measure
/// each model against. See ADR-089.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LegTuning {
    /// A turn on the spot at the start of a precise leg ends inside this heading
    /// error (rad), as does one that finishes a turn broken off.
    pub align_rad: f64,
    /// Without a turn allowed, a leg starts only inside this heading error (rad),
    /// and a turn on the spot at the start of a leg that is not precise ends inside
    /// it.
    /// A differential robot also steers at most this far off a leg's line to
    /// close on it, so near equipment its heading never swings wider; its
    /// fixed-heading leg must therefore start inside this angle of the line.
    pub depart_rad: f64,
    /// A precise leg slows to [`Self::creep_mps`] this far from its end (m).
    pub approach_zone_m: f64,
    /// Speed inside the approach zone (m/s).
    pub creep_mps: f64,
    /// Lowest speed of a precise approach, so the last millimetres take bounded
    /// time (m/s).
    pub settle_mps: f64,
    /// A precise leg ends this close to its end, measured along the leg (m).
    pub stop_m: f64,
    /// How close to a node's centre a leg that is not precise ends where the robot
    /// stands at the node, to turn on the spot onto the next leg or at the path's
    /// end (m), in place of the node's arrival distance. A turn on the spot is
    /// clear of the neighbours only at the centre, the place the node spacing
    /// keeps clear, and the next work finds the robot there. No farther than the
    /// precise position, [`NODE_PRECISE_M`]. See ADR-107.
    pub node_stop_m: f64,
    /// A precise leg that reaches its end farther than this off its line or past
    /// its end (m), or with its heading off by more than [`Self::align_rad`], has
    /// missed: the path fails rather than complete, since the robot does not
    /// correct inside the equipment. Short of the end it is bounded by
    /// [`Self::stop_m`] already.
    pub arrive_offset_m: f64,
    /// How fast the robot closes on the leg's line (1/s): an omnidirectional
    /// robot moves sideways at `line_gain · offset`, a differential one steers
    /// `atan(line_gain · offset / speed)` toward the line. Dividing by the speed
    /// makes the approach the same at any speed, so the robot closes on the
    /// line within a distance that shrinks as it slows. Below
    /// [`Self::creep_mps`] the steering is scaled by the creep speed instead, so
    /// a robot about to stop does not turn off its heading for a millimetre.
    /// With [`PathFollower::angular_gain`] `g` the approach is critically damped
    /// at `g / 4` and damped 0.7 at `g / 2`.
    pub line_gain: f64,
    /// How far the robot may stray from a leg; `None` until the fleet sets them.
    pub deviation: Option<LegDeviation>,
    /// The lateral acceleration the model drives its curves at (m/s²): a bend of
    /// curvature `k` is driven no faster than `√(a / k)`, narrower still where the
    /// motion envelope says so. `None` for a model that drives no curve: a leg
    /// along one is refused ([`LegFault::Curve`]). See ADR-096.
    pub curve_lateral_accel: Option<f64>,
    /// How far inside a bend the robot may run where its curvature changes at a
    /// join (m). A robot cannot change its turn rate at once: it turns in ahead
    /// of the join and out after it, over the length its angular acceleration
    /// needs, and so runs inside the bend there. A join is entered no faster than
    /// keeps that within this.
    pub join_offset_m: f64,
}

/// How far a robot may stray from the leg it drives before it has left it. The
/// fleet sets them from the robot's model in the Solution, not the robot's own
/// configuration. See ADR-088 and ADR-085.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LegDeviation {
    /// A robot farther than this from both the leg as drawn and the line it holds
    /// has left the leg (m). Wider than a node's arrival radius: a leg starts
    /// where the robot reached the last one.
    pub line_m: f64,
    /// A robot aligned on a leg with an attitude rule that heads further off it
    /// than this has left the leg (rad). Wider than [`LegTuning::depart_rad`], which
    /// the steering toward the line may take. A leg without a rule sets no
    /// heading: the robot turns toward its end however it starts.
    pub heading_rad: f64,
}

impl LegTuning {
    /// Whether a robot of `kinematics` can drive straight from `from` to `to`
    /// holding `heading` the whole way.
    ///
    /// An omnidirectional robot moves any way it faces. A robot that travels only
    /// along its heading can drive the leg forward or backward, and steers at most
    /// [`Self::depart_rad`] off the line to close on it, so the line may lie no
    /// wider than that from the heading. An end that lies off the heading's axis
    /// by no more than [`Self::arrive_offset_m`] is reached as well, as the leg's
    /// arrival allows that offset: a robot that stopped a few millimetres beside
    /// where it docks has no direction to read from so short a leg. A leg with no
    /// length is driven by turning where the robot stands. See ADR-089.
    #[must_use]
    pub fn holds_heading(
        &self,
        kinematics: KinematicsModel,
        from: (f64, f64),
        to: (f64, f64),
        heading: f64,
    ) -> bool {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        if kinematics == KinematicsModel::Mecanum || dx.hypot(dy) < MIN_LEG_M {
            return true;
        }
        let off_axis = kinematics::delta_theta(heading, dy.atan2(dx)).sin().abs();
        off_axis <= self.depart_rad.sin() || dx.hypot(dy) * off_axis <= self.arrive_offset_m
    }
}

impl Default for LegTuning {
    fn default() -> Self {
        Self {
            align_rad: 0.5_f64.to_radians(),
            depart_rad: 5.0_f64.to_radians(),
            approach_zone_m: 0.25,
            creep_mps: 0.05,
            settle_mps: 0.01,
            stop_m: 0.002,
            node_stop_m: 0.01,
            arrive_offset_m: 0.005,
            line_gain: 1.0,
            deviation: None,
            curve_lateral_accel: None,
            join_offset_m: 0.01,
        }
    }
}

/// A leg the robot cannot drive, and which one (0-based).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("leg {leg}: {fault}")]
pub struct PathFault {
    pub leg: usize,
    pub fault: LegFault,
}

/// Why a leg cannot be driven.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum LegFault {
    /// The robot's kinematics cannot travel the leg with the heading the rule
    /// gives, such as a differential robot sideways.
    #[error("the kinematics cannot hold this heading along the leg")]
    Kinematics,
    /// The heading at the leg's start is off by more than the departure
    /// tolerance and no turn is allowed there.
    #[error("the heading at the start is off and no turn is allowed there")]
    NoTurn,
    /// A precise leg reached its end off its line or its heading by more than
    /// the tolerance.
    #[error("the precise leg ended off its line or heading")]
    Missed,
    /// The robot strayed from the leg while driving it, farther or heading further
    /// off than the model allows.
    #[error("the robot strayed from the leg")]
    Deviated,
    /// The robot came to the end of a leg it stands at, the path's or one it turns
    /// after, farther from the node than the node's arrival distance: beside it, or
    /// past it.
    #[error("the leg ended away from its node")]
    Aside,
    /// A leg along a curve the robot cannot drive: a precise one, since no robot
    /// stops to the millimetre on a bend, or any for a model that sets no lateral
    /// limit to slow for its bends.
    #[error("the robot cannot drive this curve")]
    Curve,
}

/// How the robot slows down into a slower leg ahead. See
/// [`PathFollower::set_slow_down`].
#[derive(Debug, Clone, Copy)]
struct SlowDown {
    /// m/s², not negative.
    decel: f64,
    /// How often the robot's speed is set, s, not negative.
    period_s: f64,
    /// How fast the deceleration itself builds up and dies away, m/s³; infinite when
    /// it comes at once.
    jerk: f64,
    /// How fast the robot's speed along its way changes as it begins, m/s²;
    /// negative slowing down.
    accel: f64,
}

/// How a point ahead holds the robot this period under a jerk. See
/// [`SlowDown::braking`].
#[derive(Debug, Clone, Copy, PartialEq)]
enum Braking {
    /// The point holds nothing back: whatever the shaper does this period, the
    /// robot can still come down onto its limit there.
    Free,
    /// The robot is to drive at this speed, m/s, a period on: the step that
    /// holds its acceleration highest and still lands on the limit.
    Step(f64),
    /// No step the jerk allows lands on the limit, the point having come too
    /// late, but this one does, m/s a period on: the one past the jerk least.
    Forced(f64),
    /// Not even the whole deceleration lands on the limit.
    Overrun,
}

impl SlowDown {
    /// How fast the robot is speeding up as it begins, m/s², not negative.
    fn rising(self) -> f64 {
        self.accel.max(0.0)
    }

    /// The rate the way ahead is slowed down over, m/s²: all of [`Self::decel`]
    /// when the deceleration comes at once, [`SLOW_HEADROOM`] of it under a jerk.
    fn planned(self) -> f64 {
        if self.jerk.is_finite() {
            SLOW_HEADROOM * self.decel
        } else {
            self.decel
        }
    }

    /// The speed, m/s, a robot moving at `speed` reaches a period on with its
    /// acceleration raised as far as the jerk allows: the most a tick the braking
    /// curve leaves free lets it gain.
    fn free_step(self, speed: f64) -> f64 {
        (0.5 * self.jerk)
            .mul_add(self.period_s, self.accel)
            .mul_add(self.period_s, speed)
            .max(0.0)
    }

    /// The fastest the robot may drive toward a point limited to `limit`, m/s,
    /// where `room` is the room it has to slow down in on the way there: the rate
    /// each stretch allows times its length, summed, m²/s² ([`Room`]). It holds `v`
    /// for a period at `rate_here`, the rate where it stands, then slows, so
    /// `v·T·r + (v² − limit²) / 2 ≤ room`, solved for `v`; at one rate `a` all the
    /// way, `v·T + (v² − limit²) / 2a ≤ d`. Without the period, the speed set from
    /// where the robot stood falls a little faster each period than the shaper can
    /// follow, and the robot reaches the point over its limit. With no room, at or
    /// past the point, the limit.
    ///
    /// With a jerk `j` the deceleration builds up to `a` and dies away again on the
    /// way down, which takes `(v + limit)·a / 2j` more than slowing at `a` all along;
    /// a slowdown too short to reach `a` takes less, so this is never short. That
    /// is counted at `rate_here` as well: `v·T·r + (v + limit)·r² / 2j + (v² −
    /// limit²) / 2 ≤ room`. Uncounted, a robot with a gentle jerk reaches a bend or a
    /// stop well over its limit. See ADR-099.
    ///
    /// A robot speeding up at `c` under a jerk first lets that acceleration die
    /// away, over `c / j` more, gaining up to `c·T + c² / 2j` on the way: it begins
    /// to slow from that much faster, having driven at no more than that for the
    /// period and the unwinding both. So the speed it slows from is found for the
    /// longer delay, and the speed it may drive at now is that less the gain.
    /// Uncounted, a robot still speeding up on the way to a stop reaches it several
    /// tenths of a metre per second over the speed it was to stop from.
    fn within(self, limit: f64, room: f64, rate_here: f64) -> f64 {
        if room <= 0.0 {
            return limit;
        }
        if !self.decel.is_finite() || !room.is_finite() {
            return f64::INFINITY;
        }
        let (ramp, unwind, gain) = if self.jerk.is_finite() && self.jerk > 0.0 {
            let rising = self.rising();
            let unwind = rising / self.jerk;
            (
                rate_here * rate_here / (2.0 * self.jerk),
                unwind,
                rising.mul_add(self.period_s, rising * unwind / 2.0),
            )
        } else {
            (0.0, 0.0, 0.0)
        };
        let late = rate_here.mul_add(self.period_s + unwind, ramp);
        let reach = limit.mul_add(limit - 2.0 * ramp, 2.0 * room);
        (late.mul_add(late, reach).max(0.0).sqrt() - late - gain).max(limit)
    }

    /// How a point limited to `limit`, m/s, `room` ahead ([`Room`]) holds a robot
    /// moving at `speed`, m/s, at [`Self::accel`], under a finite jerk.
    ///
    /// [`Self::within`] gives the speed from which a slowdown begun afresh lands on
    /// the limit; a robot already slowing down, or speeding up, is in another
    /// state, and a shaper following that speed overshoots it and catches up, or
    /// lands on it and drops its deceleration in one period. Here the robot's own
    /// state is counted: of the accelerations the jerk lets it reach a period on,
    /// `a + jT`, `a` and `a − jT` (no lower than [`Self::decel`]), the highest from
    /// whose state a period on the robot can still come down onto the limit with
    /// its acceleration dying away there ([`landing`]), a period's travel kept in
    /// hand. The first holds nothing back, since the shaper reaches no higher;
    /// either other is the step the robot is to take. The rate of slowing down is
    /// `rate_here`, and the room the stretches' rates times their lengths, as
    /// [`Self::within`] counts them. A point with no room, at or past it, is no
    /// point ahead: its limit is the robot's own target, and not asked of this.
    #[allow(
        clippy::many_single_char_names,
        reason = "the names are the formulas' in the doc: v, a, j, r, t"
    )]
    fn braking(self, limit: f64, room: f64, rate_here: f64, speed: f64) -> Braking {
        if !limit.is_finite() {
            return Braking::Free;
        }
        let (j, t, r) = (self.jerk, self.period_s, rate_here);
        if !(j.is_finite() && j > 0.0 && r > 0.0 && t > 0.0) {
            return Braking::Free;
        }
        let a = self.accel;
        // A robot that never rises above the limit holds it whenever it slows; one
        // that does keeps a period's travel in hand for slowing a period late. One
        // above it by no more than the slack a jerk-limited ramp eases back from,
        // and not speeding up, holds it too: the shaper lets a robot run so far past
        // a speed it is held to, as at a band's low end, and a limit read exactly
        // would ask it to shed that hair in the last few millimetres, past any jerk.
        let holds = |next: f64| {
            let v = (0.5 * (a + next)).mul_add(t, speed).max(0.0);
            let travelled = r * t * 0.5 * (speed + v);
            let landed = landing(v, next, limit, r, j);
            let slack = next <= 0.0 && speed.max(v) <= limit + motion::CROSSING_SLACK_MPS;
            if (landed <= 0.0 && speed.max(v) <= limit) || slack {
                return Some(v);
            }
            let needed = r.mul_add(v * t, r * landed);
            (needed <= room - travelled).then_some(v)
        };
        if holds(j.mul_add(t, a)).is_some() {
            return Braking::Free;
        }
        let lowest = (-j).mul_add(t, a).max(-self.decel);
        if let Some(step) = [a, lowest].into_iter().find_map(holds) {
            return Braking::Step(step);
        }
        // Past the jerk, the highest acceleration down to the whole deceleration
        // that still lands, found by halving: the jerk is exceeded no further than
        // the point asks.
        let floor = -self.decel;
        let Some(mut held) = holds(floor) else {
            return Braking::Overrun;
        };
        let (mut low, mut high) = (floor, lowest);
        for _ in 0..24 {
            let mid = 0.5 * (low + high);
            match holds(mid) {
                Some(step) => {
                    (low, held) = (mid, step);
                }
                None => high = mid,
            }
        }
        Braking::Forced(held)
    }
}

/// The distance, m, a robot moving at `v`, m/s, its speed changing at `a`, m/s², needs
/// to come down onto `limit`, m/s, its acceleration dying away there, slowing at no
/// more than `r`, m/s², or `−a` where it already slows harder, its acceleration
/// changing at no more than `j`, m/s³. None where it never rises above the limit.
///
/// Speeding up, it first lets `a` die away, over `a / j`, gaining `a² / 2j`. Slowing
/// down, it is where a slowdown begun from `v + a² / 2j` afresh would stand as its
/// deceleration reached `a`: what that one needs less what it has driven. A slowdown
/// from `u` afresh, its deceleration building up and dying away, needs
/// `(u² − limit²) / 2r + (u + limit)·r / 2j` where it reaches `r`, from `u − limit
/// ≥ r² / j`, and `(u + limit)·√((u − limit) / j)` where it does not. Easing off at
/// once already brings a robot slowing down to the limit, or below it, as it goes:
/// then the distance until it is down to the limit.
#[allow(
    clippy::many_single_char_names,
    reason = "the names are the formulas' in the doc: v, a, j, r, t, u"
)]
fn landing(v: f64, a: f64, limit: f64, r: f64, j: f64) -> f64 {
    let afresh = |u: f64, r: f64| {
        if u <= limit {
            0.0
        } else if u - limit >= r * r / j {
            (u.mul_add(u, -limit * limit)) / (2.0 * r) + (u + limit) * r / (2.0 * j)
        } else {
            (u + limit) * ((u - limit) / j).sqrt()
        }
    };
    if a > 0.0 {
        let t = a / j;
        let peak = a.mul_add(t / 2.0, v);
        if peak <= limit {
            return 0.0;
        }
        let unwound = v.mul_add(t, a * a * a / (3.0 * j * j));
        return unwound + afresh(peak, r);
    }
    let b = -a;
    let shed = b * b / (2.0 * j);
    if v - shed < limit {
        if v <= limit {
            return 0.0;
        }
        // Easing off: v − b·t + j·t²/2 falls to the limit at the earlier root.
        let t = (b - b.mul_add(b, -2.0 * j * (v - limit)).max(0.0).sqrt()) / j;
        return (j * t / 6.0).mul_add(t * t, (b * t / 2.0).mul_add(-t, v * t));
    }
    let start = v + shed;
    let t = b / j;
    let begun = start.mul_add(t, -j * t * t * t / 6.0);
    afresh(start, r.max(b)) - begun
}

/// The room the robot has to slow down in along the way ahead, laid down as the
/// look ahead reads it: the rate of slowing down each stretch allows times its
/// length, summed, m²/s². Slowing at a rate that changes along the way, the speed
/// squared falls by twice the room crossed, whatever the speed.
#[derive(Debug, Clone, Copy, Default)]
#[allow(
    clippy::struct_field_names,
    reason = "the room is what the struct holds; its other fields qualify it"
)]
struct Room {
    /// The room from where the robot stands to where the way read so far ends.
    room: f64,
    /// Whether a point read lay past the reach of the speed found so far: none
    /// further holds anything back, and the rest of the way is not read.
    past: bool,
    /// The lowest rate of slowing down a stretch laid down allows, m/s²; `None`
    /// before any.
    slowest: Option<f64>,
}

impl Room {
    /// Reads the way on by `length` metres, slowed down along at `rate`.
    fn over(&mut self, length: f64, rate: f64) {
        self.room = rate.mul_add(length.max(0.0), self.room);
        if length > 0.0 {
            self.slowest = Some(self.slowest.map_or(rate, |slowest| slowest.min(rate)));
        }
    }

    /// The rate a slowdown to a point where the way read so far ends builds up
    /// and dies away at, m/s²: no more than `rate_here`, the rate where the robot
    /// stands, nor than any stretch on the way allows. Counted at the rate where
    /// it stands alone, a slowdown planned on a line toward a bend's point would
    /// find, once on the bend, that it no longer lands there.
    fn ramp_rate(&self, rate_here: f64) -> f64 {
        self.slowest
            .map_or(rate_here, |slowest| slowest.min(rate_here))
    }
}

/// The speed, m/s, at which a limit of `c·√α` meets itself, `α` the rate the
/// turn may change at there, `min(r, j / v)` at `v` ([`PathFollower::bend_reach`]):
/// the one `L = c·√(min(r, j / L))`, which a rate falling with the speed makes
/// the only one. `c·√r` where the turn's own rate binds there, else `(c²·j)^⅓`.
fn at_own_speed(c: f64, (r, j): (f64, f64)) -> f64 {
    let free = c * r.sqrt();
    if j.is_infinite() || free * r <= j {
        free
    } else {
        (c * c * j).cbrt()
    }
}

/// The turn that closes a heading `error`, rad/s, when the turn rate may change
/// no faster than `rate`, rad/s²: `gain` times the error near it, and farther
/// out `√(2·rate·(|e| − rate / 2·gain²))`, the turn the robot can still brake from to
/// arrive without swinging past, the two meeting at `|e| = rate / gain²`. A turn
/// proportional to a large error at a low rate is reached late and stopped late:
/// the heading swings past, and back, again and again. Without a finite rate,
/// the proportional turn.
fn closing_turn(error: f64, gain: f64, rate: f64) -> f64 {
    if !(rate.is_finite() && rate > 0.0 && gain > 0.0) {
        return error * gain;
    }
    let linear = rate / (gain * gain);
    if error.abs() <= linear {
        error * gain
    } else {
        error.signum() * (2.0 * rate * (error.abs() - linear / 2.0)).sqrt()
    }
}

/// The straight line a leg with an attitude rule follows.
#[derive(Debug, Clone, Copy)]
struct Line {
    /// Unit vector the robot travels along.
    ux: f64,
    uy: f64,
    /// Where the leg ends.
    end_x: f64,
    end_y: f64,
    /// The heading the robot keeps.
    heading: f64,
    /// How long the leg is (m).
    length: f64,
    /// The heading is the line's direction, as along a bend it turns with it.
    follows: bool,
}

impl Line {
    /// Distance left along the line; negative once past the end.
    fn remaining(&self, x: f64, y: f64) -> f64 {
        (self.end_x - x) * self.ux + (self.end_y - y) * self.uy
    }

    /// Distance from the line, positive to the left of the way of travel.
    fn offset(&self, x: f64, y: f64) -> f64 {
        self.ux * (y - self.end_y) - self.uy * (x - self.end_x)
    }
}

/// What a leg with an attitude rule follows: a straight line, or the curve its
/// link is drawn as.
#[derive(Debug, Clone, Copy)]
enum Track<'a> {
    Line(Line),
    Curve { curve: &'a LegCurve, hold: Hold },
}

/// The heading a robot keeps along a curve.
#[derive(Debug, Clone, Copy)]
enum Hold {
    /// The curve's tangent turned by this offset (rad): 0 forward, π backward.
    Tangent(f64),
    /// This one heading (rad), for a robot that moves any way it faces.
    Fixed(f64),
}

impl Hold {
    /// The heading kept where the curve runs along `tangent`.
    fn along(self, tangent: f64) -> f64 {
        match self {
            Self::Tangent(offset) => kinematics::normalize_angle(tangent + offset),
            Self::Fixed(heading) => heading,
        }
    }
}

/// A track as the robot finds it from where it stands.
#[derive(Debug, Clone, Copy)]
struct Frame {
    /// Unit vector of the way along the track there.
    ux: f64,
    uy: f64,
    /// The heading the robot keeps there.
    heading: f64,
    /// Distance left along the track (m); negative once past the end.
    remaining: f64,
    /// Distance from the track (m), positive to the left of the way along.
    offset: f64,
    /// How fast the kept heading turns per metre along (1/m): the curvature where
    /// it follows the tangent, else 0.
    turn_per_m: f64,
    /// How far along the track from its start (m).
    s: f64,
    /// The kept heading follows the track's direction rather than one heading.
    follows: bool,
    /// The heading kept where the track starts.
    start: f64,
}

impl Frame {
    /// Whether a robot keeping the heading moves backward along the track.
    fn backward(&self) -> bool {
        self.ux * self.heading.cos() + self.uy * self.heading.sin() < 0.0
    }
}

impl Track<'_> {
    /// The heading kept where the track starts.
    fn start_heading(&self) -> f64 {
        match self {
            Self::Line(line) => line.heading,
            Self::Curve { curve, hold } => hold.along(curve.start_heading()),
        }
    }

    /// The heading kept where the track ends.
    fn end_heading(&self) -> f64 {
        match self {
            Self::Line(line) => line.heading,
            Self::Curve { curve, hold } => hold.along(curve.end_heading()),
        }
    }

    /// The track from `(x, y)`, the robot last found `from_s` along it.
    fn frame(&self, x: f64, y: f64, from_s: f64) -> Frame {
        match *self {
            Self::Line(line) => Frame {
                ux: line.ux,
                uy: line.uy,
                heading: line.heading,
                remaining: line.remaining(x, y),
                offset: line.offset(x, y),
                turn_per_m: 0.0,
                s: line.length - line.remaining(x, y),
                follows: line.follows,
                start: line.heading,
            },
            Self::Curve { curve, hold } => {
                let on = curve.locate(x, y, from_s);
                Frame {
                    ux: on.ux,
                    uy: on.uy,
                    heading: hold.along(on.uy.atan2(on.ux)),
                    remaining: curve.length() - on.s,
                    offset: on.offset,
                    turn_per_m: match hold {
                        Hold::Tangent(_) => on.curvature,
                        Hold::Fixed(_) => 0.0,
                    },
                    s: on.s,
                    follows: matches!(hold, Hold::Tangent(_)),
                    start: hold.along(curve.start_heading()),
                }
            }
        }
    }
}

/// Legs shorter than this have no direction (m).
const MIN_LEG_M: f64 = 1e-6;

/// Distance from `p` to the segment from `a` to `b` (m).
fn segment_distance(a: (f64, f64), b: (f64, f64), p: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length_sq = dx * dx + dy * dy;
    let t = if length_sq < MIN_LEG_M * MIN_LEG_M {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / length_sq).clamp(0.0, 1.0)
    };
    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
}
/// How close a tangent offset must be to 0 or π for a differential robot (rad),
/// and so how closely a dock link it drives with a fixed heading must run along
/// that heading. The fleet's dock guard judges with the same value, so it sends a
/// robot only to docks the robot will drive: change both together.
pub const OFFSET_EPS: f64 = 1e-3;
/// The least speed the steering toward a line is scaled by, for a model whose
/// creep speed is zero (m/s).
const MIN_PACE_MPS: f64 = 0.01;
/// The share of the robot's fastest turn rate a bend may take, leaving the rest
/// to close on the track.
pub const TURN_HEADROOM: f64 = 0.8;
/// The share of the robot's deceleration a slowdown is planned at under a jerk,
/// leaving the rest to catch up. A jerk-limited ramp joins a falling target a few
/// periods late; slowed at the whole of it, a robot that fell behind could never
/// close the gap, and would only lose more as it covers ground faster than the
/// target assumes.
const SLOW_HEADROOM: f64 = 0.9;

impl PathFollower {
    #[must_use]
    pub fn new(kinematics: KinematicsModel, max_linear: f64, max_angular: f64) -> Self {
        Self {
            waypoints: Vec::new(),
            current_index: 0,
            kinematics,
            arrival_threshold: 0.15,
            heading_threshold: 0.1,
            max_linear,
            max_angular,
            angular_gain: 2.0,
            gentle_heading_gain: 0.5,
            arrival_profile: None,
            slow_down: None,
            slow_jerk: f64::INFINITY,
            slow_accel: 0.0,
            planned: Cell::new(None),
            ceiling: Cell::new(f64::INFINITY),
            goal: Cell::new(f64::INFINITY),
            bands: Vec::new(),
            band_blocked: Cell::new(f64::INFINITY),
            levels_off: Cell::new(f64::INFINITY),
            braking_top: Cell::new(f64::INFINITY),
            overran: Cell::new(false),
            overruns: Cell::new(0),
            tuning: LegTuning::default(),
            origin: None,
            aligned: false,
            turn_now: (0.0, true),
            fault: None,
            avoiding: false,
            progress_s: 0.0,
            lateral_cap: f64::INFINITY,
            lateral_hold: f64::INFINITY,
            speed_cap: f64::INFINITY,
            turn_rate: f64::INFINITY,
            turn_reach: None,
            turn_speed: f64::INFINITY,
            speed_now: f64::INFINITY,
            wheel_lever: 0.0,
            pivots: true,
            slide_rate: f64::INFINITY,
            slide_turn: None,
            velocity_now: None,
            released: None,
        }
    }

    /// The model's settings for legs with an attitude rule.
    #[must_use]
    pub const fn leg_tuning(&self) -> &LegTuning {
        &self.tuning
    }

    /// Sets the model's settings for legs with an attitude rule.
    pub fn set_leg_tuning(&mut self, tuning: LegTuning) {
        self.tuning = tuning;
    }

    /// Sets how far the robot may stray from its legs, from the leg it drives on.
    pub fn set_leg_deviation(&mut self, deviation: Option<LegDeviation>) {
        self.tuning.deviation = deviation;
    }

    /// How far the robot may stray from its legs.
    #[must_use]
    pub fn leg_deviation(&self) -> Option<LegDeviation> {
        self.tuning.deviation
    }

    /// Whether the navigation strategy steers round an obstacle and back: the
    /// robot is off its legs by design, and is not taken to have strayed. Watching
    /// resumes once it is back.
    // TODO: set it from the navigation strategy once one that avoids is wired.
    pub fn set_avoiding(&mut self, avoiding: bool) {
        self.avoiding = avoiding;
    }

    /// Set waypoints for the current navigation task.
    pub fn set_waypoints(&mut self, waypoints: Vec<Waypoint>) {
        drop(self.replace_waypoints(waypoints));
    }

    /// Sets waypoints and hands back the previous buffer instead of freeing it.
    pub fn replace_waypoints(&mut self, waypoints: Vec<Waypoint>) -> Vec<Waypoint> {
        self.reset_progress();
        std::mem::replace(&mut self.waypoints, waypoints)
    }

    /// Lets the robot drive to the path's first `count` waypoints only: it slows
    /// to stand on the last of them, as at any stop, and takes the leg past it
    /// once [`Self::release_to`] lets it on. Released before it gets there, it
    /// drives on without stopping. `None` releases the whole path; 0 holds the
    /// robot where it stands. A new path releases all of itself until set. See
    /// ADR-103.
    pub fn set_released(&mut self, count: Option<usize>) {
        self.released = count;
    }

    /// Lets the robot drive to the path's first `count` waypoints, where it held
    /// fewer: a release only grows.
    pub fn release_to(&mut self, count: usize) {
        if let Some(held) = self.released {
            self.released = Some(held.max(count));
        }
    }

    /// How many of the path's waypoints the robot may drive to; `None` = all.
    #[must_use]
    pub fn released(&self) -> Option<usize> {
        self.released
    }

    /// Whether the robot stands at the end of what is released of its path, the
    /// rest of the path still to drive.
    #[must_use]
    pub fn waits(&self) -> bool {
        self.released
            .is_some_and(|count| self.current_index >= count)
            && self.current_index < self.waypoints.len()
    }

    /// Enable physics-based arrival deceleration using the given profile.
    pub fn set_arrival_profile(&mut self, profile: DriveProfile) {
        self.arrival_profile = Some(profile);
    }

    /// Disable arrival deceleration (velocity is only clamped by max).
    pub fn clear_arrival_profile(&mut self) {
        self.arrival_profile = None;
    }

    /// Sets how fast the robot slows down, m/s², for a leg slower than the one it
    /// drives to be slowed into ahead of it, and how often its speed is set, s: the
    /// robot slows a period late at most, from a speed set where it stood. A robot
    /// that cannot slow down, `0.0`, holds every slower leg ahead's limit already; a
    /// value that is no number or negative reads as `0.0`, the cautious way.
    pub fn set_slow_down(&mut self, decel: f64, period_s: f64) {
        let valid = |value: f64| if value >= 0.0 { value } else { 0.0 };
        self.slow_down = Some(SlowDown {
            decel: valid(decel),
            period_s: valid(period_s),
            jerk: self.slow_jerk,
            accel: self.slow_accel,
        });
    }

    /// Sets how fast the robot's deceleration builds up and dies away, m/s³, for
    /// every slowdown ahead to be begun early enough for it; infinite, or a value that
    /// is no number or not above zero, when the deceleration comes at once.
    pub fn set_slow_down_jerk(&mut self, jerk: f64) {
        self.slow_jerk = if jerk > 0.0 { jerk } else { f64::INFINITY };
        if let Some(slow_down) = &mut self.slow_down {
            slow_down.jerk = self.slow_jerk;
        }
    }

    /// Sets how fast the robot's speed along its way changes as this cycle begins,
    /// m/s², negative slowing down, the shaper's: under a jerk the robot slows into
    /// a point ahead from the state it is in ([`Self::planned_step`]), and one
    /// speeding up only once that acceleration has died away, faster and farther
    /// on by then. A value that is no number reads as `0.0`.
    pub fn set_slow_down_accel(&mut self, accel: f64) {
        self.slow_accel = if accel.is_finite() { accel } else { 0.0 };
        if let Some(slow_down) = &mut self.slow_down {
            slow_down.accel = self.slow_accel;
        }
    }

    /// The step the last command was planned as, where a point ahead held the
    /// robot back under a jerk: the speed, m/s, a period on, and the acceleration
    /// along the way, m/s², that reaches it from the shaper's state. A shaper
    /// given that speed takes the step whole: following it as a target, it would
    /// close on it at a rate of its own and land on it in one period. `None` where
    /// nothing ahead held the robot back so, or without a jerk.
    #[must_use]
    pub fn planned_step(&self) -> Option<(f64, f64)> {
        self.planned.get()
    }

    /// What the last command held the robot to but for the points ahead that
    /// planned its step ([`Self::planned_step`]), m/s: the leg's limit, the bend
    /// it drives, its top speed. A shaper taking the step whole lands on this no
    /// later than it would without the step: the step bounds how fast the robot
    /// may go, and does not ask it to go faster than this lets it.
    #[must_use]
    pub fn planned_ceiling(&self) -> f64 {
        self.ceiling.get()
    }

    /// The limit the last command's planned step lands on, m/s: the speed the
    /// robot heads for while a point ahead holds it back under a jerk. `None`
    /// where none planned a step ([`Self::planned_step`]).
    #[must_use]
    pub fn planned_goal(&self) -> Option<f64> {
        self.planned.get().map(|_| self.goal.get())
    }

    /// The speed, m/s, the last command levels off at while what the turn can
    /// follow bounds it on a bend, infinite elsewhere and where a point ahead
    /// planned its step.
    ///
    /// Round a bend the robot may gain speed no faster than its turn can follow
    /// (`v̇ ≤ α / k`), so the command rises with the robot and then levels off at
    /// the bend's own limit. Under a jerk a shaper landing on a target that rises
    /// and levels off runs past it by `a²/2j`: handed this as the speed it must not
    /// pass, it lets its acceleration die away short of it instead.
    #[must_use]
    pub fn levels_off_at(&self) -> f64 {
        self.levels_off.get()
    }

    /// The fastest, m/s, the points ahead let the robot drive a period on as of the
    /// last command; infinite where none it read holds the robot back.
    ///
    /// The command alone does not say it. On a tick the braking curve toward a point
    /// leaves free, the robot's own state still landing on the point, the command
    /// asks for the leg's own speed, and the next tick holds the robot back again: on
    /// the way down to a stop it asks for cruising speed every other tick. Here such
    /// a tick counts what the robot can reach then, the higher of the step its jerk
    /// allows a period on and the speed a slowdown begun afresh still lands from; a
    /// held tick counts its step. A field set picked by the command instead is the
    /// longer one every other tick, drawn far past where the robot comes to stand.
    #[must_use]
    pub fn braking_top(&self) -> f64 {
        self.braking_top.get()
    }

    /// `along`, the speed along the way a command comes to after its geometry,
    /// m/s, as the step it is to be where a point ahead planned one: no lower than
    /// the jerk lets the shaper slow to this period, and planned anew at it.
    ///
    /// Steering for its heading and its turn trims the speed the look ahead found,
    /// by a share of it: a step set by a point ahead, trimmed so, would ask the
    /// shaper for a deceleration it reaches in no one period. Held to the step,
    /// such a trim takes effect at the jerk.
    fn stepped_along(&self, along: f64) -> f64 {
        let (Some((planned, _)), Some(slow_down)) = (self.planned.get(), self.slow_down) else {
            return along;
        };
        if along >= planned {
            return along;
        }
        let (v, a, t) = (self.speed_now, slow_down.accel, slow_down.period_s);
        let lowest = (-slow_down.jerk).mul_add(t, a).max(-slow_down.decel);
        let accel = (2.0 * (along - v) / t - a).max(lowest);
        let next = (0.5 * (a + accel)).mul_add(t, v);
        self.planned.set(Some((next, accel)));
        next
    }

    /// How many commands found a point ahead that no step the jerk allows lands on
    /// the limit of, a point that came too late: the robot then slows into it as
    /// it would without a jerk, the limit first.
    #[must_use]
    pub fn braking_overruns(&self) -> u64 {
        self.overruns.get()
    }

    /// The low end, m/s, of the lowest band above the robot's speed that a point
    /// ahead blocks, infinite where none does: one a robot crossing it up, at its
    /// high end and still speeding up at its rate, could not come back down from
    /// onto the point's limit, the path's end among the points. Such a band the
    /// robot would only rise into to turn back inside it; it holds below it
    /// instead, as below one it cannot cross at its rate. See ADR-099 D6.
    ///
    /// Counted at the load's jerk, which a robot easing back from a band's rate
    /// exceeds: the robot holds below a band a little sooner than it must. A point
    /// ahead only draws nearer, so a band it blocks stays blocked until the robot
    /// is past the point.
    #[must_use]
    pub fn band_blocked(&self) -> f64 {
        self.band_blocked.get()
    }

    /// Notes that the last command's planned step was not taken: the robot
    /// crosses a band down toward the step's goal at the band's rate instead, so
    /// a point no step landed on is not counted against the plan.
    pub fn step_taken_over(&self) {
        if self.overran.replace(false) {
            self.overruns.set(self.overruns.get() - 1);
        }
    }

    /// How fast the robot slows down into a slower leg ahead, m/s².
    #[must_use]
    pub fn slow_down(&self) -> Option<f64> {
        self.slow_down.map(|s| s.decel)
    }

    /// Narrows the lateral acceleration for this cycle to what the motion envelope
    /// allows, m/s²; never widens the model's. A value that is no number or
    /// negative reads as `0.0`: bends are not driven.
    pub fn set_lateral_cap(&mut self, cap: f64) {
        self.lateral_cap = if cap >= 0.0 { cap } else { 0.0 };
    }

    /// Sets the lateral acceleration a load holds the robot to this cycle, m/s²,
    /// infinite where the model's own number sets it. The load is pushed across
    /// the way by `v·ω`, `ω` how fast the way of travel turns, steering back onto
    /// the track as well as round a bend: below a load's limit, bends are driven
    /// at no more than [`TURN_HEADROOM`] of it and steering back is cut to it,
    /// whether the robot turns round them or slides with one heading. The model's
    /// own number is driven at as it is, as the robot drove before it carried
    /// anything. A value that is no number or negative reads as `0.0`.
    pub fn set_lateral_hold(&mut self, held: f64) {
        self.lateral_hold = if held >= 0.0 { held } else { 0.0 };
    }

    /// Narrows the top speed for this cycle to what the motion envelope allows,
    /// m/s, for every leg and the look ahead alike; never widens the model's. A
    /// value that is no number or negative reads as `0.0`: the robot stands.
    pub fn set_speed_cap(&mut self, cap: f64) {
        self.speed_cap = if cap >= 0.0 { cap } else { 0.0 };
    }

    /// Sets how fast the robot's turn rate may change this cycle, rad/s²: the
    /// robot turns into a bend ahead of where it begins, over the length that
    /// takes, and enters it no faster than keeps it within
    /// [`LegTuning::join_offset_m`]. A value that is no number or negative reads as
    /// `0.0`: a bend is not entered.
    pub fn set_turn_rate(&mut self, rate: f64) {
        self.turn_rate = if rate >= 0.0 { rate } else { 0.0 };
    }

    /// Sets what the rate the robot's turn may change at comes to at each speed:
    /// `free`, rad/s², whatever the speed, and no more than `j / 2v` at `v` m/s
    /// under a load's lateral jerk `j`, m/s³ (infinite for none), as the push
    /// across the way changes by `v` times the turn's change. Both a robot turning
    /// round its bends and one sliding round them with its way held turn so.
    ///
    /// A bend's limit is the speed at which the robot can turn into and round it,
    /// so the turn's rate is taken at that speed, not at the speed the robot has
    /// now: taken there, a robot below the limit would see a higher one, speed up
    /// toward it and find it come down ahead of it, faster than it can slow down
    /// onto it. [`Self::set_turn_rate`] and [`Self::set_slide_turn`] keep the rate
    /// at the speed the robot has now, which its steering and its slowing down on
    /// a bend take. A value that is no number or negative reads as `0.0`.
    pub fn set_turn_reach(&mut self, free: f64, lateral_jerk: f64) {
        let sane = |v: f64| if v >= 0.0 { v } else { 0.0 };
        self.turn_reach = Some((sane(free), sane(lateral_jerk)));
    }

    /// Sets how fast the robot moves as this cycle begins, m/s, the speed the
    /// shaper last gave it: round a bend it speeds up from there no faster than
    /// its turn can follow. A value that is no number or negative reads as `0.0`,
    /// the cautious way.
    pub fn set_speed_now(&mut self, speed: f64) {
        self.speed_now = if speed >= 0.0 { speed } else { 0.0 };
    }

    /// Sets the fastest the robot may turn this cycle, rad/s, beside
    /// [`Self::max_angular`]: a bend the robot turns round with it is driven at no
    /// more than [`TURN_HEADROOM`] of it over the curvature. A value that is no
    /// number or negative reads as `0.0`: such a bend is not driven.
    pub fn set_turn_speed(&mut self, speed: f64) {
        self.turn_speed = if speed >= 0.0 { speed } else { 0.0 };
    }

    /// Sets how much faster than the robot's centre its outer wheel runs per rad/s
    /// of turn, m: half the wheelbase on a differential drive. Its wheels top out
    /// at [`Self::max_linear`], and a drive saturated there keeps its turn and gives
    /// up speed, so a bend driven faster than its outer wheel allows is turned
    /// tighter than it is drawn. A bend the robot turns round is then driven no
    /// faster than keeps that wheel within its top speed, with
    /// [`TURN_HEADROOM`] of the turn left for steering back onto the line. `0.0`,
    /// the default, for a drive whose saturation keeps its path; a value that is
    /// no number or negative reads as `0.0`.
    pub fn set_wheel_lever(&mut self, lever: f64) {
        self.wheel_lever = if lever >= 0.0 { lever } else { 0.0 };
    }

    /// Whether the robot at `(x, y, theta)`, setting out on its path within the
    /// arrival distance of the path's first waypoint `wp`, takes the leg after it
    /// from where it stands: it heads along that leg's start within the angle it
    /// would set off inside after a turn there. The leg to `wp` is then no leg to
    /// drive: its bearing from a robot a few millimetres off the node's centre is
    /// noise, and turning to it would set the robot off that far off the next
    /// leg's line. A robot that must turn onto the next leg still drives to the
    /// centre first and turns there. See ADR-107.
    fn sets_off_from_here(&self, wp: &Waypoint, x: f64, y: f64, theta: f64) -> bool {
        if self.current_index != 0
            || wp.from.is_some()
            || wp.leg.precise
            || wp.theta.is_some()
            || wp.distance_to(x, y) >= self.arrival(wp)
        {
            return false;
        }
        let Some(next) = self.waypoints.get(1) else {
            return false;
        };
        let within = if next.leg.turn_at_start {
            self.sets_off_within(next)
        } else {
            self.tuning.depart_rad
        };
        matches!(
            self.track((wp.x, wp.y), next),
            Ok(Some(track)) if kinematics::delta_theta(theta, track.start_heading()).abs() <= within
        )
    }

    /// Whether a free leg to `wp` may start from `(x, y, theta)` without a turn on
    /// the spot: the robot heads for `wp` within [`LegTuning::depart_rad`], or has
    /// reached it already. One that cannot turn on the spot goes only where it
    /// already heads.
    fn heads_for(&self, wp: &Waypoint, x: f64, y: f64, theta: f64) -> bool {
        let toward = (wp.y - y).atan2(wp.x - x);
        wp.distance_to(x, y) < self.arrival(wp)
            || kinematics::delta_theta(theta, toward).abs() <= self.tuning.depart_rad
    }

    /// Sets how fast the robot's velocity may change along either axis this cycle,
    /// m/s². A robot that slides round a bend holding one heading turns its
    /// velocity by `v²·k` with no turn of its own, so it drives the bend no faster
    /// than [`TURN_HEADROOM`] of this allows, whatever lateral acceleration the
    /// model drives its curves at. A value that is no number or negative reads
    /// as `0.0`.
    pub fn set_slide_rate(&mut self, rate: f64) {
        self.slide_rate = if rate >= 0.0 { rate } else { 0.0 };
    }

    /// Sets the speed bands the load shakes in, sorted low to high and apart: a
    /// leg's limit, a bend's or any other the robot slows into that lies inside
    /// one drops to its low end, as a target does, so a slowdown is planned onto
    /// no speed the robot may not hold. See ADR-099 D6.
    ///
    /// Allocates nothing for as many as [`Self::reserve_bands`] made room for.
    pub fn set_bands(&mut self, bands: &[VibrationBand]) {
        if self.bands != bands {
            self.bands.clear();
            self.bands.extend_from_slice(bands);
        }
    }

    /// Makes room for `count` speed bands, so that the control loop sets them without
    /// allocating.
    pub fn reserve_bands(&mut self, count: usize) {
        self.bands.reserve(count.saturating_sub(self.bands.len()));
    }

    /// Sets whether the robot's way of travel is held while it slides round a bend
    /// holding one heading, and how fast its turn may change then, rad/s²: what a
    /// payload's lateral jerk allows, the push across the way changing by `v`
    /// times it, infinite where only a load's lateral acceleration
    /// ([`Self::set_lateral_hold`]) holds the way. Such a robot is sent its way at a
    /// rate and turns it into and out of its bends over the
    /// length this needs, as one that turns round them does its heading by its turn
    /// rate. `None` sends the way as wanted, its shaper shaping the velocity's
    /// parts each on its own. A value that is no number or negative reads as
    /// `0.0`.
    pub fn set_slide_turn(&mut self, rate: Option<f64>) {
        self.slide_turn = rate.map(|r| if r >= 0.0 { r } else { 0.0 });
    }

    /// Sets the robot's velocity as this cycle begins, in its own frame: forward
    /// and to the left, m/s. A robot that slides round its bends with its way of
    /// travel held ([`Self::set_slide_turn`]) turns its way from this one.
    pub fn set_velocity_now(&mut self, linear: f64, lateral: f64) {
        self.velocity_now = Some((linear, lateral));
    }

    /// Sets how fast the robot turns as this cycle begins, rad/s, and whether it
    /// `stands`: a turn on the spot is over only once what is left of it winds
    /// down within the angle it ends inside: [`LegTuning::align_rad`] before a
    /// precise leg, [`LegTuning::depart_rad`] before any other. A robot
    /// driving round a bend onto a leg turns with the bend, not on the spot. A
    /// turn that is no number reads as `0.0`.
    pub fn set_turn_now(&mut self, turn: f64, stands: bool) {
        self.turn_now = (if turn.is_finite() { turn } else { 0.0 }, stands);
    }

    /// Sets whether the robot can turn on the spot, as all can but a single-steer
    /// one whose wheel steers short of across. One that cannot leaves no leg
    /// turned away from it by more than [`LegTuning::depart_rad`]: the leg
    /// fails with [`LegFault::NoTurn`] where it would be turned toward on the
    /// spot, a command its wheels would answer by standing still. Its corners are
    /// rounded off where its path is built.
    pub fn set_pivots(&mut self, pivots: bool) {
        self.pivots = pivots;
    }

    /// Clear all waypoints (task cancelled or completed).
    pub fn clear(&mut self) {
        self.waypoints.clear();
        self.reset_progress();
    }

    /// Whether all waypoints have been reached.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.waypoints.is_empty() || self.current_index >= self.waypoints.len()
    }

    /// Current target waypoint, if any.
    #[must_use]
    pub fn current_waypoint(&self) -> Option<&Waypoint> {
        self.waypoints.get(self.current_index)
    }

    /// Which leg the robot drives, 0-based: the one to [`Self::current_waypoint`].
    #[must_use]
    pub fn leg_index(&self) -> usize {
        self.current_index
    }

    /// Why the current leg cannot be driven, once the follower has found it.
    #[must_use]
    pub fn fault(&self) -> Option<PathFault> {
        self.fault
    }

    /// [`Self::compute_velocity`] for a robot that only finishes the turn on the
    /// spot it is in: the turn toward the way the current leg starts, and nothing
    /// once [`Self::turn_finished`]. The leg itself is not driven. A turn broken
    /// off leaves the robot facing along no link, where it can set off nowhere
    /// without turning again, and a second turn at the node adds to the drift the
    /// first left. See ADR-106.
    #[must_use]
    pub fn finish_turn(&self, robot_x: f64, robot_y: f64, robot_theta: f64) -> VelocityCommand {
        self.planned.set(None);
        self.ceiling.set(f64::INFINITY);
        self.goal.set(f64::INFINITY);
        self.band_blocked.set(f64::INFINITY);
        self.levels_off.set(f64::INFINITY);
        self.braking_top.set(f64::INFINITY);
        self.overran.set(false);
        match self.turn_error(robot_x, robot_y, robot_theta) {
            Some(error) if error.abs() + self.winding_down() > self.tuning.align_rad => {
                VelocityCommand::new(0.0, self.turn_toward(error))
            }
            _ => VelocityCommand::ZERO,
        }
    }

    /// Whether the turn [`Self::finish_turn`] commands is over: the robot faces
    /// the way the current leg starts within [`LegTuning::align_rad`] once its
    /// turn winds down, or the leg asks no turn of it.
    #[must_use]
    pub fn turn_finished(&self, robot_x: f64, robot_y: f64, robot_theta: f64) -> bool {
        self.turn_error(robot_x, robot_y, robot_theta)
            .is_none_or(|error| error.abs() + self.winding_down() <= self.tuning.align_rad)
    }

    /// How far, rad, the robot still turns to face the way the current leg
    /// starts: its track's heading on a leg with an attitude rule, the bearing of
    /// its waypoint on one without. `None` with no leg, within the waypoint's
    /// arrival distance, or for an omnidirectional robot on a leg without a rule,
    /// which drives there without turning first.
    fn turn_error(&self, robot_x: f64, robot_y: f64, robot_theta: f64) -> Option<f64> {
        let wp = self.current_waypoint()?;
        let origin = self
            .origin
            .unwrap_or_else(|| self.first_start(wp, robot_x, robot_y));
        match self.track(origin, wp) {
            Ok(Some(track)) => {
                let frame = track.frame(robot_x, robot_y, self.progress_s);
                Some(kinematics::delta_theta(
                    robot_theta,
                    self.aligned_heading(&frame, origin),
                ))
            }
            Ok(None)
                if self.kinematics != KinematicsModel::Mecanum
                    && wp.distance_to(robot_x, robot_y) >= self.arrival(wp) =>
            {
                let toward = (wp.y - robot_y).atan2(wp.x - robot_x);
                Some(kinematics::delta_theta(robot_theta, toward))
            }
            _ => None,
        }
    }

    /// Checks before anything moves that every leg of `waypoints` can be driven
    /// from the pose `(x, y, theta)`.
    ///
    /// A leg's heading at its start is known when the leg before it has an
    /// attitude rule or a waypoint heading; a leg after one that ends with no
    /// known heading is checked again when the robot reaches it. A curve hands the
    /// next leg the heading it ends with, so where two links join, the end
    /// tangent of one meets the start tangent of the next. A robot that cannot
    /// turn on the spot ([`Self::set_pivots`]) turns at no leg's start, and
    /// arrives on a free leg heading the way it ran.
    ///
    /// The first leg starts where the robot stands unless its waypoint names a
    /// start ([`Waypoint::from`]): then the robot stands on that leg, within the
    /// waypoint's arrival distance of it and no farther back than that from its
    /// start, and its heading is judged against the leg where it stands, which
    /// on a curve is the curve's tangent there.
    ///
    /// # Errors
    /// The first leg the robot cannot drive; [`LegFault::Deviated`] for a first
    /// leg with a start the robot does not stand on.
    pub fn check(
        &self,
        waypoints: &[Waypoint],
        x: f64,
        y: f64,
        theta: f64,
    ) -> Result<(), PathFault> {
        let mut from = waypoints.first().and_then(|wp| wp.from).unwrap_or((x, y));
        let mut heading = Some(theta);
        let turned_from =
            |h: f64, to: f64| kinematics::delta_theta(h, to).abs() > self.tuning.depart_rad;
        for (leg, wp) in waypoints.iter().enumerate() {
            let track = self
                .track(from, wp)
                .map_err(|fault| PathFault { leg, fault })?;
            match track {
                Some(track) => {
                    let start = if leg == 0 {
                        let here = track.frame(x, y, 0.0);
                        let within = self.arrival(wp);
                        if wp.from.is_some() && (here.offset.abs() > within || here.s < -within) {
                            return Err(PathFault {
                                leg,
                                fault: LegFault::Deviated,
                            });
                        }
                        here.heading
                    } else {
                        track.start_heading()
                    };
                    if !(wp.leg.turn_at_start && self.pivots)
                        && heading.is_some_and(|h| turned_from(h, start))
                    {
                        return Err(PathFault {
                            leg,
                            fault: LegFault::NoTurn,
                        });
                    }
                    heading = Some(track.end_heading());
                }
                None if self.pivots => heading = wp.theta,
                None => {
                    let along = (wp.y - from.1).atan2(wp.x - from.0);
                    let far = (wp.x - from.0).hypot(wp.y - from.1) >= self.arrival(wp);
                    if far && heading.is_some_and(|h| turned_from(h, along)) {
                        return Err(PathFault {
                            leg,
                            fault: LegFault::NoTurn,
                        });
                    }
                    heading = if far { Some(along) } else { heading };
                }
            }
            from = (wp.x, wp.y);
        }
        Ok(())
    }

    /// Compute velocity command to reach the current waypoint.
    ///
    /// For Mecanum robots, uses omnidirectional control: decomposes the
    /// error vector into robot-frame (vx, vy) and heads directly toward
    /// the target without needing to turn first.
    ///
    /// For non-holonomic robots, uses turn-then-drive proportional control.
    ///
    /// A leg with an attitude rule turns on the spot until aligned, then follows
    /// its line (see [`PathFollower`]).
    ///
    /// When an arrival profile is set, the output velocity is capped using
    /// physics-based deceleration so the robot can stop smoothly at the goal.
    #[must_use]
    pub fn compute_velocity(
        &self,
        robot_x: f64,
        robot_y: f64,
        robot_theta: f64,
    ) -> VelocityCommand {
        self.planned.set(None);
        self.ceiling.set(f64::INFINITY);
        self.goal.set(f64::INFINITY);
        self.band_blocked.set(f64::INFINITY);
        self.levels_off.set(f64::INFINITY);
        self.braking_top.set(f64::INFINITY);
        self.overran.set(false);
        let command = self.command(robot_x, robot_y, robot_theta);
        if self.overran.get() {
            self.overruns.set(self.overruns.get() + 1);
        }
        command
    }

    /// [`Self::compute_velocity`]'s command, the step it plans and any point
    /// overrun noted on the way.
    fn command(&self, robot_x: f64, robot_y: f64, robot_theta: f64) -> VelocityCommand {
        let Some(wp) = self.current_waypoint() else {
            return VelocityCommand::ZERO;
        };
        if self.fault.is_some() || self.waits() {
            return VelocityCommand::ZERO;
        }
        let origin = self
            .origin
            .unwrap_or_else(|| self.first_start(wp, robot_x, robot_y));
        match self.track(origin, wp) {
            Ok(Some(track)) => {
                let mut frame = track.frame(robot_x, robot_y, self.progress_s);
                if self.kinematics == KinematicsModel::Mecanum {
                    frame.offset = self.path_offset(&frame, robot_x, robot_y);
                }
                self.leg_velocity(&frame, wp, origin, robot_theta)
            }
            Ok(None) => self.free_velocity(wp, origin, robot_x, robot_y, robot_theta),
            Err(_) => VelocityCommand::ZERO,
        }
    }

    /// Advance to the next waypoint if the current one has been reached.
    ///
    /// Checks both position (the waypoint's [`Waypoint::arrival_m`], else
    /// `arrival_threshold`) and heading (`heading_threshold`, when the waypoint
    /// specifies a `theta`). A leg with an attitude rule is reached once aligned
    /// and within that distance of its end along the line, or
    /// [`LegTuning::stop_m`] for a precise one.
    /// A leg found undrivable here, or one the robot has strayed from, sets
    /// [`Self::fault`].
    ///
    /// Returns `true` if advanced (or all waypoints are done).
    #[allow(
        clippy::too_many_lines,
        reason = "one judgement of the leg in force: its start, alignment, end, precision and straying read off the same frame"
    )]
    pub fn advance_if_arrived(&mut self, robot_x: f64, robot_y: f64, robot_theta: f64) -> bool {
        let Some(wp) = self.waypoints.get(self.current_index) else {
            return true;
        };
        // Standing at the end of what is released, the leg past it is not taken up.
        if self.fault.is_some() || self.waits() {
            return false;
        }
        let origin = *self
            .origin
            .get_or_insert(self.first_start(wp, robot_x, robot_y));
        let track = match self.track(origin, wp) {
            Ok(track) => track,
            Err(fault) => {
                self.fault = Some(PathFault {
                    leg: self.current_index,
                    fault,
                });
                return false;
            }
        };
        let frame = track.map(|t| t.frame(robot_x, robot_y, self.progress_s));
        if let Some(frame) = frame {
            self.progress_s = frame.s;
        }
        if frame.is_none() && !self.aligned {
            self.aligned = self.pivots || self.heads_for(wp, robot_x, robot_y, robot_theta);
            if !self.aligned {
                self.fault = Some(PathFault {
                    leg: self.current_index,
                    fault: LegFault::NoTurn,
                });
                return false;
            }
        }
        let reach = self.reach(self.current_index, origin);
        let arrived = match frame {
            _ if self.sets_off_from_here(wp, robot_x, robot_y, robot_theta) => true,
            None => {
                wp.distance_to(robot_x, robot_y) < reach
                    // If waypoint specifies heading, also check heading arrival.
                    && wp.theta.is_none_or(|target_theta| {
                        kinematics::delta_theta(robot_theta, target_theta).abs()
                            <= self.heading_threshold
                    })
            }
            Some(frame) => {
                if !self.aligned {
                    let error =
                        kinematics::delta_theta(robot_theta, self.aligned_heading(&frame, origin))
                            .abs();
                    let turns = wp.leg.turn_at_start && self.pivots;
                    if error + self.winding_down() <= self.sets_off_within(wp)
                        || (!turns && error <= self.tuning.depart_rad)
                    {
                        self.aligned = true;
                    } else if !turns {
                        self.fault = Some(PathFault {
                            leg: self.current_index,
                            fault: LegFault::NoTurn,
                        });
                    }
                }
                let done_within = if wp.leg.precise {
                    self.tuning.stop_m
                } else {
                    reach
                };
                let reached = self.aligned && frame.remaining <= done_within;
                if reached && wp.leg.precise && !self.on_target(&frame, robot_theta) {
                    self.fault = Some(PathFault {
                        leg: self.current_index,
                        fault: LegFault::Missed,
                    });
                    return false;
                }
                // How far along the leg is no word on how near the node: the robot
                // may be beside it, as far as its limits allow or, without any, at
                // any distance.
                if reached
                    && !wp.leg.precise
                    && wp.distance_to(robot_x, robot_y) > self.arrival(wp)
                    && self.stands_at(self.current_index, origin)
                {
                    self.fault = Some(PathFault {
                        leg: self.current_index,
                        fault: LegFault::Aside,
                    });
                    return false;
                }
                reached
            }
        };
        let curved = matches!(track, Some(Track::Curve { .. }));
        if !self.avoiding
            && self.strayed(
                origin,
                wp,
                (frame.as_ref(), curved),
                robot_x,
                robot_y,
                robot_theta,
            )
        {
            self.fault = Some(PathFault {
                leg: self.current_index,
                fault: LegFault::Deviated,
            });
            return false;
        }
        if !arrived {
            return false;
        }
        self.origin = Some((wp.x, wp.y));
        self.aligned = false;
        self.progress_s = 0.0;
        self.current_index += 1;
        // Take the next leg up on this cycle: whether the robot is aligned with it
        // already, or past its end too. Left to the next cycle, this cycle's
        // command would be the turn of a leg not yet aligned, a standstill at a
        // join the robot drives through.
        self.advance_if_arrived(robot_x, robot_y, robot_theta);
        true
    }

    /// Takes the path up again at `(x, y, theta)` once a person has had the robot,
    /// which took the path at `start`: finds the leg it stands on and goes on from
    /// there. `moved`: it does not stand where it came to a stand itself.
    ///
    /// Looked for from the leg it was on to the end of what is released, the nearest
    /// one, the earlier where two are as near. Not behind: the fleet gives the nodes
    /// a robot has passed to others, so one put back there drives them only on a new
    /// route. A robot at the end of what is released has only that place to stand at,
    /// and before its first leg is released, only the place that one starts from.
    ///
    /// A robot that was moved turns to its leg's heading before it drives. It is no
    /// longer on its path, and `false` comes back with the path left as it was, where
    /// it stands farther from it than [`LegDeviation::line_m`], or faces off a leg it
    /// may not turn on: one that allows no turn at its start, or a precise one past
    /// its start, inside equipment, where it must also stand within
    /// [`NODE_PRECISE_M`] of the line. See ADR-018.
    pub fn take_up_again(
        &mut self,
        (x, y, theta): (f64, f64, f64),
        start: (f64, f64),
        moved: bool,
    ) -> bool {
        let len = self.waypoints.len();
        let count = self.released.map_or(len, |count| count.min(len));
        if self.avoiding || self.current_index >= len {
            return true;
        }
        let from = |index: usize| match index.checked_sub(1) {
            _ if index == self.current_index && self.origin.is_some() => {
                self.origin.unwrap_or(start)
            }
            Some(before) => (self.waypoints[before].x, self.waypoints[before].y),
            None => self.waypoints[0].from.unwrap_or(start),
        };
        if self.waits() {
            let next = &self.waypoints[self.current_index];
            let (end_x, end_y) = match self.current_index.checked_sub(1) {
                Some(before) => (self.waypoints[before].x, self.waypoints[before].y),
                None => from(0),
            };
            let origin = from(self.current_index);
            let frame = self.track(origin, next).ok().flatten();
            let frame = frame.map(|track| track.frame(x, y, 0.0));
            return !moved
                || (x - end_x).hypot(y - end_y) <= self.stands_within(next)
                    && self.may_align(self.current_index, origin, frame.as_ref(), (x, y, theta));
        }
        let mut found = (f64::INFINITY, self.current_index);
        for index in self.current_index..count {
            let away = self.distance_from_leg(index, from(index), (x, y));
            if away
                < found.0
                    - if found.0.is_finite() {
                        NODE_PRECISE_M
                    } else {
                        0.0
                    }
            {
                found = (away, index);
            }
        }
        let (away, mut index) = found;
        if moved && away > self.stands_within(&self.waypoints[index]) {
            return false;
        }
        // At a leg's end already, the robot goes on with the next: turned to this
        // one's heading first, it would turn twice.
        while moved
            && index + 1 < len
            && !self.waypoints[index].leg.precise
            && self.waypoints[index].distance_to(x, y) < self.arrival(&self.waypoints[index])
        {
            index += 1;
        }
        let origin = from(index);
        let along = self
            .track(origin, &self.waypoints[index])
            .ok()
            .flatten()
            .map(|track| track.frame(x, y, 0.0));
        if moved && index < count {
            // Past the end already, it would only turn there to find it is not there.
            let past = along.is_some_and(|frame| frame.remaining <= 0.0)
                && self.stands_at(index, origin)
                && self.waypoints[index].distance_to(x, y) > self.arrival(&self.waypoints[index]);
            if past || !self.may_align(index, origin, along.as_ref(), (x, y, theta)) {
                return false;
            }
        }
        self.aligned = self.aligned && !moved;
        self.origin = Some(origin);
        self.progress_s = along.map_or(0.0, |frame| frame.s);
        self.current_index = index;
        true
    }

    /// Lets the robot off [`LegFault::Aside`], its path left as it was. Returns whether
    /// that was the fault.
    pub fn forgive_aside(&mut self) -> bool {
        let aside = self.fault.is_some_and(|f| f.fault == LegFault::Aside);
        if aside {
            self.fault = None;
        }
        aside
    }

    /// How far from the leg to `wp` a robot a person moved still stands on it, m: the
    /// limit its model sets. A model that sets none is not watched for straying as it
    /// drives, but is still judged once moved: it has only left the path's nodes'
    /// arrival distance, within which the layout counts a robot as at its place.
    fn stands_within(&self, wp: &Waypoint) -> f64 {
        let line = self
            .tuning
            .deviation
            .map_or_else(|| self.arrival(wp), |limit| limit.line_m);
        if wp.leg.precise {
            line.min(NODE_PRECISE_M)
        } else {
            line
        }
    }

    /// How far `(x, y)` lies from the leg `index`, which starts at `from`, as it is
    /// drawn, m.
    fn distance_from_leg(&self, index: usize, from: (f64, f64), (x, y): (f64, f64)) -> f64 {
        let wp = &self.waypoints[index];
        let Some(curve) = &wp.curve else {
            return segment_distance(from, (wp.x, wp.y), (x, y));
        };
        let on = curve.locate(x, y, 0.0);
        let beyond = (-on.s).max(on.s - curve.length()).max(0.0);
        on.offset.hypot(beyond)
    }

    /// Whether a robot a person left at `(x, y, theta)` on the leg `index`, which
    /// starts at `from` and whose track is seen as `frame`, may come to the heading
    /// the leg is driven at: it has it already, or may turn to it where it stands.
    fn may_align(
        &self,
        index: usize,
        from: (f64, f64),
        frame: Option<&Frame>,
        (x, y, theta): (f64, f64, f64),
    ) -> bool {
        let wp = &self.waypoints[index];
        let Some(frame) = frame else {
            return self.pivots || self.heads_for(wp, x, y, theta);
        };
        let error = kinematics::delta_theta(theta, self.aligned_heading(frame, from)).abs();
        if wp.leg.precise && frame.s > NODE_PRECISE_M {
            return error <= self.tuning.align_rad;
        }
        (wp.leg.turn_at_start && self.pivots) || error <= self.tuning.depart_rad
    }

    /// Where the current leg to `wp` starts before a cycle has set it: the start
    /// the path's first waypoint names, else where the robot stands.
    fn first_start(&self, wp: &Waypoint, robot_x: f64, robot_y: f64) -> (f64, f64) {
        match wp.from {
            Some(from) if self.current_index == 0 => from,
            _ => (robot_x, robot_y),
        }
    }

    /// The heading the leg from `from` to `wp` starts with, or `None` for a leg
    /// without an attitude rule.
    ///
    /// # Errors
    /// The leg is one this robot cannot drive.
    pub fn heading_of(&self, from: (f64, f64), wp: &Waypoint) -> Result<Option<f64>, LegFault> {
        self.track(from, wp)
            .map(|track| track.map(|t| t.start_heading()))
    }

    /// Remaining waypoint count.
    #[must_use]
    pub fn remaining(&self) -> usize {
        self.waypoints.len().saturating_sub(self.current_index)
    }

    // ── Private ────────────────────────────────────────────────────

    /// How fast the robot may drive `here` metres along the leg from `from` to
    /// `wp`, with `remaining` left of it, which gives way to the next `gives_way`
    /// short of its end: the limit, and the speed it may drive at to stop where it
    /// stops ahead along the path (infinite where it does not stop ahead). The limit is the
    /// follower's top speed, the leg's limit, the bends of its curve, and every
    /// slower leg and bend ahead, slowed into over the way to where it begins at
    /// the rate each stretch of it allows ([`Self::rate_on`]): round a bend, no
    /// faster than the turn can follow. A bend of curvature `k` allows `√(a / k)`
    /// at the lateral acceleration `a` allowed.
    /// They are kept apart because a precise approach's least speed may lift the
    /// robot above the distance left, never above the limit.
    ///
    /// Every leg ahead counts, not the next alone: a short leg between does not
    /// leave room to slow from full speed into a slow one past it. The way to a leg
    /// is measured along the waypoints, and along a curve its arc length, to where
    /// the leg before it gives way. A curve's pieces past the distance the robot
    /// needs to stop from the speed found so far hold nothing back and are not
    /// read. One pass, without allocating.
    ///
    /// The robot comes down to a stop only toward a waypoint where it must stop
    /// ([`Self::stops_after`]), along the braking curve of its rate; through a
    /// smooth join it drives on. Without a rate it cannot look ahead, and comes
    /// down to the distance left, in m/s, toward every one.
    ///
    /// A stop, at the end of this leg or ahead, does not end the look ahead at once:
    /// the robot takes the next leg within the stop's arrival distance, still moving
    /// at about that many m/s, so the next leg's limit and bends hold where it
    /// begins. Legs past that one hold nothing back: the robot stands to turn onto
    /// it first.
    #[allow(
        clippy::too_many_lines,
        reason = "one pass along the way ahead: every stretch, join and stop it reads holds against the room laid down before it"
    )]
    fn top_speed(
        &self,
        (from, wp): ((f64, f64), &Waypoint),
        remaining: f64,
        here: f64,
        gives_way: f64,
    ) -> (f64, f64) {
        let own = out_of_bands(
            &self.bands,
            wp.leg
                .speed_limit
                .map_or(self.max_linear, |limit| limit.min(self.max_linear))
                .min(self.speed_cap),
        );
        let stops_here = self.stops_after(self.current_index, from);
        let stop = if self.slow_down.is_none() || stops_here {
            remaining.max(0.0)
        } else {
            f64::INFINITY
        };
        let lateral = self.lateral_accel();
        let turn = TURN_HEADROOM * self.max_angular.min(self.turn_speed);
        // A bend allows what its lateral acceleration does, and how fast the turn
        // the robot drives it by may change where the curvature does: by `k'·v²`
        // at a steady speed. Where the robot turns round it, also what its turn
        // does and what its outer wheel does; where it slides with one heading,
        // how fast its velocity may change. What a load holds it to across the way
        // holds either, with room left to steer back by.
        let lever = self.wheel_lever / TURN_HEADROOM;
        let across = TURN_HEADROOM * self.lateral_hold;
        let slide = (TURN_HEADROOM * self.slide_rate).min(across);
        let bend = |stretch: Stretch, leg: &Waypoint| match lateral {
            Some(a) if stretch.k > 0.0 => {
                let k = stretch.k;
                let rising = if stretch.rise > 0.0 {
                    at_own_speed(stretch.rise.sqrt().recip(), self.bend_reach(leg))
                } else {
                    f64::INFINITY
                };
                if self.turns_round(leg) {
                    (a.min(across) / k)
                        .sqrt()
                        .min(turn / k)
                        .min(self.max_linear / k.mul_add(lever, 1.0))
                        .min(rising)
                } else {
                    (a.min(slide) / k).sqrt().min(rising)
                }
            }
            _ => f64::INFINITY,
        };
        let Some(slow_down) = self.slow_down else {
            // Without a rate, only the bend where the robot stands.
            let now = wp
                .curve
                .as_ref()
                .and_then(|c| c.stretches_from(here.max(0.0)).next())
                .map_or(f64::INFINITY, |stretch| bend(stretch, wp));
            return (out_of_bands(&self.bands, own.min(now)), stop);
        };
        let decel = slow_down.planned();
        let rate_here = wp
            .curve
            .as_ref()
            .and_then(|c| c.stretches_from(here.max(0.0)).next())
            .map_or(decel, |stretch| self.rate_on(decel, stretch.k, wp));
        // Under a jerk a point ahead holds the robot by the step it is to take from
        // the state it is in; the slowest such step is the command's, and is noted
        // for the shaper. A point no step lands on holds as without a jerk.
        let speed = self.speed_now;
        // A precise leg's approach, down to creeping, is the precise stop's to
        // close at creeping and settling speeds, not a slowdown's to plan.
        let approaching = wp.leg.precise
            && remaining <= self.tuning.approach_zone_m
            && speed <= self.tuning.creep_mps;
        let planning = slow_down.jerk.is_finite() && speed.is_finite() && !approaching;
        // Whether a point limited to `limit`, `room` ahead, blocks a band above the
        // robot: from its high end, reached at its rate after building that up,
        // the robot could not come down onto the limit, a period late, in the room
        // left. See [`Self::band_blocked`].
        let blocks = |limit: f64, room: f64| {
            let (r, j, t) = (rate_here, slow_down.jerk, slow_down.period_s);
            for band in self
                .bands
                .iter()
                .filter(|b| speed < b.high_mps && limit <= b.low_mps)
            {
                let (high, m) = (band.high_mps, band.min_accel_mps2);
                let ramp = if j.is_finite() { speed * m / j } else { 0.0 };
                let climb = high.mul_add(high, -speed * speed) / (2.0 * m) + ramp;
                let needed = r * high.mul_add(t, landing(high, m, limit, r, j));
                if needed > r.mul_add(-climb, room) {
                    self.band_blocked
                        .set(self.band_blocked.get().min(band.low_mps));
                }
            }
        };
        let within = |limit: f64, room: f64, way: &Room| {
            let limit = out_of_bands(&self.bands, limit);
            if room > 0.0 {
                blocks(limit, room);
            }
            // With no room, at or past the point, its limit is the robot's target.
            let note = |top: f64| self.braking_top.set(self.braking_top.get().min(top));
            if !planning || room <= 0.0 {
                let held = slow_down.within(limit, room, rate_here);
                self.ceiling.set(self.ceiling.get().min(held));
                note(held);
                return held;
            }
            let held = match slow_down.braking(limit, room, way.ramp_rate(rate_here), speed) {
                Braking::Free => {
                    note(
                        slow_down
                            .free_step(speed)
                            .max(slow_down.within(limit, room, rate_here)),
                    );
                    return f64::INFINITY;
                }
                held_back @ (Braking::Step(next) | Braking::Forced(next)) => {
                    if matches!(held_back, Braking::Forced(_)) {
                        self.overran.set(true);
                    }
                    if self.planned.get().is_none_or(|(held, _)| next < held) {
                        let accel = 2.0 * (next - speed) / slow_down.period_s - slow_down.accel;
                        self.planned.set(Some((next, accel)));
                        self.goal.set(limit);
                    }
                    next
                }
                Braking::Overrun => {
                    self.overran.set(true);
                    let held = slow_down.within(limit, room, rate_here);
                    self.ceiling.set(self.ceiling.get().min(held));
                    held
                }
            };
            note(held);
            held
        };
        // Whether a stop `room` ahead would hold the robot back no more than `top`:
        // a point there, or farther on, holds nothing back.
        //
        // Under a jerk a stop is not the hardest point to land on: coming down onto
        // a limit with the deceleration dying away there takes longer, a little
        // above standing, than onto standing itself, the longest at `r² / 2j`
        // slowing down the whole rate, at a third of the speed short of it. Each is
        // asked, no faster than the robot moves, or than one at the high end of a
        // band above it would: a point there may block the band (`band_blocked`).
        let reach = self
            .bands
            .iter()
            .find(|b| speed < b.high_mps)
            .map_or(speed, |b| b.high_mps);
        let beyond = |room: f64, top: f64, way: &Room| {
            if planning && room > 0.0 {
                let r = way.ramp_rate(rate_here);
                [0.0, r * r / (2.0 * slow_down.jerk), reach / 3.0, reach]
                    .into_iter()
                    .all(|limit| {
                        slow_down.braking(limit.min(reach), room, r, reach) == Braking::Free
                    })
            } else {
                slow_down.within(0.0, room, rate_here) >= top
            }
        };
        // The room in the last `back` metres of `leg`, and past its start at the
        // rate on a line.
        let tail = |leg: &Waypoint, back: f64| match &leg.curve {
            Some(curve) => {
                let length = curve.length();
                curve
                    .stretches_from((length - back).max(0.0))
                    .map(|st| self.rate_on(decel, st.k, leg) * (st.to - st.from))
                    .sum::<f64>()
                    + decel * (back - length).max(0.0)
            }
            None => decel * back,
        };
        let mut top = own;
        self.ceiling.set(self.ceiling.get().min(own));
        let mut way = Room::default();
        // Lays down a curve's stretches from `from` on, holding the speed to each
        // bend's where the robot takes it, `early` of room before the way read so
        // far ends, and the first's where it turns into it, `entry` before. Once
        // one lies past the reach of the speed found so far, nothing further holds
        // anything back and the way is read no farther.
        let stretches_of = |leg: &Waypoint,
                            curve: &LegCurve,
                            (from, early, entry): (f64, f64, f64),
                            top: &mut f64,
                            way: &mut Room| {
            if way.past {
                return;
            }
            for (i, stretch) in curve.stretches_from(from).enumerate() {
                let back = if i == 0 { early.max(entry) } else { early };
                let room = (way.room - back).max(0.0);
                if beyond(room, *top, way) {
                    way.past = true;
                    return;
                }
                *top = top.min(within(bend(stretch, leg), room, way));
                way.over(
                    stretch.to - stretch.from,
                    self.rate_on(decel, stretch.k, leg),
                );
            }
        };
        // Holds the speed to `limit` where the way read so far ends, less `back`
        // of room: nothing once the way lies past the robot's reach.
        let hold = |limit: f64, back: f64, top: &mut f64, way: &Room| {
            if !way.past {
                *top = top.min(within(limit, (way.room - back).max(0.0), way));
            }
        };
        // Comes down to a stop `back` of room before the way read so far ends, where
        // the leg there gives way and the robot is to stand already: past it the
        // next leg asks for no speed, and at the path's end what speed is left is
        // cut to nothing at once. As far as the robot can slow down at all: one that
        // cannot keeps to the distance left alone. One that can comes down to a stop
        // at a waypoint that is not precise along its braking curve, not to the
        // distance left in m/s: that law closes on a stop by half the way every 0.7 s,
        // seconds more for every stand at a node's centre. A precise leg's end keeps
        // to the distance left as well: its approach creeps over its last stretch,
        // and comes into it no faster than that. The robot still closes on the point
        // at the settling speed, or a robot a hair short of it would stand there for
        // good; the braking curve, a period late, carries it past the point within a
        // period, so that speed holds only there. Under a jerk the step that lands on
        // the stop holds the robot back, not the distance left as well: that would
        // take hold short of the stop at once, the deceleration at no rate the jerk
        // allows. And it lands on the
        // settling speed, which the robot closes at, not on standing: landing below
        // the speed it is held up to, no step would ever land.
        let settle = self.tuning.settle_mps;
        let stop_at = |distance: f64, back: f64, way: &Room, precise: bool| {
            let floor = settle.min(distance);
            let mut down = if planning || (decel > 0.0 && !precise) {
                f64::INFINITY
            } else {
                distance
            };
            if decel > 0.0 {
                hold(if planning { floor } else { 0.0 }, back, &mut down, way);
                down = down.max(floor);
            }
            down
        };
        let current = self.current_index;
        let before = current.checked_sub(1).and_then(|i| self.waypoints.get(i));
        // Short of the leg's start the robot is still on the leg before, which it
        // gave up within its arrival distance: the rest of that leg's bends hold.
        if here < 0.0 {
            match before.and_then(|b| Some((b, b.curve.as_ref()?))) {
                Some((before, curve)) => {
                    stretches_of(
                        before,
                        curve,
                        (curve.length() + here, 0.0, 0.0),
                        &mut top,
                        &mut way,
                    );
                }
                None => way.over(-here, decel),
            }
        }
        // The room back from the join behind or just ahead to where the robot
        // turns in on it: none once the robot is past it.
        let mut turning_in = 0.0;
        if let Some(before) = before {
            let (limit, half) = self.join_limit(current - 1);
            if here < half {
                // The join lies where the way read so far ends, or behind the robot.
                let back = if here < 0.0 {
                    tail(before, half)
                } else {
                    f64::INFINITY
                };
                hold(limit, back, &mut top, &way);
                turning_in = back;
            }
        }
        // The leg from where the robot stands, or from its start short of it, its
        // bends from where the robot turns into them.
        match &wp.curve {
            Some(curve) => {
                stretches_of(
                    wp,
                    curve,
                    (here.max(0.0), 0.0, turning_in),
                    &mut top,
                    &mut way,
                );
            }
            None => way.over((remaining - (-here).max(0.0)).max(0.0), decel),
        }
        // To the end of the leg before `next`, and how short of it that leg gives way.
        let (mut along, mut short, mut end) = (remaining, gives_way, (wp.x, wp.y));
        // The distance to the first stop, once found: the leg after it is the last
        // read.
        let mut stopped = None;
        if stops_here {
            stopped = Some(stop_at(stop, tail(wp, gives_way), &way, wp.leg.precise));
        } else {
            let (limit, half) = self.join_limit(current);
            hold(limit, tail(wp, half), &mut top, &way);
        }
        let mut last = wp;
        for (index, next) in self
            .waypoints
            .iter()
            .enumerate()
            .skip(self.current_index + 1)
        {
            // The robot takes the next leg `short` before the last one ends, and
            // its bends from where it turns into them, if farther back: slowing
            // there, its turn would fall behind the one it turns in on.
            let early = tail(last, short);
            if let Some(limit) = next.leg.speed_limit {
                hold(limit, early, &mut top, &way);
            }
            along += if let Some(curve) = &next.curve {
                let turning_in = tail(last, short.max(self.join_limit(index - 1).1));
                stretches_of(next, curve, (0.0, early, turning_in), &mut top, &mut way);
                curve.length()
            } else {
                let length = (next.x - end.0).hypot(next.y - end.1);
                if !way.past {
                    way.over(length, decel);
                }
                length
            };
            // The robot takes the leg after a stop within the stop's arrival
            // distance, still moving: that leg's limit and bends hold where it
            // begins. Past it the robot has stood to turn, and looks ahead afresh.
            if let Some(stop) = stopped {
                return (top, stop);
            }
            if self.stops_after(index, end) {
                let back = tail(next, self.gives_way(index, end));
                stopped = Some(stop_at(along, back, &way, next.leg.precise));
            } else {
                let (limit, half) = self.join_limit(index);
                hold(limit, tail(next, half), &mut top, &way);
            }
            short = self.gives_way(index, end);
            end = (next.x, next.y);
            last = next;
        }
        (top, stopped.unwrap_or(stop))
    }

    /// Whether the leg the robot drives now has it slide along its bends with one
    /// heading rather than turn round them.
    #[must_use]
    pub fn slides(&self) -> bool {
        self.waypoints
            .get(self.current_index)
            .is_some_and(|wp| !self.turns_round(wp))
    }

    /// Whether the robot turns round a bend of `leg` as it drives it, its heading
    /// following the curve, rather than sliding along it with one heading.
    fn turns_round(&self, leg: &Waypoint) -> bool {
        self.kinematics != KinematicsModel::Mecanum
            || !matches!(leg.leg.attitude, Attitude::Fixed { .. })
    }

    /// How fast the robot's turn rate may change driving a bend, rad/s²: the share
    /// of it a bend may take, the rest left to close on the track. Turning in at
    /// the whole of it, every correction on the way would be cut short, and the
    /// turn fall behind.
    fn bend_turn_rate(&self) -> f64 {
        TURN_HEADROOM * self.turn_rate
    }

    /// How fast the turn the robot drives `leg`'s bends by may change, rad/s²: its
    /// heading's ([`Self::bend_turn_rate`]) where it turns round them, its
    /// velocity's ([`Self::set_slide_turn`]) at the same share where it slides.
    fn bend_rate(&self, leg: &Waypoint) -> f64 {
        if self.turns_round(leg) {
            self.bend_turn_rate()
        } else {
            TURN_HEADROOM * self.slide_turn.unwrap_or(f64::INFINITY)
        }
    }

    /// How fast the turn the robot drives `leg`'s bends by may change at a speed
    /// `v`, as [`Self::bend_rate`] at the speed it has now: `min(r, j / v)`, the
    /// pair `(r, j)` returned, each at [`TURN_HEADROOM`], infinite where nothing
    /// bounds it. See [`Self::set_turn_reach`].
    fn bend_reach(&self, leg: &Waypoint) -> (f64, f64) {
        let jerk = |lateral: f64| TURN_HEADROOM * lateral / 2.0;
        match (self.turns_round(leg), self.turn_reach) {
            (true, Some((free, lateral))) => (TURN_HEADROOM * free, jerk(lateral)),
            (true, None) => (self.bend_turn_rate(), f64::INFINITY),
            (false, _) if self.slide_turn.is_none() => (f64::INFINITY, f64::INFINITY),
            (false, Some((_, lateral))) => (f64::INFINITY, jerk(lateral)),
            (false, None) => (self.bend_rate(leg), f64::INFINITY),
        }
    }

    /// How fast the robot may change its speed, m/s², on a stretch of `leg` whose
    /// tightest curvature is `k`, at `rate` on a line. Round a bend its turn
    /// `ω = v·k` changes by `k·v̇` with its speed, which the turn must follow:
    /// `v̇ ≤ α / k` at the bend's rate ([`Self::bend_rate`]).
    fn rate_on(&self, rate: f64, k: f64, leg: &Waypoint) -> f64 {
        if k > 0.0 {
            rate.min(self.bend_rate(leg) / k)
        } else {
            rate
        }
    }

    /// [`Self::turn_follows`] for a command whose limit is `speed`, m/s, noting it as
    /// where the bound on the way up levels off ([`Self::levels_off_at`]) while the
    /// bound holds and no point ahead planned the step.
    fn turn_bounds(&self, wp: &Waypoint, here: f64, speed: f64) -> (f64, f64) {
        let bounds = self.turn_follows(wp, here);
        if bounds.1.is_finite() && self.planned.get().is_none() {
            self.levels_off.set(speed);
        }
        bounds
    }

    /// The speeds the robot may change to over the next period, `here` metres
    /// along `wp`, the least and the most, m/s: on a bend, the speed it has now
    /// less or plus what the turn it drives it by can follow ([`Self::rate_on`])
    /// over the bends it reaches in that period, the leg before's still where it
    /// has not yet left it. Off a curve, or before its speed and period are set,
    /// no bounds: slowing down into a bend is the look ahead's
    /// ([`Self::top_speed`]).
    fn turn_follows(&self, wp: &Waypoint, here: f64) -> (f64, f64) {
        let free = (0.0, f64::INFINITY);
        let Some(slow_down) = self.slow_down else {
            return free;
        };
        if !self.speed_now.is_finite() {
            return free;
        }
        let reach = self.speed_now * slow_down.period_s;
        let tightest = |leg: &Waypoint, from: f64, to: f64| {
            leg.curve.as_ref().map_or(0.0, |curve| {
                curve
                    .stretches_from(from)
                    .take_while(|st| st.from <= to)
                    .map(|st| st.k)
                    .fold(0.0, f64::max)
            })
        };
        let mut rate = self.rate_on(f64::INFINITY, tightest(wp, here.max(0.0), here + reach), wp);
        if here < 0.0
            && let Some(before) = self
                .current_index
                .checked_sub(1)
                .and_then(|i| self.waypoints.get(i))
            && let Some(curve) = &before.curve
        {
            let from = curve.length() + here;
            let k = tightest(before, from, from + reach);
            rate = rate.min(self.rate_on(f64::INFINITY, k, before));
        }
        if rate.is_finite() {
            let step = rate * slow_down.period_s;
            ((self.speed_now - step).max(0.0), self.speed_now + step)
        } else {
            free
        }
    }

    /// The fastest the robot may drive through the join at the end of leg
    /// `index`, where the curvature steps by `Δk` into the next (m/s), and half the
    /// length it holds over (m). Turning in over the length `L = v²·Δk / α` its
    /// turn rate needs at `α`, centred on the join, it runs inside the bend by
    /// `L²·Δk / 24`; kept within [`LegTuning::join_offset_m`] `e`,
    /// `v ≤ (24·α²·e / Δk³)^¼`, `α` the slower of the two legs' bend rates
    /// ([`Self::bend_rate`]): the heading's turn, or the velocity's where the robot
    /// slides. It holds from `L / 2` before the join to `L / 2` after: faster
    /// anywhere in between, the turn would have to change faster than `α` allows.
    /// A join with no step, or a robot whose turn changes at once, has none; one
    /// whose turn cannot change at all passes no step.
    fn join_limit(&self, index: usize) -> (f64, f64) {
        let ends = |i: usize| {
            self.waypoints
                .get(i)
                .and_then(|w| w.curve.as_ref())
                .map_or((0.0, 0.0), LegCurve::end_curvatures)
        };
        if index + 1 >= self.waypoints.len() {
            return (f64::INFINITY, 0.0);
        }
        let step = (ends(index + 1).0 - ends(index).1).abs();
        if step <= 0.0 {
            return (f64::INFINITY, 0.0);
        }
        let (r0, j0) = self.bend_reach(&self.waypoints[index]);
        let (r1, j1) = self.bend_reach(&self.waypoints[index + 1]);
        let (r, j) = (r0.min(r1), j0.min(j1));
        // `(24·α²·e / Δk³)^¼ = c·√α`, the turn's rate taken at the limit itself.
        let c = self.join_speed(step, 1.0);
        let limit = at_own_speed(c, (r, j));
        let rate = r.min(j / limit);
        let half = if limit.is_finite() && rate > 0.0 {
            limit * limit * step / (2.0 * rate)
        } else {
            0.0
        };
        (limit, half)
    }

    /// The fastest the robot may pass a join where the curvature steps by `step`
    /// (1/m), its turn changing at `rate` (rad/s²). See [`Self::join_limit`].
    fn join_speed(&self, step: f64, rate: f64) -> f64 {
        if step <= 0.0 || !rate.is_finite() {
            return f64::INFINITY;
        }
        (24.0 * rate * rate * self.tuning.join_offset_m / (step * step * step))
            .sqrt()
            .sqrt()
    }

    /// How far the heading to keep leads the track's where the robot stands, and
    /// the turn per metre to feed forward, `frame.s` metres along the leg from
    /// `from` at `along` m/s: the path's heading and its turn, each averaged over
    /// the length the robot's turn rate needs to take the tightest bend about it,
    /// centred where it stands. Averaging a step in curvature over that length
    /// makes it the ramp the robot can drive, so it turns in ahead of a bend and
    /// out after it. The heading is the leg's start heading plus the path's turn,
    /// so short of the leg's start it is still the leg before's. With no length to
    /// average over, the path's heading where the robot stands; on a track whose
    /// heading does not follow it, the track's own.
    fn turning(&self, frame: &Frame, from: (f64, f64), along: f64) -> (f64, f64) {
        if !frame.follows {
            return (0.0, frame.turn_per_m);
        }
        match self.turn_about(from, frame.s, along, self.bend_turn_rate()) {
            Some((mean, per_m)) => (
                kinematics::delta_theta(frame.heading, frame.start + mean),
                per_m,
            ),
            // The path's own heading where the robot stands, which short of the
            // leg's start is still the leg before's.
            None => (
                kinematics::delta_theta(
                    frame.heading,
                    frame.start + self.turned_along(from, frame.s),
                ),
                frame.turn_per_m,
            ),
        }
    }

    /// How far the way a robot that slides round its bends is sent turns from its
    /// track's where it stands, `frame.s` metres along the leg from `from` at
    /// `along` m/s, rad: the path's turn averaged as [`Self::turning`] does the
    /// heading's, over the length its velocity's turn needs ([`Self::bend_rate`]),
    /// so the way turns in ahead of a bend and out after it, less the turn the
    /// track's way has where the robot stands; and the turn per metre over that
    /// length, the way's turn to feed forward. With no length to average over, the
    /// path's own way and turn where the robot stands. Short of the leg's start,
    /// the path is the bend of the leg before that runs on into it, not the line
    /// drawn back; after a stop it is that line.
    fn sliding_lead(
        &self,
        frame: &Frame,
        from: (f64, f64),
        along: f64,
        wp: &Waypoint,
    ) -> (f64, f64) {
        let length = (frame.s + frame.remaining).max(0.0);
        let drawn = self.turned_along(from, frame.s.clamp(0.0, length));
        let stood = frame.s < 0.0
            && self.current_index.checked_sub(1).is_none_or(|index| {
                let start = index
                    .checked_sub(1)
                    .map_or(&self.waypoints[index], |i| &self.waypoints[i]);
                self.stops_after(index, (start.x, start.y))
            });
        if stood {
            return (0.0, 0.0);
        }
        self.turn_about(from, frame.s, along, self.bend_rate(wp))
            .map_or_else(
                || {
                    const NEAR_M: f64 = 0.01;
                    let turned = |at: f64| self.turned_along(from, at);
                    (
                        turned(frame.s) - drawn,
                        (turned(frame.s + NEAR_M) - turned(frame.s - NEAR_M)) / (2.0 * NEAR_M),
                    )
                },
                |(mean, per_m)| (mean - drawn, per_m),
            )
    }

    /// The way, rad in the world, a robot that slides round its bends is sent one
    /// period on, where its way of travel is held ([`Self::set_slide_turn`]): the
    /// way it travels now, turned at the rate the
    /// path's turn feeds forward plus what closes on the way wanted within the
    /// share of the jerk a bend leaves, no faster than the sliding rate allows nor
    /// pushes the load across its way past what it holds the robot to
    /// ([`Self::set_lateral_hold`]).
    /// The way wanted is the track's, led into and out of bends
    /// ([`Self::sliding_lead`]) and steered back onto the track as a robot that
    /// turns is. Its shaper reads the rate from it and changes it no faster than
    /// the jerk allows, as a turning robot's does its turn: the push across the
    /// way then changes smoothly whatever the correction. `None` on a leg it turns
    /// round, with its way not held, or before its period and velocity are known:
    /// the way is then sent as wanted.
    fn slide_way(
        &self,
        frame: &Frame,
        (from, wp): ((f64, f64), &Waypoint),
        theta: f64,
        speed: f64,
    ) -> Option<f64> {
        if self.turns_round(wp) {
            return None;
        }
        let slide_turn = self.slide_turn?;
        let period = self
            .slow_down
            .as_ref()
            .map(|s| s.period_s)
            .filter(|p| *p > 0.0)?;
        let (linear, lateral) = self.velocity_now?;
        let now = linear.hypot(lateral);
        // The way turns at the speed the robot moves, not one asked of it: a
        // speed asked far above it, a slowdown ahead having let go, would turn the
        // way that many times over.
        let moving = speed.min(now);
        let pace = moving.max(self.tuning.creep_mps).max(MIN_PACE_MPS);
        let steer = (self.tuning.line_gain * frame.offset / pace)
            .atan()
            .clamp(-self.tuning.depart_rad, self.tuning.depart_rad);
        let (lead, per_m) = self.sliding_lead(frame, from, speed, wp);
        let wanted = frame.uy.atan2(frame.ux) + lead - steer;
        if now <= SLIDE_MIN_MPS {
            return Some(wanted);
        }
        let way = theta + lateral.atan2(linear);
        let turn_max = self.slide_rate.min(self.lateral_hold) / now;
        let fed = moving * per_m;
        // The way is read off the velocity the robot travelled at over the last
        // period, which held the path's way half a period back: compared as it
        // stands, a robot on its track would read as turned short of it, and
        // would hold off it outward by as much as that steers back.
        let way_now = fed.mul_add(period / 2.0, way);
        let closing = closing_turn(
            kinematics::delta_theta(way_now, wanted),
            self.angular_gain,
            (1.0 - TURN_HEADROOM) * slide_turn,
        );
        let rate = (fed + closing).clamp(-turn_max, turn_max);
        Some(rate.mul_add(period, way))
    }

    /// The path's turn from where the current leg starts at `from`, averaged over
    /// the length a turn changing at `rate` (rad/s²) needs at `along` m/s to take
    /// the tightest bend about the robot, centred `s` metres along the leg, and the
    /// turn per metre over that length; `None` with no length to average over.
    /// Averaging a step in curvature over that length makes it the ramp the turn
    /// can follow. Past a join, `along` is no faster than the robot passes it: far
    /// from one at speed, the length it will turn over there is not the one now.
    /// Nor is it faster than the robot moves now: leaving a slow bend for a faster
    /// line, the speed asked of the line would lengthen the ramp at once, back
    /// over the bend just left, and the robot would go on turning past its end.
    fn turn_about(&self, from: (f64, f64), s: f64, along: f64, rate: f64) -> Option<(f64, f64)> {
        const SAMPLES: u8 = 16;
        let index = self.current_index;
        let tightest = (index.saturating_sub(1)..=index + 2)
            .filter_map(|i| self.waypoints.get(i)?.curve.as_ref())
            .map(LegCurve::tightest)
            .fold(0.0, f64::max);
        let along = along
            .min(self.speed_now)
            .min(self.join_speed(tightest, rate));
        let window = if rate.is_finite() && rate > 0.0 {
            along * along * tightest / rate
        } else {
            0.0
        };
        if window <= MIN_LEG_M {
            return None;
        }
        let turned = |at: f64| self.turned_along(from, at);
        let start = s - window / 2.0;
        let mean = (0..SAMPLES)
            .map(|i| turned((f64::from(i) + 0.5).mul_add(window / f64::from(SAMPLES), start)))
            .sum::<f64>()
            / f64::from(SAMPLES);
        Some((mean, (turned(start + window) - turned(start)) / window))
    }

    /// How far the path's heading has turned `at` metres from where the current
    /// leg starts, behind it when negative, against the heading there: the curves'
    /// turns added up, a line adding none, and held past either end of the path.
    /// The current leg starts at `from`; a first leg already driven has lost its
    /// start and counts as having no length.
    fn turned_along(&self, from: (f64, f64), at: f64) -> f64 {
        let length = |i: usize| {
            let wp = &self.waypoints[i];
            if let Some(curve) = &wp.curve {
                return curve.length();
            }
            let start = if i == self.current_index {
                from
            } else {
                i.checked_sub(1)
                    .map_or((wp.x, wp.y), |p| (self.waypoints[p].x, self.waypoints[p].y))
            };
            (wp.x - start.0).hypot(wp.y - start.1)
        };
        let turned = |i: usize, s: f64| {
            self.waypoints[i]
                .curve
                .as_ref()
                .map_or(0.0, |c| c.turned_at(s))
        };
        let count = self.waypoints.len();
        let mut sum = 0.0;
        if at >= 0.0 {
            let mut start = 0.0;
            for i in self.current_index..count {
                let leg = length(i);
                if at <= start + leg || i + 1 == count {
                    return sum + turned(i, at - start);
                }
                sum += turned(i, leg);
                start += leg;
            }
        } else {
            let mut end = 0.0;
            for i in (0..self.current_index.min(count)).rev() {
                let leg = length(i);
                if at >= end - leg {
                    return sum - turned(i, leg) + turned(i, at - (end - leg));
                }
                sum -= turned(i, leg);
                end -= leg;
            }
        }
        sum
    }

    /// Whether the robot must stop at the waypoint `index`, the end of the path's
    /// leg `index`, which starts at `from`: at the end of what is released
    /// ([`Self::set_released`]), or where it stands whatever is released
    /// ([`Self::stands_at`]).
    fn stops_after(&self, index: usize, from: (f64, f64)) -> bool {
        self.released.is_some_and(|count| index + 1 >= count) || self.stands_at(index, from)
    }

    /// How close to the heading of the leg to `wp` a turn on the spot at its start
    /// brings the robot before it sets off (rad): [`LegTuning::align_rad`] into a
    /// precise leg, which ends inside equipment the robot does not correct in, and
    /// [`LegTuning::depart_rad`] into any other. Setting off inside the departure
    /// angle, the robot closes the rest on the way as it holds the leg's line,
    /// sooner than it would on the spot, and swings no wider off the line than its
    /// steering toward it may. See ADR-107.
    fn sets_off_within(&self, wp: &Waypoint) -> f64 {
        if wp.leg.precise {
            self.tuning.align_rad
        } else {
            self.tuning.depart_rad
        }
    }

    /// Whether the robot stands at the waypoint `index`, the end of the path's leg
    /// `index`, whatever is released: the path ends there, the leg is precise, a
    /// leg without a rule names a heading to turn to there, the leg after cannot be
    /// found drivable, or the two legs do not join smoothly, so the robot turns on
    /// the spot onto the next. They join smoothly where the heading one leg ends
    /// with is the one the next starts with, within the angle the next leg is taken
    /// without a turn: [`Self::sets_off_within`] for a leg that turns at its start,
    /// [`LegTuning::depart_rad`] for one that may not or has no rule. A leg without
    /// a rule runs along its chord. The leg starts at `from`.
    fn stands_at(&self, index: usize, from: (f64, f64)) -> bool {
        let (Some(wp), Some(next)) = (self.waypoints.get(index), self.waypoints.get(index + 1))
        else {
            return true;
        };
        let chord = |a: (f64, f64), b: &Waypoint| {
            let (dx, dy) = (b.x - a.0, b.y - a.1);
            (dx.hypot(dy) >= MIN_LEG_M).then(|| dy.atan2(dx))
        };
        let (ends, starts, within) = match (self.track(from, wp), self.track((wp.x, wp.y), next)) {
            (Ok(this), Ok(after)) => {
                if wp.leg.precise || (this.is_none() && wp.theta.is_some()) {
                    return true;
                }
                let within = if after.is_some() && next.leg.turn_at_start {
                    self.sets_off_within(next)
                } else {
                    self.tuning.depart_rad
                };
                (
                    this.map_or_else(|| chord(from, wp), |t| Some(t.end_heading())),
                    after.map_or_else(|| chord((wp.x, wp.y), next), |t| Some(t.start_heading())),
                    within,
                )
            }
            _ => return true,
        };
        !matches!((ends, starts), (Some(a), Some(b)) if kinematics::delta_theta(a, b).abs() <= within)
    }

    /// The lateral acceleration bends are driven at this cycle (m/s²): the model's,
    /// narrowed by the envelope; `None` for a model that drives no curve.
    fn lateral_accel(&self) -> Option<f64> {
        self.tuning
            .curve_lateral_accel
            .map(|a| a.max(0.0).min(self.lateral_cap))
    }

    /// How far `(x, y)` stands from the path as drawn, m, positive to the left of
    /// the way along, found against the current leg's track in `frame`. Short of
    /// the leg's start, where the robot took it within the leg before's arrival
    /// distance, the path there is still that leg: the current leg's line drawn
    /// back is not, where the leg before bends into it, and a robot closing on
    /// that line would cut the bend, by `d² / 2r` given up `d` before the end of
    /// one of radius `r`. So where the leg before runs on into this one along a
    /// curve, the distance is the curve's. At a stop the robot stood to turn onto
    /// this leg, and closes on its line.
    ///
    /// For a robot that moves any way it faces, which slides along the way given
    /// it. One that travels along its heading steers by a heading that already
    /// turns in ahead of each bend over the length its turn needs, and closes on
    /// the line drawn back as it does.
    fn path_offset(&self, frame: &Frame, x: f64, y: f64) -> f64 {
        self.bending_in(frame).map_or(frame.offset, |curve| {
            curve
                .locate(x, y, (curve.length() + frame.s).max(0.0))
                .offset
        })
    }

    /// The curve of the leg before, where the robot stands short of the current
    /// leg's start, in `frame`, on the way that curve runs on into it: the path
    /// there. `None` on the leg itself, after a stop, or behind a straight leg.
    fn bending_in(&self, frame: &Frame) -> Option<&LegCurve> {
        if frame.s >= 0.0 {
            return None;
        }
        let index = self.current_index.checked_sub(1)?;
        let before = &self.waypoints[index];
        let curve = before.curve.as_ref()?;
        // The leg before's start only matters to a straight leg, which this is not.
        (!self.stops_after(index, (before.x, before.y))).then_some(curve)
    }

    /// How near `wp` counts as reached at the end of a leg that is not precise,
    /// where the robot does not stand ([`Self::reach`]).
    fn arrival(&self, wp: &Waypoint) -> f64 {
        wp.arrival_m.unwrap_or(self.arrival_threshold)
    }

    /// How near its end the leg `index`, which starts at `from`, counts as reached
    /// when it is not precise: its waypoint's arrival distance, but no farther than
    /// [`LegTuning::node_stop_m`] where the robot stands there ([`Self::stands_at`]),
    /// so it turns on the spot at the node's centre. A stop at the end of what is
    /// released alone keeps the arrival distance: the robot drives on along its
    /// line once more is released. See ADR-107.
    fn reach(&self, index: usize, from: (f64, f64)) -> f64 {
        let Some(wp) = self.waypoints.get(index) else {
            return self.arrival_threshold;
        };
        let arrival = self.arrival(wp);
        if self.stands_at(index, from) {
            arrival.min(self.tuning.node_stop_m)
        } else {
            arrival
        }
    }

    /// How short of its end the leg `index`, which starts at `from`, gives way to
    /// the next: a precise leg with an attitude rule within the stop distance, any
    /// other where it is reached ([`Self::reach`]).
    fn gives_way(&self, index: usize, from: (f64, f64)) -> f64 {
        match self.waypoints.get(index) {
            Some(wp) if wp.leg.precise && wp.leg.attitude != Attitude::Free => self.tuning.stop_m,
            _ => self.reach(index, from),
        }
    }

    fn reset_progress(&mut self) {
        self.current_index = 0;
        self.origin = None;
        self.aligned = false;
        self.fault = None;
        self.progress_s = 0.0;
        self.released = None;
    }

    /// The track the leg from `from` to `wp` follows, or `None` for a straight
    /// leg without an attitude rule.
    ///
    /// A differential robot can only travel along its heading, so its
    /// fixed-heading leg runs through the end along the heading: the robot is
    /// pulled onto that axis on the way and arrives on it with the heading. A
    /// tangent leg with no length has no direction and is reached where the
    /// robot stands.
    fn track<'a>(&self, from: (f64, f64), wp: &'a Waypoint) -> Result<Option<Track<'a>>, LegFault> {
        if let Some(curve) = &wp.curve {
            return self.curve_track(curve, wp).map(Some);
        }
        let (dx, dy) = (wp.x - from.0, wp.y - from.1);
        let length = dx.hypot(dy);
        let direction = dy.atan2(dx);
        let omni = self.kinematics == KinematicsModel::Mecanum;
        let follows = matches!(wp.leg.attitude, Attitude::Tangent { .. });
        let (ux, uy, heading) = match wp.leg.attitude {
            Attitude::Free => return Ok(None),
            Attitude::Tangent { offset } => {
                if length < MIN_LEG_M {
                    return Ok(None);
                }
                let offset = kinematics::normalize_angle(offset);
                if !omni
                    && offset.abs() > OFFSET_EPS
                    && std::f64::consts::PI - offset.abs() > OFFSET_EPS
                {
                    return Err(LegFault::Kinematics);
                }
                (
                    dx / length,
                    dy / length,
                    kinematics::normalize_angle(direction + offset),
                )
            }
            Attitude::Fixed { heading } => {
                if length < MIN_LEG_M {
                    (heading.cos(), heading.sin(), heading)
                } else if omni {
                    (dx / length, dy / length, heading)
                } else {
                    if !self
                        .tuning
                        .holds_heading(self.kinematics, from, (wp.x, wp.y), heading)
                    {
                        return Err(LegFault::Kinematics);
                    }
                    let sign = kinematics::delta_theta(heading, direction).cos().signum();
                    (sign * heading.cos(), sign * heading.sin(), heading)
                }
            }
        };
        Ok(Some(Track::Line(Line {
            ux,
            uy,
            end_x: wp.x,
            end_y: wp.y,
            heading,
            length,
            follows,
        })))
    }

    /// The track of the leg to `wp` along `curve`, faced along without a rule. A
    /// robot that travels only along its heading drives a curve forward or
    /// backward, and cannot keep one heading round a bend.
    fn curve_track<'a>(&self, curve: &'a LegCurve, wp: &Waypoint) -> Result<Track<'a>, LegFault> {
        if wp.leg.precise || self.tuning.curve_lateral_accel.is_none() {
            return Err(LegFault::Curve);
        }
        let omni = self.kinematics == KinematicsModel::Mecanum;
        let hold = match wp.leg.attitude {
            Attitude::Free => Hold::Tangent(0.0),
            Attitude::Tangent { offset } => {
                let offset = kinematics::normalize_angle(offset);
                if !omni
                    && offset.abs() > OFFSET_EPS
                    && std::f64::consts::PI - offset.abs() > OFFSET_EPS
                {
                    return Err(LegFault::Kinematics);
                }
                Hold::Tangent(offset)
            }
            Attitude::Fixed { heading } if omni => Hold::Fixed(heading),
            Attitude::Fixed { .. } => return Err(LegFault::Kinematics),
        };
        Ok(Track::Curve { curve, hold })
    }

    /// Whether a robot at `(x, y, theta)` has left the leg from `origin` to `wp`:
    /// farther than [`LegDeviation::line_m`] from both the leg as drawn and the
    /// track a leg with an attitude rule holds, seen as `frame`, or aligned on such
    /// a leg and heading further off it than [`LegDeviation::heading_rad`]. A
    /// `curved` leg is drawn as its curve, the track itself. A differential robot
    /// starts a fixed-heading leg off its line and closes on it on the way, between
    /// the two. Without limits it never has.
    fn strayed(
        &self,
        origin: (f64, f64),
        wp: &Waypoint,
        (frame, curved): (Option<&Frame>, bool),
        x: f64,
        y: f64,
        theta: f64,
    ) -> bool {
        let Some(limit) = self.tuning.deviation else {
            return false;
        };
        let held = frame.map_or(f64::INFINITY, |f| f.offset.abs());
        let drawn = if curved {
            held
        } else {
            segment_distance(origin, (wp.x, wp.y), (x, y))
        };
        let off_heading = frame.is_some_and(|f| {
            self.aligned && kinematics::delta_theta(theta, f.heading).abs() > limit.heading_rad
        });
        drawn.min(held) > limit.line_m || off_heading
    }

    /// The heading the robot is aligned on with the leg its track is seen as
    /// `frame` of, starting at `origin`. Short of the leg's start, as at a join
    /// the robot reaches within its arrival distance, the path still turns toward
    /// the leg: the robot is aligned if it heads the way the path does where it
    /// stands, and turns on the spot to that.
    fn aligned_heading(&self, frame: &Frame, origin: (f64, f64)) -> f64 {
        if frame.s < 0.0 && frame.follows {
            frame.heading + self.turned_along(origin, frame.s)
        } else {
            frame.heading
        }
    }

    /// The turn that closes a heading `error` on the spot, rad/s: no faster than
    /// the turn may still be wound down from by the heading it closes on, at the
    /// rate a load and the envelope let it change ([`closing_turn`]). A turn set
    /// proportional to the error alone, wound down no faster than a load lets it,
    /// is still spinning as the heading comes round, and carries on past it.
    fn turn_toward(&self, error: f64) -> f64 {
        closing_turn(error, self.angular_gain, self.turn_rate)
            .clamp(-self.max_angular, self.max_angular)
    }

    /// How far a robot turning on the spot still turns, rad, winding down the
    /// turn it has now at the rate the turn may change; `0.0` for one that drives.
    fn winding_down(&self) -> f64 {
        let (turn, stands) = self.turn_now;
        if stands && self.turn_rate > 0.0 && self.turn_rate.is_finite() {
            turn * turn / (2.0 * self.turn_rate)
        } else {
            0.0
        }
    }

    /// Whether a robot headed `theta` stands at the end of the track seen as
    /// `frame` with its heading, within a precise leg's tolerance: on the track,
    /// not past the end, and headed along it.
    fn on_target(&self, frame: &Frame, theta: f64) -> bool {
        frame.offset.abs() <= self.tuning.arrive_offset_m
            && -frame.remaining <= self.tuning.arrive_offset_m
            && kinematics::delta_theta(theta, frame.heading).abs() <= self.tuning.align_rad
    }

    /// Velocity along a leg with an attitude rule, its track seen as `frame`: a
    /// turn on the spot until aligned, then the track held at the leg's speed,
    /// turning with it as it bends.
    fn leg_velocity(
        &self,
        frame: &Frame,
        wp: &Waypoint,
        from: (f64, f64),
        theta: f64,
    ) -> VelocityCommand {
        let leg = wp.leg;
        let heading_error = kinematics::delta_theta(theta, frame.heading);
        // Driving, a heading error is closed within the share of the turn rate a
        // bend leaves.
        let correct = |error: f64| {
            closing_turn(
                error,
                self.angular_gain,
                self.turn_rate - self.bend_turn_rate(),
            )
            .clamp(-self.max_angular, self.max_angular)
        };
        // The heading kept ahead of the track's and the turn fed forward, at
        // `along` m/s: the turn the robot takes into and out of its bends.
        let turning = |along: f64| self.turning(frame, from, along);
        let remaining = frame.remaining;
        let raw = if !self.aligned {
            // advance_if_arrived ends the turn or faults a leg that allows none.
            let error = kinematics::delta_theta(theta, self.aligned_heading(frame, from));
            VelocityCommand::new(0.0, self.turn_toward(error))
        } else if remaining <= 0.0 {
            VelocityCommand::ZERO
        } else {
            let gives_way = self.gives_way(self.current_index, from);
            let (top, stop) = self.top_speed((from, wp), remaining, frame.s, gives_way);
            let mut speed = top.min(stop);
            if leg.precise && remaining <= self.tuning.approach_zone_m {
                // The least speed that keeps the robot closing on the end is no
                // licence to drive the leg faster than its limit.
                speed = speed
                    .min(self.tuning.creep_mps)
                    .max(self.tuning.settle_mps)
                    .min(top);
            }
            let offset = frame.offset;
            // What the turn can follow bounds the speed last: the way up always,
            // the way down only as far as the heading's own slowing goes. No
            // slowing the look ahead or a precise approach asks is lifted back.
            let (least, most) = self.turn_bounds(wp, frame.s, speed);
            if self.kinematics == KinematicsModel::Mecanum {
                // World velocity along the track plus a pull back onto it, turned
                // into the robot frame. Together, not each, no faster than the limit.
                let speed = self.stepped_along(speed.min(most));
                let turned_way = self.slide_way(frame, (from, wp), theta, speed);
                let pull = -(self.tuning.line_gain * offset).clamp(-top, top);
                let ground = speed.hypot(pull);
                let scale = if ground > top { top / ground } else { 1.0 };
                let (wx, wy, speed) = if let Some(way) = turned_way {
                    let (sin, cos) = way.sin_cos();
                    (speed * cos, speed * sin, speed)
                } else {
                    let (speed, pull) = (speed * scale, pull * scale);
                    // Short of the leg's start, the way along is the bend's that runs
                    // into it, turned from the leg's own as far as the path still
                    // turns. Sliding round its bends, the robot turns its way into
                    // and out of them ahead, as a turning one does its heading.
                    let lead = if !self.turns_round(wp) {
                        self.sliding_lead(frame, from, speed, wp).0
                    } else if self.bending_in(frame).is_some() {
                        self.turned_along(from, frame.s)
                    } else {
                        0.0
                    };
                    let (sin, cos) = lead.sin_cos();
                    let (ux, uy) = (
                        frame.ux.mul_add(cos, -(frame.uy * sin)),
                        frame.ux.mul_add(sin, frame.uy * cos),
                    );
                    (speed * ux - pull * uy, speed * uy + pull * ux, speed)
                };
                let (sin_t, cos_t) = theta.sin_cos();
                let (ahead, per_m) = turning(speed);
                let correction = correct(kinematics::delta_theta(theta, frame.heading + ahead));
                VelocityCommand::new_3axis(
                    wx * cos_t + wy * sin_t,
                    -wx * sin_t + wy * cos_t,
                    speed
                        .mul_add(per_m, correction)
                        .clamp(-self.max_angular, self.max_angular),
                )
            } else {
                // Steer the way of travel (the heading, or its reverse) toward the track.
                let backward = frame.backward();
                let travel = if backward {
                    theta + std::f64::consts::PI
                } else {
                    theta
                };
                let pace = speed.max(self.tuning.creep_mps).max(MIN_PACE_MPS);
                let steer = (self.tuning.line_gain * offset / pace)
                    .atan()
                    .clamp(-self.tuning.depart_rad, self.tuning.depart_rad);
                let (ahead, per_m) = turning(speed);
                let want = frame.uy.atan2(frame.ux) + ahead - steer;
                let error = kinematics::delta_theta(travel, want);
                let heading = speed * (1.0 - error.abs() / std::f64::consts::PI).max(0.0);
                let along = self.stepped_along(heading.max(speed.min(least)).min(most));
                // Steering back onto the track keeps to what a load holds the
                // robot to across its way, `v·ω` (see `set_lateral_hold`).
                let across = if along > 0.0 {
                    self.lateral_hold / along
                } else {
                    f64::INFINITY
                };
                VelocityCommand::new(
                    if backward { -along } else { along },
                    along
                        .mul_add(per_m, correct(error))
                        .clamp(-self.max_angular, self.max_angular)
                        .clamp(-across, across),
                )
            }
        };
        if let Some(ref profile) = self.arrival_profile {
            motion::apply_arrival_limit(&raw, remaining.max(0.0), heading_error, profile)
        } else {
            raw
        }
    }

    /// Velocity toward a waypoint reached by a leg without a rule.
    fn free_velocity(
        &self,
        wp: &Waypoint,
        from: (f64, f64),
        robot_x: f64,
        robot_y: f64,
        robot_theta: f64,
    ) -> VelocityCommand {
        let dx = wp.x - robot_x;
        let dy = wp.y - robot_y;
        let distance = (dx * dx + dy * dy).sqrt();
        let reach = self.reach(self.current_index, from);

        if distance < reach {
            return VelocityCommand::ZERO;
        }

        // How far along the leg's line the robot stands: past a join behind it, the
        // join's limit holds only as far as the robot turns out of it.
        let (lx, ly) = (wp.x - from.0, wp.y - from.1);
        let length = lx.hypot(ly);
        let here = if length > MIN_LEG_M {
            (robot_x - from.0).mul_add(lx, (robot_y - from.1) * ly) / length
        } else {
            0.0
        };
        let (top, stop) = self.top_speed((from, wp), distance, here, reach);
        let top = top.min(stop);
        let raw = if self.kinematics == KinematicsModel::Mecanum {
            self.compute_mecanum_velocity(dx, dy, (distance, top), robot_theta, wp)
        } else {
            self.compute_nonholonomic_velocity(dx, dy, top, robot_theta)
        };

        // Apply arrival deceleration if a profile is configured.
        if let Some(ref profile) = self.arrival_profile {
            let remaining_angle = if let Some(target_theta) = wp.theta {
                kinematics::delta_theta(robot_theta, target_theta).abs()
            } else {
                // No heading target — don't limit angular for arrival.
                f64::INFINITY
            };
            motion::apply_arrival_limit(&raw, distance, remaining_angle, profile)
        } else {
            raw
        }
    }

    /// Non-holonomic planner: turn first, then drive.
    ///
    /// The robot turns on the spot until it faces the waypoint within
    /// [`LegTuning::depart_rad`], and only then drives, steering on toward it.
    /// Driving while it still turned would sweep an arc beside the leg, a metre
    /// and more for a turn round, where the path network leaves no room for it.
    fn compute_nonholonomic_velocity(
        &self,
        dx: f64,
        dy: f64,
        top: f64,
        robot_theta: f64,
    ) -> VelocityCommand {
        let desired_theta = dy.atan2(dx);
        let angle_error = kinematics::delta_theta(robot_theta, desired_theta);

        let angular = self.turn_toward(angle_error);
        if angle_error.abs() > self.tuning.depart_rad {
            return VelocityCommand::new(0.0, angular);
        }

        // Reduce linear speed when turning sharply
        let turn_factor = 1.0 - (angle_error.abs() / std::f64::consts::PI).min(1.0);
        let linear = (top * turn_factor).max(0.0);

        VelocityCommand::new(linear, angular)
    }

    /// Mecanum planner: decompose world-frame error into robot-frame (vx, vy)
    /// and head directly toward target using omnidirectional movement, no faster
    /// than `top`.
    fn compute_mecanum_velocity(
        &self,
        dx: f64,
        dy: f64,
        (distance, top): (f64, f64),
        robot_theta: f64,
        wp: &Waypoint,
    ) -> VelocityCommand {
        // Transform world-frame displacement into robot-frame
        let cos_t = robot_theta.cos();
        let sin_t = robot_theta.sin();
        let local_x = dx * cos_t + dy * sin_t; // forward component
        let local_y = -dx * sin_t + dy * cos_t; // lateral component

        // At the top speed, which comes down to the distance left toward a stop.
        let speed = top;
        let scale = if distance > 1e-9 {
            speed / distance
        } else {
            0.0
        };
        let vx = local_x * scale;
        let vy = local_y * scale;

        // Heading control: align with waypoint theta if specified, else
        // gradually face the direction of travel
        let angular = if let Some(target_theta) = wp.theta {
            self.turn_toward(kinematics::delta_theta(robot_theta, target_theta))
        } else {
            // Gently face direction of travel (but don't require it)
            let desired_theta = dy.atan2(dx);
            let angle_error = kinematics::delta_theta(robot_theta, desired_theta);
            (angle_error * self.gentle_heading_gain).clamp(-self.max_angular, self.max_angular)
        };

        VelocityCommand::new_3axis(vx, vy, angular)
    }
}

#[cfg(test)]
mod tests;
