//! Velocity shaping — applies [`DriveProfile`] to smooth commanded
//! velocities with asymmetric acceleration/deceleration.
//!
//! The shaper sits between the planner output and the motor input in the
//! tick pipeline: `planner → VelocityShaper → MotorController`.

use crate::envelope::MotionEnvelope;
use crate::types::{DriveMethod, DriveProfile, VelocityCommand};

/// Shapes velocity commands using a [`DriveProfile`] for the active
/// [`DriveMethod`]. Each tick, the shaper moves the current velocity
/// toward the target using asymmetric accel/decel ramps.
///
/// When `DriveProfile.linear_jerk > 0`, uses S-curve (jerk-limited)
/// profiling instead of trapezoidal ramps to protect load stability
/// at high speeds.
#[derive(Debug)]
pub struct VelocityShaper {
    method: DriveMethod,
    profile: DriveProfile,
    /// Current shaped linear velocity (m/s).
    current_linear: f64,
    /// Current shaped lateral velocity (m/s).
    current_lateral: f64,
    /// Current shaped angular velocity (rad/s).
    current_angular: f64,
    /// Current linear acceleration (m/s²). Tracked for jerk limiting.
    accel_linear: f64,
    /// Current lateral acceleration (m/s²).
    accel_lateral: f64,
    /// Current angular acceleration (rad/s²).
    accel_angular: f64,
    /// The targets the last two calls shaped toward, the older first, envelope
    /// applied: how fast the target itself moves is read from them.
    last_targets: [VelocityCommand; 2],
    /// How a robot sliding with one heading holds its way of travel; see
    /// [`Self::set_slide_hold`]. `None` shapes the velocity's parts each on its own.
    slide_hold: Option<SlideHold>,
    /// How fast the way of the shaped velocity turns, rad/s, while it is shaped by
    /// its size and way.
    way_rate: f64,
    /// The step the next call is to take along the way: the speed, m/s, the
    /// acceleration, m/s², the path follower planned it at, and the speed it
    /// holds the robot to but for that plan, m/s. See [`Self::plan_step`].
    planned: Option<(f64, f64, f64)>,
    /// Whether the call before last and the last call took a step the path
    /// follower planned: the targets they read moved as the plan did, not as the
    /// next target will.
    stepped: [bool; 2],
    /// The speed along the way the robot must never pass, m/s, infinite for none: see
    /// [`Self::set_ceiling`].
    ceiling: f64,
}

/// The speed, m/s, below which a velocity shaped by its size and way has no way to
/// turn from: it takes the target's at once.
const SLIDE_MIN_MPS: f64 = 0.005;

/// What a robot sliding with one heading holds its load to across its way; see
/// [`VelocityShaper::set_slide_hold`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlideHold {
    /// How fast the push across the way may change, m/s³; infinite where only
    /// the lateral acceleration holds the way.
    pub lateral_jerk: f64,
    /// How hard the load may be pushed across the way, m/s²; infinite where only
    /// the lateral jerk holds it.
    pub lateral_accel: f64,
}

impl VelocityShaper {
    #[must_use]
    pub fn new(method: DriveMethod) -> Self {
        Self {
            profile: DriveProfile::for_method(method),
            method,
            current_linear: 0.0,
            current_lateral: 0.0,
            current_angular: 0.0,
            accel_linear: 0.0,
            accel_lateral: 0.0,
            accel_angular: 0.0,
            last_targets: [VelocityCommand::ZERO; 2],
            slide_hold: None,
            way_rate: 0.0,
            planned: None,
            stepped: [false; 2],
            ceiling: f64::INFINITY,
        }
    }

    /// Sets the speed along the way the robot must never pass from the next call on,
    /// m/s, such as the top of the safety field set the scanner confirmed; infinite
    /// for none, as is a value that is no number.
    ///
    /// Under a jerk the robot cannot drop its acceleration at once: a ramp landing on
    /// a target that rises and then levels off runs past it by `a²/2j`, and a target
    /// just under the ceiling takes the robot past the ceiling with it. Speeding up,
    /// the robot therefore never holds more acceleration than it can still let die
    /// away short of the ceiling: of the step the target asks for and the ramp onto
    /// the ceiling, it takes the one that speeds it up less.
    pub fn set_ceiling(&mut self, ceiling: f64) {
        self.ceiling = if ceiling.is_nan() {
            f64::INFINITY
        } else {
            ceiling.max(0.0)
        };
    }

    /// Has the next call take a step along the way whole: where its target's
    /// speed along the way is `speed`, m/s, the speed reached at `accel`, m/s²,
    /// over the call from the shaped state, it shapes that speed at that
    /// acceleration rather than closing on it at a rate of its own.
    ///
    /// The path follower plans such a step under a jerk, slowing into a point
    /// ahead from the state the shaper left ([`Self::along_accel`]). Followed as
    /// a target instead, the step would be reached, overshot or caught up with,
    /// and the deceleration dropped in one call where it was. A step the call
    /// cannot take as planned — a target above it, an acceleration the envelope
    /// does not allow — is shaped as any target is; a target lowered below it, as
    /// the speed the fields allow, is shaped so but slowing no less than the step.
    /// Only
    /// a speed along the way carried on one axis, or by the size of a velocity
    /// shaped by its size and way, is taken so.
    ///
    /// The step bounds the speed, and asks for no more of it than `ceiling`, m/s,
    /// lets: the speed the robot is held to but for the points ahead that planned
    /// the step. Where landing on that asks for less acceleration than the step,
    /// the call lands on it instead.
    pub fn plan_step(&mut self, speed: f64, accel: f64, ceiling: f64) {
        self.planned = Some((speed, accel, ceiling));
    }

    /// How fast the shaped speed along the way changes, m/s²: negative slowing
    /// down. The size's, for a velocity shaped by its size and way.
    #[must_use]
    pub fn along_accel(&self) -> f64 {
        if self.slide_hold.is_some() {
            self.accel_linear
        } else {
            self.accel_linear * self.current_linear.signum()
        }
    }

    /// Sets what a robot that slides along its way with one heading holds its
    /// load to across its way, or `None`.
    ///
    /// The load is pushed across the way by `s·ω`, `s` the speed and `ω` how fast
    /// the way turns, as a turning robot's is by its turn. Shaping the velocity's
    /// parts each on its own, the smallest correction steps that push, and turns
    /// the way as fast as either part may change. Held, the shaper shapes the
    /// velocity's size as it does the speed along, and turns its way at the rate
    /// the target's way, one call on, asks: that rate no faster than the sliding
    /// rate and the lateral acceleration allow at `s`, and changing at no more than
    /// `j / 2s`, as a turning robot's turn changes by its angular acceleration.
    /// Where the lateral acceleration narrows faster than that, the rate is cut to
    /// it at once: the load's tipping and sliding come before its jerk. The path
    /// follower sends the way one call on for that. A jerk that is no positive
    /// number reads as `None`; a lateral acceleration that is no number or
    /// negative, as `0.0`.
    pub fn set_slide_hold(&mut self, hold: Option<SlideHold>) {
        self.slide_hold = hold.filter(|h| h.lateral_jerk > 0.0).map(|h| SlideHold {
            lateral_accel: sanitize_accel_cap(h.lateral_accel),
            ..h
        });
    }

    /// Current drive method.
    #[must_use]
    pub fn method(&self) -> DriveMethod {
        self.method
    }

    /// Current shaped velocity.
    #[must_use]
    pub fn current_velocity(&self) -> VelocityCommand {
        VelocityCommand::new_3axis(
            self.current_linear,
            self.current_lateral,
            self.current_angular,
        )
    }

    /// Switch drive method and its associated profile.
    ///
    /// Clamps internal acceleration state to the new profile limits so that
    /// the next `shape()` call produces a smooth transition instead of
    /// applying stale acceleration values from the previous profile.
    pub fn set_method(&mut self, method: DriveMethod) {
        self.method = method;
        self.profile = DriveProfile::for_method(method);
        self.clamp_accel_to_profile();
    }

    /// How fast the shaped velocity slows down under `envelope`, m/s²: the
    /// profile's rate, capped by the regenerative braking and the normal
    /// deceleration the envelope allows. `0.0` when the envelope allows none, or
    /// names no valid cap.
    ///
    /// A profile with jerk reaches this rate only after a ramp: a caller predicting a
    /// braking distance from it counts [`Self::slowing_jerk`] too.
    #[must_use]
    pub fn slowing_rate(&self, envelope: MotionEnvelope) -> f64 {
        self.profile
            .linear_decel
            .min(sanitize_accel_cap(envelope.max_regen_accel))
            .min(sanitize_accel_cap(envelope.max_decel))
    }

    /// How fast the shaped speed is rising, m/s², along the way it travels; `0.0`
    /// while it holds or falls. Under a jerk the robot slows down only once this has
    /// died away.
    #[must_use]
    pub fn speeding_up(&self) -> f64 {
        self.along_accel().max(0.0)
    }

    /// How fast the shaped acceleration builds up and dies away under `envelope`,
    /// m/s³: the profile's linear jerk, narrowed by the envelope's; infinite for a
    /// trapezoidal profile the envelope leaves open.
    #[must_use]
    pub fn slowing_jerk(&self, envelope: MotionEnvelope) -> f64 {
        let profile = if self.profile.linear_jerk > 0.0 {
            self.profile.linear_jerk
        } else {
            f64::INFINITY
        };
        let cap = envelope.max_jerk;
        if cap.is_nan() || cap <= 0.0 {
            // No number to narrow by: the profile's own, as an open envelope leaves it.
            profile
        } else {
            profile.min(cap)
        }
    }

    /// How fast the shaped velocity speeds up under `envelope`, m/s²: the
    /// profile's rate, capped by the envelope's.
    #[must_use]
    pub fn speeding_rate(&self, envelope: MotionEnvelope) -> f64 {
        self.profile
            .linear_accel
            .min(sanitize_accel_cap(envelope.max_linear_accel))
    }

    /// How fast the shaped velocity may change along either axis under
    /// `envelope`, m/s²: the slower of speeding up and slowing down. A robot that
    /// slides round a bend with one heading turns its velocity at no more than
    /// this.
    #[must_use]
    pub fn sliding_rate(&self, envelope: MotionEnvelope) -> f64 {
        self.speeding_rate(envelope)
            .min(self.slowing_rate(envelope))
    }

