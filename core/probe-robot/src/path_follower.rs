use crate::kinematics;
use crate::motion;
use crate::types::{Attitude, DriveProfile, KinematicsModel, VelocityCommand, Waypoint};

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
/// the rule gives ([`Leg`]): the robot turns on the spot only at the start of the
/// leg, then holds the heading while a distance-error term pulls it back onto
/// the line. A differential robot drives such a leg forward or backward; an
/// omnidirectional one in any direction. Docking legs and the attitude a path
/// network's links carry share this one mode. See ADR-089.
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
    tuning: LegTuning,
    /// Where the current leg starts: the previous waypoint, or where the robot
    /// stood on the first cycle of the path. `None` until that cycle.
    origin: Option<(f64, f64)>,
    /// The robot has taken the current leg's heading.
    aligned: bool,
    /// Why the current leg cannot be driven, once found. The follower then
    /// commands no motion until a new path is set.
    fault: Option<PathFault>,
    /// The robot steers round an obstacle and back, off its legs by design.
    avoiding: bool,
}

/// The model's settings for legs with an attitude rule, and how far the robot
/// may stray from any leg.
///
/// The defaults are the values of earlier field practice (slow inside the last
/// 0.25 m, a 0.5° alignment before entering, a 5° check before leaving without a
/// turn) and are starting points to measure each model against. See ADR-089.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LegTuning {
    /// A turn on the spot at a leg's start ends inside this heading error (rad).
    pub align_rad: f64,
    /// Without a turn allowed, a leg starts only inside this heading error (rad).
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
            arrive_offset_m: 0.005,
            line_gain: 1.0,
            deviation: None,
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
}

/// How the robot slows down into a slower leg ahead. See
/// [`PathFollower::set_slow_down`].
#[derive(Debug, Clone, Copy)]
struct SlowDown {
    /// m/s², not negative.
    decel: f64,
    /// How often the robot's speed is set, s, not negative.
    period_s: f64,
}