    /// The fastest the shaped turn rate may be under `envelope`, rad/s: the
    /// profile's, scaled by the envelope's velocity factor.
    #[must_use]
    pub fn turning_speed(&self, envelope: MotionEnvelope) -> f64 {
        self.profile.max_angular_speed * sanitize_velocity_factor(envelope.velocity_factor)
    }

    /// How fast the shaped turn rate may change either way under `envelope`,
    /// rad/s²: the slower of the profile's angular acceleration, capped by the
    /// envelope, and its angular deceleration. `0.0` when the envelope allows none.
    #[must_use]
    pub fn turning_rate(&self, envelope: MotionEnvelope) -> f64 {
        self.profile
            .angular_accel
            .min(sanitize_accel_cap(envelope.max_angular_accel))
            .min(self.turn_slowing(envelope))
    }

    /// How fast the shaped turn rate may slow under `envelope`, rad/s²: the
    /// profile's angular deceleration, capped by the envelope's.
    fn turn_slowing(&self, envelope: MotionEnvelope) -> f64 {
        self.profile
            .angular_decel
            .min(sanitize_accel_cap(envelope.max_angular_decel))
    }

    /// The drive profile the shaper ramps by.
    #[must_use]
    pub const fn profile(&self) -> &DriveProfile {
        &self.profile
    }

    /// Override the profile (e.g. for custom tuning).
    pub fn set_profile(&mut self, profile: DriveProfile) {
        self.profile = profile;
        self.clamp_accel_to_profile();
    }

    /// Clamp internal acceleration state to current profile limits.
    fn clamp_accel_to_profile(&mut self) {
        self.accel_linear = self
            .accel_linear
            .clamp(-self.profile.linear_decel, self.profile.linear_accel);
        self.accel_lateral = self
            .accel_lateral
            .clamp(-self.profile.linear_decel, self.profile.linear_accel);
        self.accel_angular = self
            .accel_angular
            .clamp(-self.profile.angular_decel, self.profile.angular_accel);
    }

    /// Shape the target velocity command over `dt` seconds.
    ///
    /// When `linear_jerk > 0`, uses S-curve (jerk-limited) profiling.
    /// Otherwise uses trapezoidal ramps (instant accel transitions).
    ///
    /// Returns the shaped velocity command to send to the motor.
    ///
    /// Equivalent to [`shape_with_envelope`](Self::shape_with_envelope) with
    /// [`MotionEnvelope::UNRESTRICTED`]. Callers wired to
    /// `probe_runtime::thread::SharedHealth`
    /// should prefer `shape_with_envelope` to propagate the power-envelope
    /// derate.
    #[must_use]
    pub fn shape(&mut self, target: &VelocityCommand, dt: f64) -> VelocityCommand {
        self.shape_with_envelope(target, MotionEnvelope::UNRESTRICTED, dt)
    }

    /// Shape the target velocity command over `dt` seconds under a dynamic
    /// [`MotionEnvelope`] cap.
    ///
    /// The envelope composes pointwise-minimum with the active
    /// [`DriveProfile`] on three axes:
    ///
    /// - **Acceleration**: `effective_accel = min(profile.accel, envelope.max_accel)`.
    ///   Stale internal `accel_*` state is clamped to this cap on entry so
    ///   jerk-limited S-curve runs stay consistent when the envelope
    ///   tightens between ticks.
    /// - **Deceleration (regen)**: `effective_decel = min(profile.decel,
    ///   envelope.max_regen_accel)` on the linear / lateral axes (see
    ///   ADR-005). A low BMS charge-current limit (CCL) bounds
    ///   how hard the **motor** may regen-brake into the pack. This caps
    ///   *normal* deceleration only; emergency stops and the `FULL_STOP`
    ///   envelope keep `max_regen_accel = INFINITY` and are served by the
    ///   mechanical brake (`brake_binding`), so a robot can always stop even
    ///   when the pack cannot accept regen current. Angular deceleration is
    ///   left on the profile (rotation regen is secondary).
    /// - **Deceleration (normal)**: `envelope.max_decel` narrows it further, as
    ///   a payload does, on the same terms as regen (ADR-099).
    /// - **Velocity**: `target` is scaled by `envelope.velocity_factor`
    ///   so the ramp converges onto the reduced target naturally. The
    ///   final `clamp_speed` ceiling also reuses the scaled factor as a
    ///   stale-accel guardrail.
    /// - **Jerk**: `envelope.max_jerk` narrows the profile's linear jerk, and a
    ///   finite one gives a trapezoidal profile an S-curve
    ///   ([`slowing_jerk`](Self::slowing_jerk)). The battery sets none: jerk is
    ///   the motors' and the load's, not the pack's. Angular jerk stays the
    ///   profile's.
    ///
    /// **Fail-safe**: NaN or negative envelope fields are neutralised
    /// (`max_*_accel → 0`, `velocity_factor → 0`) so a misconfigured
    /// publisher never amplifies the profile limits.
    /// [`MotionEnvelope::UNRESTRICTED`] is the identity and leaves the
    /// shaper's behaviour bit-identical to [`shape`](Self::shape).
    //
    // RATIONALE: shape_with_envelope is a 3-axis (linear/lateral/angular) ×
    //            2-mode (jerk/no-jerk) state machine. Splitting it into
    //            per-axis helpers fragments the sanitize→clamp→ramp→cap
    //            sequence that must read as a single pipeline to stay
    //            verifiable against ADR-005. The 105-line
    //            length is intrinsic to the problem shape.
    #[allow(clippy::too_many_lines)]
    #[must_use]
    pub fn shape_with_envelope(
        &mut self,
        target: &VelocityCommand,
        envelope: MotionEnvelope,
        dt: f64,
    ) -> VelocityCommand {
        if dt <= 0.0 {
            return self.current_velocity();
        }

        let lin_accel_cap = sanitize_accel_cap(envelope.max_linear_accel);
        let ang_accel_cap = sanitize_accel_cap(envelope.max_angular_accel);
        let vel_factor = sanitize_velocity_factor(envelope.velocity_factor);

        let effective_linear_accel = self.profile.linear_accel.min(lin_accel_cap);
        let effective_angular_accel = self.profile.angular_accel.min(ang_accel_cap);
        let effective_angular_decel = self.turn_slowing(envelope);
        // Regen (motor-braking) decel cap — bounds normal deceleration by the
        // pack's charge acceptance (CCL). `INFINITY` (UNRESTRICTED / FULL_STOP
        // / 3-arg `new`) leaves the profile decel unchanged; emergency stops
        // ride the mechanical brake, not this path (ADR-005).
        let effective_linear_decel = self.slowing_rate(envelope);

        // Clamp stale internal accel to the new positive cap so the next
        // jerk-limited step cannot pick up from an acceleration that exceeds
        // the envelope. The negative bound uses the regen-capped decel.
        self.accel_linear = self
            .accel_linear
            .clamp(-effective_linear_decel, effective_linear_accel);
        self.accel_lateral = self
            .accel_lateral
            .clamp(-effective_linear_decel, effective_linear_accel);
        self.accel_angular = self
            .accel_angular
            .clamp(-effective_angular_decel, effective_angular_accel);

        // Scale the target by velocity_factor so the ramp converges onto
        // the reduced goal naturally. `scaled` preserves NaN, which is
        // the right fail-safe: a NaN-tainted target is caught upstream
        // by SafetySpeedLimit before reaching here.
        let target_eff = target.scaled(vel_factor);
        // How fast each axis's target moves, read over the last two calls and no
        // faster than the axis can follow: a jerk-limited ramp lands on a target
        // moving at that rate rather than on one standing still. A target set lower
        // the faster the robot speeds up rises as the ramp eases off, and falls as
        // it builds up again; read call to call, that swing would be taken for the
        // target's own way and followed, tick by tick. A target that changed more in
        // one call than the axis can follow stepped, as a leg's limit takes over: it
        // stands at its new value, read from the call after it alone. Read across
        // the step, it would move at the axis's full rate for two calls, and a ramp
        // easing onto it would be snapped onto it instead, its acceleration cut at
        // once.
        // `older` is `None` where it is not the target's own: read from the last call
        // alone.
        let moving = |now: f64, newer: f64, older: Option<f64>, bound: f64| {
            let step = bound * dt;
            if (now - newer).abs() > step {
                return 0.0;
            }
            match older.filter(|older| (newer - older).abs() <= step) {
                Some(older) => ((now - older) / (2.0 * dt)).clamp(-bound, bound),
                None => ((now - newer) / dt).clamp(-bound, bound),
            }
        };
        let [older, newer] = self.last_targets;
        let linear_bound = effective_linear_accel.max(effective_linear_decel);
        // A target at the top speed moves no faster, whatever it did on its way up.
        let top = self.profile.max_linear_speed * vel_factor;
        // After a planned step, the targets read moved as the plan did: the call
        // after it reads the target as standing, and the one after that reads it
        // from the call between.
        let [older_step, after_step] = self.stepped;
        self.stepped = [after_step, self.planned.is_some()];
        let rate_linear = if after_step && self.planned.is_none() {
            0.0
        } else {
            let older = (!older_step).then_some(older.linear);
            moving(target_eff.linear, newer.linear, older, linear_bound)
        };
        let rate_linear = if target_eff.linear.abs() >= top - 1e-9 {
            if target_eff.linear > 0.0 {
                rate_linear.min(0.0)
            } else {
                rate_linear.max(0.0)
            }
        } else {
            rate_linear
        };
        let rate_lateral = moving(
            target_eff.lateral,
            newer.lateral,
            Some(older.lateral),
            linear_bound,
        );
        let rate_angular = moving(
            target_eff.angular,
            newer.angular,
            Some(older.angular),
            effective_angular_accel.max(effective_angular_decel),
        );
        self.last_targets = [newer, target_eff];

        let linear_jerk = self.slowing_jerk(envelope);
        let rates = (effective_linear_accel, effective_linear_decel, linear_jerk);
        let planned = self.planned.take();
        if let Some(hold) = self.slide_hold {
            let older = (older.linear, older.lateral);
            // The size is shaped onto no more than the top speed, which would
            // otherwise cut it after the ramp, its acceleration with it.
            let size = target_eff.linear.hypot(target_eff.lateral);
            let scale = if size > top { top / size } else { 1.0 };
            let target = (target_eff.linear * scale, target_eff.lateral * scale);
            let across = (hold.lateral_accel, hold.lateral_jerk);
            // The step holds for a target at its speed or lowered below it.
            let planned = planned
                .filter(|&(speed, ..)| target.0.hypot(target.1) <= speed + PLANNED_EPS)
                .map(|(_, accel, ceiling)| (accel, ceiling.min(top)));
            let older = if after_step && planned.is_none() {
                target
            } else {
                older
            };
            self.slide((target, older), rates, across, planned, dt);
        } else {
            let along = target_eff.lateral == 0.0 && self.current_lateral == 0.0;
            let way = target_eff.linear.signum();
            let planned = planned
                .filter(|&(speed, ..)| along && target_eff.linear.abs() <= speed + PLANNED_EPS)
                .map(|(_, accel, ceiling)| (accel * way, ceiling.min(top) * way));
            self.shape_parts(&target_eff, (rate_linear, rate_lateral), rates, planned, dt);
        }

        // Angular axis
        if self.profile.angular_jerk > 0.0 {
            let (v, a) = ramp_with_jerk(
                self.current_angular,
                (target_eff.angular, rate_angular),
                effective_angular_accel,
                effective_angular_decel,
                self.profile.angular_jerk,
                self.accel_angular,
                dt,
            );
            self.current_angular = v;
            self.accel_angular = a;
        } else {
            self.current_angular = ramp(
                self.current_angular,
                target_eff.angular,
                effective_angular_accel,
                effective_angular_decel,
                dt,
            );
        }

        // Clamp to profile × envelope limits.
        //
        // Min-speed dead zone uses the original `target` (pre-scaling) so
        // a `velocity_factor == 0` envelope still applies the dead zone
        // when the caller commands a stop, and a non-zero command still
        // bypasses the dead zone during acceleration.
        let lin_min = if target.linear.abs() < 1e-9 {
            self.profile.min_linear_speed
        } else {
            0.0
        };
        let lat_min = if target.lateral.abs() < 1e-9 {
            self.profile.min_linear_speed
        } else {
            0.0
        };
        let ang_min = if target.angular.abs() < 1e-9 {
            self.profile.min_angular_speed
        } else {
            0.0
        };

        let effective_max_linear = self.profile.max_linear_speed * vel_factor;
        let effective_max_angular = self.profile.max_angular_speed * vel_factor;

        // Dead-zone guard: when the envelope collapses `max_speed` below
        // `min_speed` for a non-stopping command, the `min > max` branch
        // of clamp_speed would debug-assert. Clip `min` to the new ceiling
        // so the dead-zone degrades gracefully alongside the envelope.
        let lin_min = lin_min.min(effective_max_linear);
        let lat_min = lat_min.min(effective_max_linear);
        let ang_min = ang_min.min(effective_max_angular);

        self.current_linear = clamp_speed(self.current_linear, effective_max_linear, lin_min);
        self.current_lateral = clamp_speed(self.current_lateral, effective_max_linear, lat_min);
        self.current_angular = clamp_speed(self.current_angular, effective_max_angular, ang_min);

        self.current_velocity()
    }

    /// Immediately stop (e.g. emergency stop). Bypasses ramp.
    pub fn stop(&mut self) {
        self.current_linear = 0.0;
        self.current_lateral = 0.0;
        self.current_angular = 0.0;
        self.accel_linear = 0.0;
        self.accel_lateral = 0.0;
        self.accel_angular = 0.0;
        self.last_targets = [VelocityCommand::ZERO; 2];
        self.way_rate = 0.0;
    }

    /// Shapes the linear and lateral velocity each on its own toward `target`,
    /// moving at `rates`, over `dt` s: by `accel` and `decel`, and under a finite
    /// `jerk` as an S-curve, the linear one by the acceleration and toward the
    /// ceiling `planned` where given ([`Self::plan_step`]).
    fn shape_parts(
        &mut self,
        target: &VelocityCommand,
        (rate_linear, rate_lateral): (f64, f64),
        (accel, decel, jerk): (f64, f64, f64),
        planned: Option<(f64, f64)>,
        dt: f64,
    ) {
        if jerk.is_finite() {
            let (v, a) = planned_step(
                self.current_linear,
                (target.linear, rate_linear),
                (accel, decel, jerk),
                self.accel_linear,
                planned,
                dt,
            )
            .unwrap_or_else(|| {
                ramp_with_jerk(
                    self.current_linear,
                    (target.linear, rate_linear),
                    accel,
                    decel,
                    jerk,
                    self.accel_linear,
                    dt,
                )
            });
            let (v, a) = under_ceiling(
                (self.current_linear, self.accel_linear),
                (v, a),
                self.ceiling,
                (accel, decel, jerk),
                dt,
            );
            self.current_linear = v;
            self.accel_linear = a;
        } else {
            self.current_linear = ramp(self.current_linear, target.linear, accel, decel, dt);
        }

        // Lateral axis — reuses linear accel/decel/jerk parameters.
        // Mecanum strafing may warrant separate lateral params in the future;
        // for now, linear values are a reasonable approximation.
        if jerk.is_finite() {
            let (v, a) = ramp_with_jerk(
                self.current_lateral,
                (target.lateral, rate_lateral),
                accel,
                decel,
                jerk,
                self.accel_lateral,
                dt,
            );
            self.current_lateral = v;
            self.accel_lateral = a;
        } else {
            self.current_lateral = ramp(self.current_lateral, target.lateral, accel, decel, dt);
        }
    }

    /// Shapes the linear and lateral velocity by its size and way toward `target`,
    /// `older` the target two calls back, over `dt` s: the size by `accel`,
    /// `decel` and `jerk` as the speed along, the way turned at the rate the
    /// target's way asks, held by the sliding rate, `lateral` (m/s²) and
    /// `lateral_jerk` ([`Self::set_slide_hold`]), the size by the acceleration
    /// and toward the ceiling `planned` where given ([`Self::plan_step`]). A target
    /// the other way round is not turned toward at speed: the size comes down
    /// first.
    fn slide(
        &mut self,
        (target, older): ((f64, f64), (f64, f64)),
        (accel, decel, jerk): (f64, f64, f64),
        (lateral, lateral_jerk): (f64, f64),
        planned: Option<(f64, f64)>,
        dt: f64,
    ) {
        let speed = self.current_linear.hypot(self.current_lateral);
        let mut wanted = target.0.hypot(target.1);
        let way = if speed > SLIDE_MIN_MPS {
            self.current_lateral.atan2(self.current_linear)
        } else {
            target.1.atan2(target.0)
        };
        let wanted_way = if wanted > 1e-9 {
            target.1.atan2(target.0)
        } else {
            way
        };
        let error = crate::kinematics::normalize_angle(wanted_way - way);
        let turning_back = error.abs() > std::f64::consts::FRAC_PI_2;
        if turning_back {
            wanted = 0.0;
        }

        let bound = accel.max(decel);
        let speed_rate = ((wanted - older.0.hypot(older.1)) / (2.0 * dt)).clamp(-bound, bound);
        let speed_rate = if wanted >= self.profile.max_linear_speed - 1e-9 {
            speed_rate.min(0.0)
        } else {
            speed_rate
        };
        let (size, size_accel) = if jerk.is_finite() {
            let step = planned_step(
                speed,
                (wanted, speed_rate),
                (accel, decel, jerk),
                self.accel_linear,
                planned.filter(|_| !turning_back),
                dt,
            )
            .unwrap_or_else(|| {
                ramp_with_jerk(
                    speed,
                    (wanted, speed_rate),
                    accel,
                    decel,
                    jerk,
                    self.accel_linear,
                    dt,
                )
            });
            under_ceiling(
                (speed, self.accel_linear),
                step,
                self.ceiling,
                (accel, decel, jerk),
                dt,
            )
        } else {
            (ramp(speed, wanted, accel, decel, dt), 0.0)
        };

        let (new_way, rate) = if size <= SLIDE_MIN_MPS {
            (wanted_way, 0.0)
        } else if turning_back {
            (way, 0.0)
        } else {
            let floor = size.max(SLIDE_MIN_MPS);
            let across = lateral / floor;
            let turn_max = (accel.min(decel) / floor).min(across);
            let step = lateral_jerk / (2.0 * floor) * dt;
            let asked = (error / dt).clamp(-turn_max, turn_max);
            let rate = asked
                .clamp(self.way_rate - step, self.way_rate + step)
                .clamp(-across, across);
            (rate.mul_add(dt, way), rate)
        };
        let (sin, cos) = new_way.sin_cos();
        self.current_linear = size * cos;
        self.current_lateral = size * sin;
        self.accel_linear = size_accel;
        self.accel_lateral = 0.0;
        self.way_rate = rate;
    }
}

/// Asymmetric ramp: move `current` toward `target` using different rates
/// for acceleration vs deceleration.
///
/// When `current` and `target` have opposite signs (direction reversal),
/// the function splits the step at zero: decel to 0, then accel from 0.
/// This avoids applying the wrong rate across the zero-crossing.
fn ramp(current: f64, target: f64, accel: f64, decel: f64, dt: f64) -> f64 {
    let error = target - current;
    if error.abs() < 1e-12 {
        return target;
    }

    // Direction reversal: split the tick at zero.
    // Phase 1: decel current → 0, Phase 2: accel 0 → target.
    let reversing =
        current.abs() > 1e-9 && target.abs() > 1e-9 && current.signum() != target.signum();

    if reversing {
        // Phase 1: decelerate toward zero.
        let decel_dist = decel * dt;
        if current.abs() > decel_dist {
            // Didn't reach zero yet — still decelerating.
            return current - current.signum() * decel_dist;
        }
        // Reached zero — spend remaining dt accelerating toward target.
        let dt_remaining = dt - current.abs() / decel;
        let accel_dist = accel * dt_remaining;
        let result = target.signum() * accel_dist;
        return if result.abs() >= target.abs() {
            target
        } else {
            result
        };
    }

    // Same-sign or one side is near zero: single-phase ramp.
    let is_decelerating = current.abs() > target.abs();
    let rate = if is_decelerating { decel } else { accel };
    let max_change = rate * dt;

    if error.abs() <= max_change {
        target
    } else {
        current + error.signum() * max_change
    }
}

/// The most, m/s, a jerk-limited ramp may run past its target before easing back
/// rather than snap onto it: a ceiling that moves under the robot by a hair, as
/// steering trims it or a leg's limit takes over, is no reason to change the
/// acceleration in one tick.
///
/// Run past by this and eased back from, a robot ends up no more than twice it
/// above a ceiling, which a field set's top speed must not read as overspeed.
pub(crate) const CROSSING_SLACK_MPS: f64 = 0.002;
const _: () = assert!(2.0 * CROSSING_SLACK_MPS < crate::field_set::OVERSPEED_TOLERANCE);