impl SlowDown {
    /// The fastest the robot may drive `begins` metres before a leg limited to
    /// `limit`, m/s: it holds `v` for a period, then slows at `decel`, so
    /// `v·T + (v² − limit²) / 2a ≤ begins`, solved for `v`. Without the period, the
    /// speed set from where the robot stood falls a little faster each period than
    /// the shaper can follow, and the robot reaches the leg over its limit. At or
    /// past the leg's start, the limit.
    fn before(self, limit: f64, begins: f64) -> f64 {
        if begins <= 0.0 {
            return limit;
        }
        if !self.decel.is_finite() {
            return f64::INFINITY;
        }
        let late = self.decel * self.period_s;
        let reach = limit.mul_add(limit, 2.0 * self.decel * begins);
        (late.mul_add(late, reach).sqrt() - late).max(limit)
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

    /// Whether a robot holding the heading moves backward along the line.
    fn backward(&self) -> bool {
        self.ux * self.heading.cos() + self.uy * self.heading.sin() < 0.0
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
            tuning: LegTuning::default(),
            origin: None,
            aligned: false,
            fault: None,
            avoiding: false,
        }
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
        });
    }

    /// How fast the robot slows down into a slower leg ahead, m/s².
    #[must_use]
    pub fn slow_down(&self) -> Option<f64> {
        self.slow_down.map(|s| s.decel)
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

    /// Checks before anything moves that every leg of `waypoints` can be driven
    /// from the pose `(x, y, theta)`.
    ///
    /// A leg's heading at its start is known when the leg before it has an
    /// attitude rule or a waypoint heading; a leg after one that ends with no
    /// known heading is checked again when the robot reaches it.
    ///
    /// # Errors
    /// The first leg the robot cannot drive.
    pub fn check(
        &self,
        waypoints: &[Waypoint],
        x: f64,
        y: f64,
        theta: f64,
    ) -> Result<(), PathFault> {
        let mut from = (x, y);
        let mut heading = Some(theta);
        for (leg, wp) in waypoints.iter().enumerate() {
            let line = self
                .line(from, wp)
                .map_err(|fault| PathFault { leg, fault })?;
            match line {
                Some(line) => {
                    if !wp.leg.turn_at_start
                        && heading.is_some_and(|h| {
                            kinematics::delta_theta(h, line.heading).abs() > self.tuning.depart_rad
                        })
                    {
                        return Err(PathFault {
                            leg,
                            fault: LegFault::NoTurn,
                        });
                    }
                    heading = Some(line.heading);
                }
                None => heading = wp.theta,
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
        let Some(wp) = self.current_waypoint() else {
            return VelocityCommand::ZERO;
        };
        if self.fault.is_some() {
            return VelocityCommand::ZERO;
        }
        let origin = self.origin.unwrap_or((robot_x, robot_y));
        match self.line(origin, wp) {
            Ok(Some(line)) => self.leg_velocity(&line, wp, robot_x, robot_y, robot_theta),
            Ok(None) => self.free_velocity(wp, robot_x, robot_y, robot_theta),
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
    pub fn advance_if_arrived(&mut self, robot_x: f64, robot_y: f64, robot_theta: f64) -> bool {
        let Some(wp) = self.waypoints.get(self.current_index) else {
            return true;
        };
        if self.fault.is_some() {
            return false;
        }
        let origin = *self.origin.get_or_insert((robot_x, robot_y));
        let line = match self.line(origin, wp) {
            Ok(line) => line,
            Err(fault) => {
                self.fault = Some(PathFault {
                    leg: self.current_index,
                    fault,
                });
                return false;
            }
        };
        let arrived = match line {
            None => {
                wp.distance_to(robot_x, robot_y) < self.arrival(wp)
                    // If waypoint specifies heading, also check heading arrival.
                    && wp.theta.is_none_or(|target_theta| {
                        kinematics::delta_theta(robot_theta, target_theta).abs()
                            <= self.heading_threshold
                    })
            }
            Some(line) => {
                if !self.aligned {
                    let error = kinematics::delta_theta(robot_theta, line.heading).abs();
                    if error <= self.tuning.align_rad
                        || (!wp.leg.turn_at_start && error <= self.tuning.depart_rad)
                    {
                        self.aligned = true;
                    } else if !wp.leg.turn_at_start {
                        self.fault = Some(PathFault {
                            leg: self.current_index,
                            fault: LegFault::NoTurn,
                        });
                    }
                }
                let done_within = if wp.leg.precise {
                    self.tuning.stop_m
                } else {
                    self.arrival(wp)
                };
                let reached = self.aligned && line.remaining(robot_x, robot_y) <= done_within;
                if reached
                    && wp.leg.precise
                    && !self.on_target(&line, robot_x, robot_y, robot_theta)
                {
                    self.fault = Some(PathFault {
                        leg: self.current_index,
                        fault: LegFault::Missed,
                    });
                    return false;
                }
                reached
            }
        };
        if !self.avoiding && self.strayed(origin, wp, line.as_ref(), robot_x, robot_y, robot_theta)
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
        self.current_index += 1;
        true
    }

    /// The heading the leg from `from` to `wp` holds, or `None` for a leg without
    /// an attitude rule.
    ///
    /// # Errors
    /// The leg is one this robot cannot drive.
    pub fn heading_of(&self, from: (f64, f64), wp: &Waypoint) -> Result<Option<f64>, LegFault> {
        self.line(from, wp).map(|line| line.map(|l| l.heading))
    }

    /// Remaining waypoint count.
    #[must_use]
    pub fn remaining(&self) -> usize {
        self.waypoints.len().saturating_sub(self.current_index)
    }

    // ── Private ────────────────────────────────────────────────────

    /// The fastest the robot may drive with `remaining` metres left of the leg to
    /// `wp`, which gives way to the next `gives_way` short of its end: the
    /// follower's top speed, the leg's limit, and every slower leg ahead, slowed
    /// into at the robot's rate of slowing down over the way to where it begins.
    ///
    /// Every leg ahead counts, not the next alone: a short leg between does not
    /// leave room to slow from full speed into a slow one past it. The way to a leg
    /// is measured along the waypoints, to where the leg before it gives way. One
    /// pass over the legs left, without allocating.
    fn top_speed(&self, wp: &Waypoint, remaining: f64, gives_way: f64) -> f64 {
        let own = wp
            .leg
            .speed_limit
            .map_or(self.max_linear, |limit| limit.min(self.max_linear));
        let Some(slow_down) = self.slow_down else {
            return own;
        };
        let mut top = own;
        // To the end of the leg before `next`, and how short of it that leg gives way.
        let (mut along, mut short, mut end) = (remaining, gives_way, (wp.x, wp.y));
        for next in self.waypoints.iter().skip(self.current_index + 1) {
            if let Some(limit) = next.leg.speed_limit {
                top = top.min(slow_down.before(limit, along - short));
            }
            along += (next.x - end.0).hypot(next.y - end.1);
            short = self.gives_way(next);
            end = (next.x, next.y);
        }
        top
    }

    /// How near `wp` counts as reached at the end of a leg that is not precise.
    fn arrival(&self, wp: &Waypoint) -> f64 {
        wp.arrival_m.unwrap_or(self.arrival_threshold)
    }

    /// How short of `wp` the leg to it gives way to the next: a precise leg with an
    /// attitude rule within the stop distance, any other within its arrival
    /// distance.
    fn gives_way(&self, wp: &Waypoint) -> f64 {
        if wp.leg.precise && wp.leg.attitude != Attitude::Free {
            self.tuning.stop_m
        } else {
            self.arrival(wp)
        }
    }

    fn reset_progress(&mut self) {
        self.current_index = 0;
        self.origin = None;
        self.aligned = false;
        self.fault = None;
    }

    /// The line the leg from `from` to `wp` follows, or `None` for a leg without
    /// an attitude rule.
    ///
    /// A differential robot can only travel along its heading, so its
    /// fixed-heading leg runs through the end along the heading: the robot is
    /// pulled onto that axis on the way and arrives on it with the heading. A
    /// tangent leg with no length has no direction and is reached where the
    /// robot stands.
    fn line(&self, from: (f64, f64), wp: &Waypoint) -> Result<Option<Line>, LegFault> {
        let (dx, dy) = (wp.x - from.0, wp.y - from.1);
        let length = dx.hypot(dy);
        let direction = dy.atan2(dx);
        let omni = self.kinematics == KinematicsModel::Mecanum;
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
        Ok(Some(Line {
            ux,
            uy,
            end_x: wp.x,
            end_y: wp.y,
            heading,
        }))
    }

    /// Whether a robot at `(x, y, theta)` has left the leg from `origin` to `wp`:
    /// farther than [`LegDeviation::line_m`] from both the leg as drawn and
    /// `line`, the line a leg with an attitude rule holds, or aligned on such a
    /// leg and heading further off it than [`LegDeviation::heading_rad`]. A
    /// differential robot starts a fixed-heading leg off its line and closes on it
    /// on the way, between the two. Without limits it never has.
    fn strayed(
        &self,
        origin: (f64, f64),
        wp: &Waypoint,
        line: Option<&Line>,
        x: f64,
        y: f64,
        theta: f64,
    ) -> bool {
        let Some(limit) = self.tuning.deviation else {
            return false;
        };
        let drawn = segment_distance(origin, (wp.x, wp.y), (x, y));
        let held = line.map_or(f64::INFINITY, |l| l.offset(x, y).abs());
        let off_heading = line.is_some_and(|l| {
            self.aligned && kinematics::delta_theta(theta, l.heading).abs() > limit.heading_rad
        });
        drawn.min(held) > limit.line_m || off_heading
    }

    /// Whether a robot at `(x, y, theta)` stands at `line`'s end with its heading,
    /// within a precise leg's tolerance: on the line, not past the end, and
    /// headed along it.
    fn on_target(&self, line: &Line, x: f64, y: f64, theta: f64) -> bool {
        line.offset(x, y).abs() <= self.tuning.arrive_offset_m
            && -line.remaining(x, y) <= self.tuning.arrive_offset_m
            && kinematics::delta_theta(theta, line.heading).abs() <= self.tuning.align_rad
    }

    /// Velocity along a leg with an attitude rule: a turn on the spot until
    /// aligned, then the line held at the leg's speed.
    fn leg_velocity(
        &self,
        line: &Line,
        wp: &Waypoint,
        x: f64,
        y: f64,
        theta: f64,
    ) -> VelocityCommand {
        let leg = wp.leg;
        let heading_error = kinematics::delta_theta(theta, line.heading);
        let turn =
            |error: f64| (error * self.angular_gain).clamp(-self.max_angular, self.max_angular);
        let remaining = line.remaining(x, y);
        let raw = if !self.aligned {
            // advance_if_arrived ends the turn or faults a leg that allows none.
            VelocityCommand::new(0.0, turn(heading_error))
        } else if remaining <= 0.0 {
            VelocityCommand::ZERO
        } else {
            let top = self.top_speed(wp, remaining, self.gives_way(wp));
            let mut speed = remaining.min(top);
            if leg.precise && remaining <= self.tuning.approach_zone_m {
                // The least speed that keeps the robot closing on the end is no
                // licence to drive the leg faster than its limit.
                speed = speed
                    .min(self.tuning.creep_mps)
                    .max(self.tuning.settle_mps)
                    .min(top);
            }
            let offset = line.offset(x, y);
            if self.kinematics == KinematicsModel::Mecanum {
                // World velocity along the line plus a pull back onto it, turned
                // into the robot frame. Together, not each, no faster than `top`.
                let pull = -(self.tuning.line_gain * offset).clamp(-top, top);
                let ground = speed.hypot(pull);
                let scale = if ground > top { top / ground } else { 1.0 };
                let (speed, pull) = (speed * scale, pull * scale);
                let wx = speed * line.ux - pull * line.uy;
                let wy = speed * line.uy + pull * line.ux;
                let (sin_t, cos_t) = theta.sin_cos();
                VelocityCommand::new_3axis(
                    wx * cos_t + wy * sin_t,
                    -wx * sin_t + wy * cos_t,
                    turn(heading_error),
                )
            } else {
                // Steer the way of travel (the heading, or its reverse) toward the line.
                let backward = line.backward();
                let travel = if backward {
                    theta + std::f64::consts::PI
                } else {
                    theta
                };
                let pace = speed.max(self.tuning.creep_mps).max(MIN_PACE_MPS);
                let steer = (self.tuning.line_gain * offset / pace)
                    .atan()
                    .clamp(-self.tuning.depart_rad, self.tuning.depart_rad);
                let want = line.uy.atan2(line.ux) - steer;
                let error = kinematics::delta_theta(travel, want);
                let along = speed * (1.0 - error.abs() / std::f64::consts::PI).max(0.0);
                VelocityCommand::new(if backward { -along } else { along }, turn(error))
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
        robot_x: f64,
        robot_y: f64,
        robot_theta: f64,
    ) -> VelocityCommand {
        let dx = wp.x - robot_x;
        let dy = wp.y - robot_y;
        let distance = (dx * dx + dy * dy).sqrt();

        if distance < self.arrival(wp) {
            return VelocityCommand::ZERO;
        }

        let top = self.top_speed(wp, distance, self.arrival(wp));
        let raw = if self.kinematics == KinematicsModel::Mecanum {
            self.compute_mecanum_velocity(dx, dy, (distance, top), robot_theta, wp)
        } else {
            self.compute_nonholonomic_velocity(dx, dy, (distance, top), robot_theta)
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
        (distance, top): (f64, f64),
        robot_theta: f64,
    ) -> VelocityCommand {
        let desired_theta = dy.atan2(dx);
        let angle_error = kinematics::delta_theta(robot_theta, desired_theta);

        let angular = (angle_error * self.angular_gain).clamp(-self.max_angular, self.max_angular);
        if angle_error.abs() > self.tuning.depart_rad {
            return VelocityCommand::new(0.0, angular);
        }

        // Reduce linear speed when turning sharply
        let turn_factor = 1.0 - (angle_error.abs() / std::f64::consts::PI).min(1.0);
        let linear = (distance.min(top) * turn_factor).max(0.0);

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

        // Scale to the top speed, proportional to distance
        let speed = distance.min(top);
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
            let angle_error = kinematics::delta_theta(robot_theta, target_theta);
            (angle_error * self.angular_gain).clamp(-self.max_angular, self.max_angular)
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