/// How near, m/s, a target's speed along the way is to a planned step's to be
/// that step ([`VelocityShaper::plan_step`]).
const PLANNED_EPS: f64 = 1e-9;

/// `step`, the speed and acceleration a call shaped from `(vel, cur_accel)` toward
/// its target, kept under `ceiling` (m/s along the way, infinite for none): where the
/// jerk-limited ramp onto the ceiling speeds the robot up less, or `step` would pass
/// the ceiling, the ramp onto the ceiling instead. Both start from the same state, so
/// the one that speeds up less is also the slower. See
/// [`VelocityShaper::set_ceiling`].
fn under_ceiling(
    (vel, cur_accel): (f64, f64),
    step: (f64, f64),
    ceiling: f64,
    (accel, decel, jerk): (f64, f64, f64),
    dt: f64,
) -> (f64, f64) {
    if !(ceiling.is_finite() && jerk.is_finite()) {
        return step;
    }
    let way = if vel.abs() > 1e-12 {
        vel.signum()
    } else if step.0.abs() > 1e-12 {
        step.0.signum()
    } else {
        return step;
    };
    let onto = ramp_with_jerk(vel, (ceiling * way, 0.0), accel, decel, jerk, cur_accel, dt);
    if onto.1 * way < step.1 * way || step.0 * way > ceiling {
        onto
    } else {
        step
    }
}

/// The step from `vel` at `cur_accel` to `target`, m/s, moving at `rate`, m/s², at
/// the acceleration `planned`, m/s², over `dt` s, toward its ceiling: `(target,
/// planned)` where `planned` lands on `target` and is within `accel` speeding up and
/// `decel` slowing down, or the ramp onto the ceiling where that asks for less.
/// `None` otherwise, or without one planned. See [`VelocityShaper::plan_step`].
///
/// A target lowered below the step, as the speed the fields allow, is ramped onto as
/// any target is, but never slowing less than the step: the step is how a point
/// ahead, a stop among them, is reached under the jerk, and the slowing it asks for
/// builds up from the state the shaper leaves. Eased gently onto a lower target
/// instead, the robot is left slowing too little for the point ahead once the target
/// no longer holds it, and runs past it. Both start from the same state, so the
/// harder slowing is also the lower speed: the robot is never above the ramp onto
/// the lowered target.
///
/// The jerk is the planner's to keep: a step past it is one a point ahead,
/// come too late, asks for, and is taken as asked.
fn planned_step(
    vel: f64,
    (target, rate): (f64, f64),
    (accel, decel, jerk): (f64, f64, f64),
    cur_accel: f64,
    planned: Option<(f64, f64)>,
    dt: f64,
) -> Option<(f64, f64)> {
    let (planned, ceiling) = planned?;
    let landed = (0.5 * (cur_accel + planned)).mul_add(dt, vel);
    let way = if vel.abs() > 1e-12 {
        vel.signum()
    } else {
        target.signum()
    };
    let along = planned * way;
    let eps = 1e-9;
    let allowed = along <= accel + eps && along >= -decel - eps && landed * way >= 0.0;
    if !allowed {
        return None;
    }
    if (landed - target).abs() <= 1e-6 {
        let onto = ramp_with_jerk(vel, (ceiling, 0.0), accel, decel, jerk, cur_accel, dt);
        return Some(if onto.1 * way < along {
            onto
        } else {
            (target, planned)
        });
    }
    if (target - landed) * way < 0.0 {
        let onto = ramp_with_jerk(vel, (target, rate), accel, decel, jerk, cur_accel, dt);
        return Some(if onto.1 * way <= along {
            onto
        } else {
            (landed, planned)
        });
    }
    None
}

/// Jerk-limited (S-curve) ramp: smoothly varies acceleration to avoid
/// sudden forces on loads. Returns `(new_velocity, new_acceleration)`.
///
/// Instead of jumping to the full accel/decel rate instantly, the
/// acceleration itself is ramped at `max_jerk` (m/s³). This produces
/// smooth S-shaped velocity transitions critical for high-speed or
/// heavy-load AGV operation.
///
/// **Direction reversal**: when `vel` and `target` have opposite signs,
/// the function first targets zero (using decel rate) before accelerating
/// toward the actual target (using accel rate). This mirrors the
/// zero-crossing split in the trapezoidal `ramp()` function.
///
/// **Moving target**: `target` comes with the rate it moves at, m/s², and the
/// ramp lands on it at that rate, not at rest. Landing on a target that keeps
/// falling as if it stood still, the ramp eases off each time it nears it and
/// trails it by `a² / 2j` for good, `a` the target's rate: a robot slowing to a
/// stop that way reaches it a few tenths of a metre per second too fast. Tracking
/// the rate, it trails only until it has caught up, slowing harder than the
/// target meanwhile where the rate leaves room.
fn ramp_with_jerk(
    vel: f64,
    (target, target_rate): (f64, f64),
    max_accel: f64,
    max_decel: f64,
    max_jerk: f64,
    cur_accel: f64,
    dt: f64,
) -> (f64, f64) {
    let error = target - vel;

    // Already at target, moving with it.
    if error.abs() < 1e-12 && (cur_accel - target_rate).abs() < 1e-12 {
        return (target, target_rate);
    }

    // Direction reversal: decelerate to zero first, then accelerate.
    // Once vel reaches ~0 with ~0 accel, the next tick will naturally
    // start accelerating toward the real target (reversing = false).
    let reversing = vel.abs() > 1e-9 && target.abs() > 1e-9 && vel.signum() != target.signum();

    let (effective_target, effective_rate) = if reversing {
        (0.0, 0.0)
    } else {
        (target, target_rate)
    };
    let effective_error = effective_target - vel;

    // When reversing toward zero, always use decel rate.
    // Otherwise, select accel/decel based on whether we're speeding up or slowing down.
    let is_decelerating = reversing
        || vel.abs() > effective_target.abs()
        || (vel.signum() != effective_target.signum() && vel.abs() > 1e-9);
    let max_rate = if is_decelerating {
        max_decel
    } else {
        max_accel
    };

    // Easing from `a` onto the target's rate at the jerk gains `(a − rate)² / 2j`
    // on it, so the most the acceleration may differ from that rate with `e` left
    // to close is `√(2j·|e|)`: with `e` as this tick will leave it, less half a
    // step for the tick it takes to act. It comes down smoothly as the gap closes
    // and lands on the rate as the speed lands on the target; far off it is the
    // full rate. The overshoot guard below catches any residual.
    let step = max_jerk * dt;
    let ahead = (cur_accel - effective_rate).mul_add(-dt, effective_error);
    let closing = (step * step / 4.0 + 2.0 * max_jerk * ahead.abs()).sqrt() - step / 2.0;
    let desired_accel = ahead
        .signum()
        .mul_add(closing, effective_rate)
        .clamp(-max_rate, max_rate);

    // Jerk-limit the acceleration change.
    let jerk_step = max_jerk * dt;
    let accel_delta = desired_accel - cur_accel;
    let new_accel = if accel_delta.abs() <= jerk_step {
        desired_accel
    } else {
        cur_accel + accel_delta.signum() * jerk_step
    };

    // Apply acceleration (trapezoidal integration for better accuracy).
    let new_vel = vel + 0.5 * (cur_accel + new_accel) * dt;

    // Overshoot protection: if we crossed the effective target, snap onto it,
    // its acceleration a jerk's step toward the target's rate: a target that
    // steps, as a leg's limit takes over, reads as moving at no rate a robot
    // could follow, and the acceleration snapped onto it would change in one
    // tick. Onto a stop, at that rate at once, or the robot would run on past
    // it the other way. A crossing the jerk takes back within
    // `CROSSING_SLACK_MPS` is eased back from instead, but never one through a
    // stop. So is one that leaves the robot slower than a moving target, which
    // bounds the speed and is not passed so: snapped up onto it, the speed would
    // jump, its change in one tick past any jerk.
    let crossed = (vel <= effective_target && new_vel > effective_target + 1e-9)
        || (vel >= effective_target && new_vel < effective_target - 1e-9);
    let moving = effective_target.abs() > 1e-9;
    let slight = moving
        && (new_accel - effective_rate).powi(2) / (2.0 * max_jerk) <= CROSSING_SLACK_MPS
        && (new_vel - effective_target).abs() <= CROSSING_SLACK_MPS;
    let under =
        moving && new_vel.abs() < effective_target.abs() && new_vel * effective_target > 0.0;
    if crossed && !slight && !under {
        let accel = if moving {
            cur_accel + (effective_rate - cur_accel).clamp(-jerk_step, jerk_step)
        } else {
            effective_rate
        };
        return (effective_target, accel);
    }

    (new_vel, new_accel)
}

// ── Envelope sanitisers ───────────────────────────────────────────────

/// Normalise a [`MotionEnvelope`] acceleration cap.
///
/// NaN or negative inputs collapse to `0.0` (no-acceleration fail-safe).
/// Finite non-negative inputs — including `+INFINITY`, the
/// [`MotionEnvelope::UNRESTRICTED`] sentinel — pass through unchanged so
/// that `profile.accel.min(cap)` leaves the profile rate intact when no
/// derate is active.
fn sanitize_accel_cap(cap: f64) -> f64 {
    if cap.is_nan() || cap < 0.0 { 0.0 } else { cap }
}

/// Normalise a [`MotionEnvelope`] `velocity_factor` into `[0.0, 1.0]`.
///
/// NaN and negative values collapse to `0.0` (full-stop fail-safe).
/// Values above `1.0` clamp to `1.0` — safety must never amplify a
/// commanded velocity, matching [`SafetySpeedLimit`](crate::safety::SafetySpeedLimit)'s
/// own factor discipline.
pub(crate) fn sanitize_velocity_factor(factor: f64) -> f64 {
    if factor.is_nan() || factor < 0.0 {
        0.0
    } else {
        factor.min(1.0)
    }
}

// ── Arrival deceleration ──────────────────────────────────────────────

/// Physics-based arrival speed limit.
///
/// Computes the maximum speed at which the robot can travel and still
/// decelerate to `min_speed` over the remaining `distance`, assuming
/// constant deceleration `decel` (m/s² or rad/s²).
///
/// Derived from the kinematic equation `v² = v₀² + 2·a·s`:
///   `max_speed = sqrt(min_speed² + 2 · decel · effective_dist)`
///
/// Returns `f64::INFINITY` when `distance` is large enough that no
/// limiting is needed (caller should clamp to profile max).
#[must_use]
pub fn arrival_speed_limit(distance: f64, decel: f64, min_speed: f64) -> f64 {
    if distance < 0.0 || decel <= 0.0 {
        return min_speed;
    }
    // The last `min_speed_dist` meters are covered at min_speed,
    // so we only need to decelerate over the portion beyond that.
    // min_speed_dist = min_speed² / (2 · decel)
    // Note: decel > 0 is guaranteed by the guard above.
    let min_speed_dist = min_speed * min_speed / (2.0 * decel);

    let effective_dist = distance - min_speed_dist;
    if effective_dist <= 0.0 {
        return min_speed;
    }

    (min_speed * min_speed + 2.0 * decel * effective_dist).sqrt()
}

/// Compute arrival-limited velocity command.
///
/// Caps each axis of `target` so the robot can stop at the goal given
/// `remaining_distance` (m) and `remaining_angle` (rad).
/// Uses the active `DriveProfile`'s deceleration parameters.
#[must_use]
pub fn apply_arrival_limit(
    target: &VelocityCommand,
    remaining_distance: f64,
    remaining_angle: f64,
    profile: &DriveProfile,
) -> VelocityCommand {
    let lin_limit = arrival_speed_limit(
        remaining_distance,
        profile.linear_decel,
        profile.min_linear_speed,
    );
    let ang_limit = arrival_speed_limit(
        remaining_angle.abs(),
        profile.angular_decel,
        profile.min_angular_speed,
    );

    VelocityCommand::new_3axis(
        target.linear.clamp(-lin_limit, lin_limit),
        target.lateral.clamp(-lin_limit, lin_limit),
        target.angular.clamp(-ang_limit, ang_limit),
    )
}

/// Clamp speed: if magnitude is above max, clamp. If magnitude is
/// below min (but non-zero), snap to zero (dead zone).
fn clamp_speed(value: f64, max: f64, min: f64) -> f64 {
    debug_assert!(min <= max, "clamp_speed: min ({min}) > max ({max})");
    let abs = value.abs();
    if abs < 1e-12 {
        return 0.0;
    }
    if abs < min {
        return 0.0;
    }
    if abs > max {
        return value.signum() * max;
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOL: f64 = 1e-6;

    #[test]
    fn shaper_starts_at_zero() {
        let shaper = VelocityShaper::new(DriveMethod::Straight);
        let v = shaper.current_velocity();
        assert!(v.is_stopped());
    }

    #[test]
    fn ramp_accelerates_gradually() {
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        let target = VelocityCommand::new(1.0, 0.0);

        // First tick: should not jump to 1.0 instantly
        let v = shaper.shape(&target, 0.1);
        assert!(v.linear > 0.0, "should start moving");
        assert!(v.linear < 1.0, "should not reach target instantly");
    }

    #[test]
    fn ramp_reaches_target_eventually() {
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        let target = VelocityCommand::new(1.0, 0.0);

        // Tick many times
        for _ in 0..100 {
            let _ = shaper.shape(&target, 0.05);
        }
        let v = shaper.current_velocity();
        assert!((v.linear - 1.0).abs() < TOL, "should reach target");
    }

    #[test]
    fn deceleration_faster_than_acceleration() {
        let profile = DriveProfile::for_method(DriveMethod::Straight);
        assert!(
            profile.linear_decel > profile.linear_accel,
            "decel ({}) should be > accel ({})",
            profile.linear_decel,
            profile.linear_accel,
        );
    }

    #[test]
    fn asymmetric_ramp_behavior() {
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);

        // Accelerate to 1.0
        let target = VelocityCommand::new(1.0, 0.0);
        let mut ticks_to_accel = 0;
        for _ in 0..200 {
            let _ = shaper.shape(&target, 0.05);
            ticks_to_accel += 1;
            if (shaper.current_velocity().linear - 1.0).abs() < TOL {
                break;
            }
        }

        // Decelerate to 0
        let stop = VelocityCommand::ZERO;
        let mut ticks_to_decel = 0;
        for _ in 0..200 {
            let _ = shaper.shape(&stop, 0.05);
            ticks_to_decel += 1;
            if shaper.current_velocity().linear.abs() < TOL {
                break;
            }
        }

        assert!(
            ticks_to_decel < ticks_to_accel,
            "decel ({ticks_to_decel} ticks) should be faster than accel ({ticks_to_accel} ticks)",
        );
    }

    #[test]
    fn speed_clamped_to_profile_max() {
        let mut shaper = VelocityShaper::new(DriveMethod::Accurate);
        let target = VelocityCommand::new(10.0, 0.0); // way above max

        for _ in 0..200 {
            let _ = shaper.shape(&target, 0.05);
        }
        let v = shaper.current_velocity();
        assert!(
            v.linear <= 0.3 + TOL,
            "Accurate max is 0.3, got {}",
            v.linear,
        );
    }

    // RATIONALE: dead-zone snap is a bit-exact literal `0.0` sentinel.
    #[allow(clippy::float_cmp)]
    #[test]
    fn min_speed_dead_zone() {
        // Below min_linear_speed → snap to 0
        let result = clamp_speed(0.01, 1.5, 0.05);
        assert_eq!(result, 0.0);
    }

    #[test]
    fn stop_is_immediate() {
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        let _ = shaper.shape(&VelocityCommand::new(1.0, 0.0), 1.0);
        assert!(shaper.current_velocity().linear > 0.0);

        shaper.stop();
        assert!(shaper.current_velocity().is_stopped());
    }

    #[test]
    fn switch_method_changes_profile() {
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        assert_eq!(shaper.method(), DriveMethod::Straight);

        shaper.set_method(DriveMethod::Accurate);
        assert_eq!(shaper.method(), DriveMethod::Accurate);
    }

    #[test]
    fn lateral_axis_shaped() {
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        let target = VelocityCommand::new_3axis(0.0, 1.0, 0.0);

        let v = shaper.shape(&target, 0.1);
        assert!(v.lateral > 0.0, "lateral should ramp up");
        assert!(v.lateral < 1.0, "lateral should not jump");
    }

    #[test]
    fn angular_axis_shaped() {
        let mut shaper = VelocityShaper::new(DriveMethod::AlignAngle);
        let target = VelocityCommand::new(0.0, 0.5);

        let v = shaper.shape(&target, 0.1);
        assert!(v.angular > 0.0, "angular should ramp up");
        assert!(v.angular < 0.5, "angular should not jump");
    }

    // ── Zero-crossing ramp tests ──────────────────────────

    #[test]
    fn ramp_direction_reversal_uses_decel_then_accel() {
        // Start at +0.5, target -1.0.
        // Should decelerate to 0 first, then accelerate toward -1.0.
        let accel = 0.8;
        let decel = 1.2;
        let dt = 0.05;

        let mut v = 0.5_f64;
        let target = -1.0;

        // First few ticks: should be decelerating (moving toward zero).
        let v1 = ramp(v, target, accel, decel, dt);
        assert!(v1 < v, "should decrease: {v1} < {v}");
        assert!(v1 > 0.0, "should not cross zero in one tick from 0.5");

        // Run until we cross zero.
        v = v1;
        for _ in 0..100 {
            let next = ramp(v, target, accel, decel, dt);
            if next < 0.0 {
                // Just crossed zero — the negative portion should use accel rate.
                // The step that crosses zero should be split:
                // Phase 1: decel |v| → 0, Phase 2: accel 0 → negative.
                let decel_time = v.abs() / decel;
                let remaining_dt = dt - decel_time;
                let expected_magnitude = accel * remaining_dt;
                assert!(
                    (next.abs() - expected_magnitude).abs() < TOL,
                    "zero-crossing: expected magnitude {}, got {}",
                    expected_magnitude,
                    next.abs(),
                );
                break;
            }
            v = next;
        }
    }

    #[test]
    fn ramp_reversal_reaches_target() {
        let mut v = 1.0;
        let target = -1.0;

        for _ in 0..500 {
            v = ramp(v, target, 0.8, 1.2, 0.02);
        }
        assert!((v - target).abs() < TOL, "should reach -1.0, got {v}");
    }

    #[test]
    fn ramp_same_sign_unchanged() {
        // Same sign, acceleration: original behavior preserved.
        let result = ramp(0.5, 1.0, 0.8, 1.2, 0.05);
        // Accel rate: 0.8 * 0.05 = 0.04
        let expected = 0.5 + 0.04;
        assert!((result - expected).abs() < TOL);
    }

    #[test]
    fn ramp_same_sign_decel() {
        // Same sign, deceleration (slowing down).
        let result = ramp(1.0, 0.5, 0.8, 1.2, 0.05);
        // Decel rate: 1.2 * 0.05 = 0.06
        let expected = 1.0 - 0.06;
        assert!((result - expected).abs() < TOL);
    }

    // ── Arrival deceleration tests ────────────────────────

    #[test]
    fn arrival_limit_far_away_no_restriction() {
        // Far from goal: arrival limit should be very high.
        let limit = arrival_speed_limit(10.0, 1.2, 0.05);
        assert!(limit > 4.0, "far away limit should be high, got {limit}");
    }

    #[test]
    fn arrival_limit_close_to_goal() {
        // 0.5m away, decel=1.2, min_speed=0.05
        let limit = arrival_speed_limit(0.5, 1.2, 0.05);
        // sqrt(0.05^2 + 2 * 1.2 * (0.5 - 0.05^2/(2*1.2)))
        // ≈ sqrt(0.0025 + 2 * 1.2 * 0.4990) ≈ sqrt(1.2001) ≈ 1.095
        assert!(limit > 0.05, "should be above min_speed");
        assert!(limit < 1.5, "should be capped for 0.5m, got {limit}");
    }

    #[test]
    fn arrival_limit_at_min_speed_dist() {
        // At exactly min_speed_dist, limit should be min_speed.
        let decel = 1.2;
        let min_speed = 0.1;
        let min_speed_dist = min_speed * min_speed / (2.0 * decel);

        let limit = arrival_speed_limit(min_speed_dist, decel, min_speed);
        assert!(
            (limit - min_speed).abs() < TOL,
            "at min_speed_dist, limit should be min_speed, got {limit}",
        );
    }

    #[test]
    fn arrival_limit_zero_distance() {
        let limit = arrival_speed_limit(0.0, 1.2, 0.05);
        assert!((limit - 0.05).abs() < TOL, "at d=0, should be min_speed");
    }

    #[test]
    fn arrival_limit_negative_distance() {
        let limit = arrival_speed_limit(-1.0, 1.2, 0.05);
        assert!((limit - 0.05).abs() < TOL, "negative d → min_speed");
    }

    #[test]
    fn apply_arrival_limit_caps_linear() {
        let profile = DriveProfile::for_method(DriveMethod::Straight);
        let target = VelocityCommand::new(1.5, 0.0);

        // Close to goal: should cap linear speed.
        let limited = apply_arrival_limit(&target, 0.3, f64::INFINITY, &profile);
        assert!(
            limited.linear < 1.5,
            "should be capped, got {}",
            limited.linear
        );
        assert!(limited.linear > 0.0, "should still be positive");
    }

    #[test]
    fn apply_arrival_limit_caps_angular() {
        let profile = DriveProfile::for_method(DriveMethod::Straight);
        let target = VelocityCommand::new(0.0, 1.0);

        // Small remaining angle.
        let limited = apply_arrival_limit(&target, f64::INFINITY, 0.1, &profile);
        assert!(
            limited.angular < 1.0,
            "angular should be capped, got {}",
            limited.angular
        );
    }

    #[test]
    fn apply_arrival_limit_preserves_sign() {
        let profile = DriveProfile::for_method(DriveMethod::Straight);
        let target = VelocityCommand::new(-1.0, -0.5);

        let limited = apply_arrival_limit(&target, 0.3, 0.2, &profile);
        assert!(limited.linear < 0.0, "should preserve negative sign");
        assert!(
            limited.angular < 0.0,
            "should preserve negative angular sign"
        );
    }

    // ── S-curve (jerk-limited) tests ─────────────────────

    /// Helper: create a high-speed profile with jerk limiting enabled.
    fn high_speed_profile() -> DriveProfile {
        DriveProfile {
            max_linear_speed: 2.5, // ~9 km/h
            min_linear_speed: 0.05,
            max_angular_speed: 0.8,
            min_angular_speed: 0.0,
            linear_accel: 1.0,
            linear_decel: 2.0,
            angular_accel: 0.6,
            angular_decel: 1.0,
            linear_jerk: 5.0,  // m/s³
            angular_jerk: 3.0, // rad/s³
        }
    }

    #[test]
    fn jerk_zero_falls_back_to_trapezoidal() {
        // jerk=0 profiles should behave identically to before.
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        let target = VelocityCommand::new(1.0, 0.0);

        let v = shaper.shape(&target, 0.1);
        // Trapezoidal: 0 + 0.8 * 0.1 = 0.08
        assert!((v.linear - 0.08).abs() < TOL, "got {}", v.linear);
    }

    #[test]
    fn scurve_accel_is_gradual() {
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        shaper.set_profile(high_speed_profile());
        let target = VelocityCommand::new(2.0, 0.0);

        // First tick: acceleration should start from 0, so velocity
        // increase is less than trapezoidal (which would be accel*dt).
        let v1 = shaper.shape(&target, 0.02);
        let trapezoidal_step = 1.0 * 0.02; // accel * dt = 0.02
        assert!(
            v1.linear < trapezoidal_step,
            "S-curve first tick ({}) should be less than trapezoidal ({})",
            v1.linear,
            trapezoidal_step,
        );
        assert!(v1.linear > 0.0, "should start moving");
    }

    /// A target that steps down under a ramp still speeding up, as a slower leg's
    /// limit takes over, to just above the speed the ramp is at, then creeps up, is
    /// eased onto at the jerk: read across its step it would move at the axis's
    /// full rate, and the ramp would be snapped onto it, its acceleration cut at
    /// once.
    #[test]
    fn a_target_stepping_down_under_a_ramp_is_eased_onto_at_the_jerk() {
        let jerk = 2.0;
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        shaper.set_profile(DriveProfile {
            linear_jerk: jerk,
            ..high_speed_profile()
        });
        let dt = 0.02;
        let mut speeds = Vec::new();
        for _ in 0..2 {
            speeds.push(shaper.shape(&VelocityCommand::new(1.0, 0.0), dt).linear);
        }
        let mut target = speeds[1] + 0.0003;
        for _ in 0..20 {
            speeds.push(shaper.shape(&VelocityCommand::new(target, 0.0), dt).linear);
            target += 0.0002;
        }
        let mut last = (0.0, 0.0);
        for (tick, &v) in speeds.iter().enumerate() {
            let accel = (v - last.0) / dt;
            assert!(
                (accel - last.1).abs() <= jerk * dt * (1.0 + 1e-9),
                "tick {tick}: acceleration {:.4} after {:.4}",
                accel,
                last.1
            );
            last = (v, accel);
        }
    }

    #[test]
    fn a_target_lowered_below_a_planned_step_slows_no_less_than_the_step() {
        let jerk = 2.0;
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        shaper.set_profile(DriveProfile {
            linear_jerk: jerk,
            ..high_speed_profile()
        });
        let dt = 0.02;
        for _ in 0..300 {
            let _ = shaper.shape(&VelocityCommand::new(1.0, 0.0), dt);
        }
        // A stop ahead planned under the jerk, its slowing building up a jerk's step a
        // tick from the state the shaper leaves; the fields hold the target at a speed
        // a little under the robot's, below the first steps.
        let (mut v, mut a) = (shaper.current_velocity().linear, shaper.along_accel());
        let fields = v - 0.01;
        for tick in 0..20 {
            let planned = (-jerk).mul_add(dt, a).max(-0.55);
            let landed = (0.5 * (a + planned)).mul_add(dt, v);
            shaper.plan_step(landed, planned, 1.0);
            let speed = shaper
                .shape(&VelocityCommand::new(landed.min(fields), 0.0), dt)
                .linear;
            let accel = shaper.along_accel();
            assert!(
                accel <= planned + 1e-9,
                "tick {tick}: slowing at {accel:.4} against the step's {planned:.4}"
            );
            assert!(
                speed <= landed + 1e-12,
                "tick {tick}: {speed} above the step"
            );
            (v, a) = (speed, accel);
        }
    }

    #[test]
    fn a_target_rising_past_the_ceiling_never_takes_the_robot_past_it() {
        let jerk = 2.0;
        let dt = 0.02;
        for (with_ceiling, ceiling) in [(true, 0.86), (false, 0.86)] {
            let mut shaper = VelocityShaper::new(DriveMethod::Straight);
            shaper.set_profile(DriveProfile {
                linear_jerk: jerk,
                ..high_speed_profile()
            });
            if with_ceiling {
                shaper.set_ceiling(ceiling);
            }
            // A target rising at the robot's own rate, as a bend's limit does, that
            // levels off a hair under the ceiling and then climbs past it.
            let mut target: f64 = 0.0;
            let mut fastest: f64 = 0.0;
            for tick in 0..400 {
                target = if tick < 52 {
                    (target + 0.8 * dt).min(0.85)
                } else if tick < 120 {
                    0.85
                } else {
                    (target + 0.8 * dt).min(1.2)
                };
                let v = shaper.shape(&VelocityCommand::new(target, 0.0), dt).linear;
                fastest = fastest.max(v);
            }
            if with_ceiling {
                assert!(
                    fastest <= ceiling + 2.0 * CROSSING_SLACK_MPS,
                    "{fastest} past {ceiling}"
                );
            } else {
                assert!(fastest > ceiling + 0.1, "the scene runs past: {fastest}");
            }
        }
    }

    #[test]
    fn scurve_reaches_target() {
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        shaper.set_profile(high_speed_profile());
        let target = VelocityCommand::new(2.0, 0.0);

        for _ in 0..500 {
            let _ = shaper.shape(&target, 0.02);
        }
        let v = shaper.current_velocity();
        assert!(
            (v.linear - 2.0).abs() < 0.01,
            "should reach target, got {}",
            v.linear,
        );
    }

    #[test]
    fn scurve_decel_is_smooth() {
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        shaper.set_profile(high_speed_profile());

        // Accelerate to ~2 m/s
        let target = VelocityCommand::new(2.0, 0.0);
        for _ in 0..300 {
            let _ = shaper.shape(&target, 0.02);
        }
        let v_before = shaper.current_velocity().linear;
        assert!(v_before > 1.5, "should be near 2.0, got {v_before}");

        // Now decelerate to 0.5 (simulating Warning safety limit).
        let warning_target = VelocityCommand::new(0.5, 0.0);
        let mut prev_vel = v_before;
        let mut max_decel_seen = 0.0_f64;
        for _ in 0..300 {
            let v = shaper.shape(&warning_target, 0.02);
            let delta = prev_vel - v.linear;
            let instantaneous_decel = delta / 0.02;
            max_decel_seen = max_decel_seen.max(instantaneous_decel);
            prev_vel = v.linear;
            if (v.linear - 0.5).abs() < 0.01 {
                break;
            }
        }
        // Max deceleration should ramp up gradually, not jump to max_decel.
        // With jerk=5.0 and decel=2.0, first tick decel ≈ jerk*dt = 0.1 m/s².
        // It takes decel/jerk = 0.4s to reach full 2.0 m/s².
        assert!(
            max_decel_seen <= 2.0 + 0.1,
            "decel should not exceed profile max, got {max_decel_seen}",
        );
    }

    #[test]
    fn scurve_8kmh_warning_scenario() {
        // 8 km/h = 2.222 m/s, Warning → cap at 0.5 m/s
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        let mut profile = high_speed_profile();
        profile.max_linear_speed = 2.5;
        profile.linear_decel = 2.5; // stronger decel for high speed
        profile.linear_jerk = 5.0;
        shaper.set_profile(profile);

        // Accelerate to ~2.222 m/s (8 km/h)
        let cruise = VelocityCommand::new(2.222, 0.0);
        for _ in 0..500 {
            let _ = shaper.shape(&cruise, 0.02);
        }
        let v_cruise = shaper.current_velocity().linear;
        assert!(v_cruise > 2.0, "should reach ~8 km/h, got {v_cruise}");

        // Warning kicks in: target drops to 0.5 m/s
        let warning = VelocityCommand::new(0.5, 0.0);
        let mut accel_history = Vec::new();
        let mut prev_vel = v_cruise;
        for tick in 0..200 {
            let v = shaper.shape(&warning, 0.02);
            let inst_accel = (v.linear - prev_vel) / 0.02;
            accel_history.push(inst_accel);
            prev_vel = v.linear;
            if (v.linear - 0.5).abs() < 0.02 {
                // Verify it stops in reasonable distance
                let elapsed_s = f64::from(tick + 1) * 0.02;
                assert!(
                    elapsed_s < 3.0,
                    "should reach warning speed within 3s, took {elapsed_s}s",
                );
                break;
            }
        }
        assert!(
            (prev_vel - 0.5).abs() < 0.05,
            "should reach 0.5 m/s, got {prev_vel}",
        );

        // Verify jerk is bounded: consecutive accel changes should be ≤ jerk*dt
        for i in 1..accel_history.len() {
            let jerk = (accel_history[i] - accel_history[i - 1]).abs() / 0.02;
            assert!(
                jerk <= 5.0 + 1.0, // tolerance for discrete integration
                "jerk at tick {i} = {jerk} exceeds limit",
            );
        }
    }

    #[test]
    fn scurve_direction_reversal_decelerates_first() {
        // Start at +1.5, target -1.0.
        // S-curve should decelerate to zero before reversing.
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        shaper.set_profile(high_speed_profile());

        // Accelerate to ~1.5 m/s
        let cruise = VelocityCommand::new(1.5, 0.0);
        for _ in 0..300 {
            let _ = shaper.shape(&cruise, 0.02);
        }
        let v_before = shaper.current_velocity().linear;
        assert!(v_before > 1.0, "should be near 1.5, got {v_before}");

        // Reverse: target = -1.0
        let reverse = VelocityCommand::new(-1.0, 0.0);
        let mut crossed_zero = false;
        let mut was_positive = true;
        let mut max_speed_after_zero = 0.0_f64;

        for _ in 0..500 {
            let v = shaper.shape(&reverse, 0.02);
            if was_positive && v.linear <= 0.0 {
                crossed_zero = true;
                was_positive = false;
            }
            if crossed_zero {
                max_speed_after_zero = max_speed_after_zero.max(v.linear.abs());
            }
            if (v.linear - (-1.0)).abs() < 0.05 {
                break;
            }
        }

        assert!(crossed_zero, "should cross zero");
        let final_v = shaper.current_velocity().linear;
        assert!(
            (final_v - (-1.0)).abs() < 0.1,
            "should reach -1.0, got {final_v}",
        );
    }

    #[test]
    fn scurve_reversal_reaches_target() {
        let mut v = 1.0_f64;
        let mut a = 0.0_f64;
        let target = -1.0;

        for _ in 0..1000 {
            let (nv, na) = ramp_with_jerk(v, (target, 0.0), 1.0, 2.0, 5.0, a, 0.02);
            v = nv;
            a = na;
        }
        assert!((v - target).abs() < 0.01, "should reach -1.0, got {v}");
    }

    // RATIONALE: `stop()` resets each accel field to the literal `0.0` sentinel.
    #[allow(clippy::float_cmp)]
    #[test]
    fn scurve_stop_resets_acceleration() {
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        shaper.set_profile(high_speed_profile());

        let _ = shaper.shape(&VelocityCommand::new(1.0, 0.0), 0.5);
        assert!(shaper.accel_linear != 0.0 || shaper.current_linear > 0.0);

        shaper.stop();
        assert_eq!(shaper.accel_linear, 0.0);
        assert_eq!(shaper.accel_lateral, 0.0);
        assert_eq!(shaper.accel_angular, 0.0);
    }

    // ── MotionEnvelope dynamic cap tests ──────────

    /// Profile with explicit, easily-distinguishable rates so that
    /// envelope composition is observable without S-curve smoothing
    /// (`linear_jerk = 0` → trapezoidal path).
    fn envelope_profile() -> DriveProfile {
        DriveProfile {
            max_linear_speed: 2.0,
            min_linear_speed: 0.05,
            max_angular_speed: 1.5,
            min_angular_speed: 0.0,
            linear_accel: 1.0,
            linear_decel: 2.0,
            angular_accel: 0.8,
            angular_decel: 1.2,
            linear_jerk: 0.0,
            angular_jerk: 0.0,
        }
    }

    #[test]
    fn shape_with_envelope_unrestricted_matches_shape() {
        // Delegate parity: shape() and shape_with_envelope(UNRESTRICTED)
        // must produce bit-identical trajectories from the same initial
        // state, so callers of `shape()` keep their exact trajectories.
        let mut a = VelocityShaper::new(DriveMethod::Straight);
        let mut b = VelocityShaper::new(DriveMethod::Straight);
        a.set_profile(envelope_profile());
        b.set_profile(envelope_profile());

        let target = VelocityCommand::new_3axis(1.5, 0.3, 0.5);
        for _ in 0..40 {
            let va = a.shape(&target, 0.05);
            let vb = b.shape_with_envelope(&target, MotionEnvelope::UNRESTRICTED, 0.05);
            assert!((va.linear - vb.linear).abs() < TOL);
            assert!((va.lateral - vb.lateral).abs() < TOL);
            assert!((va.angular - vb.angular).abs() < TOL);
        }
    }

    #[test]
    fn envelope_caps_linear_accel() {
        // profile.linear_accel = 1.0 m/s². Envelope caps at 0.4 m/s².
        // After 0.1s the velocity must not exceed envelope_rate * dt.
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        shaper.set_profile(envelope_profile());

        let env = MotionEnvelope::new(0.4, f64::INFINITY, 1.0);
        let target = VelocityCommand::new(2.0, 0.0);

        let v = shaper.shape_with_envelope(&target, env, 0.1);
        // Trapezoidal: envelope-capped accel × dt = 0.04 m/s.
        assert!(
            (v.linear - 0.04).abs() < TOL,
            "envelope must cap accel to 0.04 m/s, got {}",
            v.linear,
        );
    }

    #[test]
    fn envelope_caps_angular_accel() {
        // profile.angular_accel = 0.8 rad/s². Envelope caps at 0.3 rad/s².
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        shaper.set_profile(envelope_profile());

        let env = MotionEnvelope::new(f64::INFINITY, 0.3, 1.0);
        let target = VelocityCommand::new(0.0, 1.0);

        let v = shaper.shape_with_envelope(&target, env, 0.1);
        assert!(
            (v.angular - 0.03).abs() < TOL,
            "envelope must cap angular accel to 0.03 rad/s, got {}",
            v.angular,
        );
    }

    #[test]
    fn envelope_does_not_limit_decel() {
        // Brakes must always be available at the full profile rate,
        // independent of envelope. Precondition: current_linear = 1.0 m/s,
        // target = 0. profile.linear_decel = 2.0 m/s² → 1 tick of 0.1s
        // produces 0.8 m/s. A zero-accel envelope must NOT throttle this.
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        shaper.set_profile(envelope_profile());
        // Seed current velocity via a few full-accel ticks.
        let cruise = VelocityCommand::new(1.0, 0.0);
        for _ in 0..50 {
            let _ = shaper.shape_with_envelope(&cruise, MotionEnvelope::UNRESTRICTED, 0.05);
        }
        assert!((shaper.current_linear - 1.0).abs() < 0.01);

        // Envelope denies acceleration entirely but must not gate decel.
        let env = MotionEnvelope::new(0.0, 0.0, 1.0);
        let stop = VelocityCommand::ZERO;
        let v = shaper.shape_with_envelope(&stop, env, 0.1);

        // Expected: 1.0 − 2.0 × 0.1 = 0.8 m/s.
        assert!(
            (v.linear - 0.8).abs() < TOL,
            "decel must stay at profile rate under zero-accel envelope, got {}",
            v.linear,
        );
    }

    #[test]
    fn envelope_velocity_factor_scales_target() {
        // factor = 0.3 with profile.max_linear_speed = 2.0 → cruise
        // should settle around 0.6 m/s even though target is 2.0.
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        shaper.set_profile(envelope_profile());
        let env = MotionEnvelope::new(f64::INFINITY, f64::INFINITY, 0.3);
        let target = VelocityCommand::new(2.0, 0.0);

        for _ in 0..200 {
            let _ = shaper.shape_with_envelope(&target, env, 0.05);
        }
        let v = shaper.current_velocity().linear;
        assert!(
            (v - 0.6).abs() < TOL,
            "factor 0.3 × target 2.0 → 0.6 m/s, got {v}",
        );
    }

    #[test]
    fn envelope_full_stop_drives_to_zero() {
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        shaper.set_profile(envelope_profile());
        // Seed non-zero velocity.
        for _ in 0..30 {
            let _ = shaper.shape_with_envelope(
                &VelocityCommand::new(1.0, 0.0),
                MotionEnvelope::UNRESTRICTED,
                0.05,
            );
        }
        assert!(shaper.current_linear > 0.5);

        // FULL_STOP envelope — target does not matter, must ramp to 0.
        let target = VelocityCommand::new(5.0, 0.0);
        for _ in 0..200 {
            let _ = shaper.shape_with_envelope(&target, MotionEnvelope::FULL_STOP, 0.05);
        }
        assert!(
            shaper.current_linear.abs() < TOL,
            "FULL_STOP envelope must drive velocity to 0, got {}",
            shaper.current_linear,
        );
    }

    #[test]
    fn envelope_nan_accel_fails_safe() {
        // NaN accel cap must behave like 0.0 — no acceleration produced.
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        shaper.set_profile(envelope_profile());
        let env = MotionEnvelope::new(f64::NAN, f64::NAN, 1.0);
        let target = VelocityCommand::new(1.0, 0.0);

        let v = shaper.shape_with_envelope(&target, env, 0.1);
        assert!(
            v.linear.abs() < TOL,
            "NaN accel cap must collapse to 0, got {}",
            v.linear,
        );
    }

    #[test]
    fn envelope_negative_accel_fails_safe() {
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        shaper.set_profile(envelope_profile());
        let env = MotionEnvelope::new(-1.0, -1.0, 1.0);
        let target = VelocityCommand::new(1.0, 0.0);

        let v = shaper.shape_with_envelope(&target, env, 0.1);
        assert!(
            v.linear.abs() < TOL,
            "negative accel cap must collapse to 0, got {}",
            v.linear,
        );
    }

    #[test]
    fn envelope_factor_nan_fails_safe() {
        // NaN velocity_factor must behave like 0.0 — target scales to 0,
        // shaper decelerates to 0 over time.
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        shaper.set_profile(envelope_profile());
        // Seed cruise velocity first under a sane envelope.
        for _ in 0..50 {
            let _ = shaper.shape_with_envelope(
                &VelocityCommand::new(1.0, 0.0),
                MotionEnvelope::UNRESTRICTED,
                0.05,
            );
        }

        let bad = MotionEnvelope::new(f64::INFINITY, f64::INFINITY, f64::NAN);
        for _ in 0..200 {
            let _ = shaper.shape_with_envelope(&VelocityCommand::new(1.0, 0.0), bad, 0.05);
        }
        assert!(
            shaper.current_linear.abs() < TOL,
            "NaN velocity_factor must collapse target to 0, got {}",
            shaper.current_linear,
        );
    }

    #[test]
    fn envelope_factor_above_one_clamped() {
        // Misconfigured factor > 1 must not amplify target. Must settle
        // at profile.max_linear_speed, never above.
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        shaper.set_profile(envelope_profile());
        let env = MotionEnvelope::new(f64::INFINITY, f64::INFINITY, 3.0);
        let target = VelocityCommand::new(10.0, 0.0);

        for _ in 0..400 {
            let _ = shaper.shape_with_envelope(&target, env, 0.05);
        }
        assert!(
            shaper.current_linear <= 2.0 + TOL,
            "factor > 1 must not amplify max speed beyond profile (2.0), got {}",
            shaper.current_linear,
        );
        assert!(shaper.current_linear > 1.9, "must reach profile max");
    }

    #[test]
    fn envelope_tightening_mid_run_clamps_accel_state() {
        // S-curve profile accumulates internal accel_linear. When the
        // envelope tightens mid-flight, accel_linear must be clamped to
        // the new cap so the next tick's ramp does not carry forward
        // a value that violates the envelope.
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        shaper.set_profile(high_speed_profile());

        // Build up acceleration under a permissive envelope.
        let target = VelocityCommand::new(2.0, 0.0);
        for _ in 0..20 {
            let _ = shaper.shape_with_envelope(&target, MotionEnvelope::UNRESTRICTED, 0.02);
        }
        assert!(shaper.accel_linear > 0.3, "should have built accel");

        // Tighten envelope dramatically — accel cap = 0.1 m/s².
        let tight = MotionEnvelope::new(0.1, f64::INFINITY, 1.0);
        let _ = shaper.shape_with_envelope(&target, tight, 0.02);
        assert!(
            shaper.accel_linear <= 0.1 + TOL,
            "accel_linear must be clamped to envelope cap on entry, got {}",
            shaper.accel_linear,
        );
    }

    #[test]
    fn envelope_preserves_jerk_limit() {
        // Jerk is a mechanical property; envelope must not alter it.
        // Under a tight accel cap, jerk-step = profile.linear_jerk × dt
        // should still bound the accel delta per tick.
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        shaper.set_profile(high_speed_profile());
        let env = MotionEnvelope::new(0.2, f64::INFINITY, 1.0);
        let target = VelocityCommand::new(2.0, 0.0);

        let dt = 0.02;
        let jerk_step = 5.0 * dt; // high_speed_profile().linear_jerk = 5.0
        let mut prev_accel = 0.0;
        for _ in 0..50 {
            let _ = shaper.shape_with_envelope(&target, env, dt);
            let delta = (shaper.accel_linear - prev_accel).abs();
            assert!(
                delta <= jerk_step + 1e-9,
                "accel delta {delta} exceeded jerk step {jerk_step}",
            );
            prev_accel = shaper.accel_linear;
        }
    }

    #[test]
    fn regen_cap_limits_normal_deceleration() {
        // A tight regen cap (low CCL) must slow how fast the motor
        // decelerates toward a *non-zero* target — but not below the cap.
        // Bring the robot up to ~1.0 m/s first.
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        shaper.set_profile(envelope_profile()); // linear_decel = 2.0, no jerk
        let cruise = VelocityCommand::new(1.0, 0.0);
        for _ in 0..50 {
            let _ = shaper.shape_with_envelope(&cruise, MotionEnvelope::UNRESTRICTED, 0.1);
        }
        let v0 = shaper.current_linear;
        assert!((v0 - 1.0).abs() < TOL, "should cruise at 1.0, got {v0}");

        // One decel tick toward 0.5 m/s with regen capped at 0.3 m/s².
        let regen = MotionEnvelope::new_with_regen(f64::INFINITY, f64::INFINITY, 1.0, 0.3);
        let _ = shaper.shape_with_envelope(&VelocityCommand::new(0.5, 0.0), regen, 0.1);
        // Δv is bounded by the regen cap (0.3 × 0.1 = 0.03), NOT the profile
        // decel (2.0 × 0.1 = 0.2): velocity should still be ~0.97, not 0.8.
        let dv = v0 - shaper.current_linear;
        assert!(
            (dv - 0.03).abs() < TOL,
            "decel must honour the regen cap (Δv≈0.03), got {dv}",
        );
    }

    #[test]
    fn unrestricted_regen_keeps_full_profile_deceleration() {
        // Contrast with the previous test: without a regen cap, deceleration
        // uses the full profile decel.
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        shaper.set_profile(envelope_profile());
        let cruise = VelocityCommand::new(1.0, 0.0);
        for _ in 0..50 {
            let _ = shaper.shape_with_envelope(&cruise, MotionEnvelope::UNRESTRICTED, 0.1);
        }
        let v0 = shaper.current_linear;
        // Decel toward 0.5 with UNRESTRICTED regen → profile decel 2.0 caps it,
        // so Δv = min(2.0 × 0.1, 1.0 − 0.5) = 0.2.
        let _ = shaper.shape_with_envelope(
            &VelocityCommand::new(0.5, 0.0),
            MotionEnvelope::UNRESTRICTED,
            0.1,
        );
        let dv = v0 - shaper.current_linear;
        assert!(
            (dv - 0.2).abs() < TOL,
            "full profile decel Δv≈0.2, got {dv}"
        );
    }

    #[test]
    fn envelope_factor_applies_to_lateral_axis() {
        // factor = 0.4 must also scale the lateral (strafe) target for
        // Mecanum/DoubleSteer parity with the linear axis.
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        shaper.set_profile(envelope_profile());
        let env = MotionEnvelope::new(f64::INFINITY, f64::INFINITY, 0.4);
        let target = VelocityCommand::new_3axis(0.0, 1.0, 0.0);

        for _ in 0..300 {
            let _ = shaper.shape_with_envelope(&target, env, 0.05);
        }
        assert!(
            (shaper.current_lateral - 0.4).abs() < TOL,
            "lateral must converge to factor × target, got {}",
            shaper.current_lateral,
        );
    }

    #[test]
    fn envelope_factor_caps_max_speed_guardrail() {
        // Even if a caller somehow planted a current_velocity above the
        // envelope-scaled max (e.g. the envelope tightens after cruise),
        // the clamp_speed guardrail must bring it down on the next tick.
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        shaper.set_profile(envelope_profile());
        // Cruise to 2.0 m/s unrestricted.
        for _ in 0..200 {
            let _ = shaper.shape_with_envelope(
                &VelocityCommand::new(2.0, 0.0),
                MotionEnvelope::UNRESTRICTED,
                0.05,
            );
        }
        assert!((shaper.current_linear - 2.0).abs() < TOL);

        // Now pinch the factor. One tick should clip current_linear
        // below profile.max_linear_speed × factor = 1.0 via the ceiling.
        let env = MotionEnvelope::new(f64::INFINITY, f64::INFINITY, 0.5);
        let _ = shaper.shape_with_envelope(&VelocityCommand::new(2.0, 0.0), env, 0.05);
        assert!(
            shaper.current_linear <= 1.0 + TOL,
            "envelope factor must cap max speed to 1.0 m/s, got {}",
            shaper.current_linear,
        );
    }

    #[test]
    fn envelope_full_stop_with_nonzero_target_honours_dead_zone() {
        // When the envelope is FULL_STOP (factor=0, accel=0) the scaled
        // target is 0 and the ramp must converge there. Crucially,
        // clamp_speed's `min > max` path must not trip — the dead-zone
        // guard clips min to the effective ceiling.
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        shaper.set_profile(envelope_profile());
        for _ in 0..30 {
            let _ = shaper.shape_with_envelope(
                &VelocityCommand::new(0.5, 0.0),
                MotionEnvelope::UNRESTRICTED,
                0.05,
            );
        }
        for _ in 0..200 {
            // Caller still commands forward motion — envelope overrides.
            let _ = shaper.shape_with_envelope(
                &VelocityCommand::new(0.5, 0.0),
                MotionEnvelope::FULL_STOP,
                0.05,
            );
        }
        assert!(
            shaper.current_linear.abs() < TOL,
            "FULL_STOP envelope must drive even a non-zero target to 0, got {}",
            shaper.current_linear,
        );
    }

    // RATIONALE: asserts bit-exact pass-through and clamp-to-sentinel
    //            (`0.0`, `1.5`, `f64::INFINITY`) — the sanitize contract.
    #[allow(clippy::float_cmp)]
    #[test]
    fn sanitize_accel_cap_behaviour() {
        assert_eq!(sanitize_accel_cap(0.0), 0.0);
        assert_eq!(sanitize_accel_cap(1.5), 1.5);
        assert_eq!(sanitize_accel_cap(f64::INFINITY), f64::INFINITY);
        assert_eq!(sanitize_accel_cap(-0.1), 0.0);
        assert_eq!(sanitize_accel_cap(f64::NAN), 0.0);
    }

    // RATIONALE: asserts bit-exact pass-through and clamp-to-sentinel
    //            (`0.0`, `1.0`) — the sanitize contract.
    #[allow(clippy::float_cmp)]
    #[test]
    fn sanitize_velocity_factor_behaviour() {
        assert_eq!(sanitize_velocity_factor(0.0), 0.0);
        assert!((sanitize_velocity_factor(0.5) - 0.5).abs() < TOL);
        assert_eq!(sanitize_velocity_factor(1.0), 1.0);
        assert_eq!(sanitize_velocity_factor(2.0), 1.0);
        assert_eq!(sanitize_velocity_factor(-0.1), 0.0);
        assert_eq!(sanitize_velocity_factor(f64::NAN), 0.0);
    }
}
