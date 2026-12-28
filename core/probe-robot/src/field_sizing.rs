//! How long a field set's protective and warning fields must be for the speed it allows.
//!
//! The protective field alone keeps the robot from touching an obstacle: it is drawn for
//! a full-braking stop from the set's top speed, so a warning slowdown that never
//! happened, or a person stepping out close to the robot, still ends before contact. The
//! warning fields only slow the robot ahead of that, at its normal deceleration and
//! jerk, so it seldom has to brake hard. Their speeds split the set's top speed into
//! steps of equal braking distance. See ADR-079 and ADR-099.

/// The physics of one robot model and its scanner. Lengths in m, speeds in m/s,
/// decelerations in m/s², times in s.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldSizing {
    /// From a breach to the brakes acting: scanner response with its multi-sampling,
    /// safety outputs and brake engagement.
    pub reaction_s: f64,
    /// Full braking guaranteed in the worst case: full load, worn brakes, the floor.
    pub brake_decel: f64,
    /// Scanner tolerance, reflective-background supplement and margin.
    pub supplement_m: f64,
    /// How fast an obstacle may close in on the robot; zero for a standing one.
    pub obstacle_speed: f64,
    /// From a warning-field breach to the drive slowing: scanner, control loop, drive.
    pub warning_reaction_s: f64,
    /// The lowest normal deceleration the robot may be held to, regeneration limits
    /// included.
    pub normal_decel: f64,
    /// The lowest jerk the robot's normal slowing may be held to, m/s³: its deceleration
    /// builds up at it and dies away at it again as the robot lands on the slower speed.
    /// Infinite for a robot that slows as a trapezoid.
    pub normal_jerk: f64,
    /// The highest acceleration the robot speeds up at, m/s². Under a jerk a robot still
    /// speeding up when a warning field is breached first lets that acceleration die
    /// away, so it starts slowing later than one cruising; without a jerk it drops the
    /// acceleration at once and this does not count.
    pub speeding_accel: f64,
    /// The speed inside the nearest warning field.
    pub creep_speed: f64,
    /// The narrowest warning band worth drawing: below it the boundary chatters within
    /// the scanner's tolerance.
    pub min_band_m: f64,
    /// The farthest the scanner draws a warning field.
    pub max_reach_m: f64,
    /// Warning fields per set the scanner offers.
    pub max_warnings: u8,
}

/// Why sizing values were refused.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum SizingError {
    #[error("{0} must be finite and above 0")]
    Positive(&'static str),
    #[error("{0} must be finite and not negative")]
    NotNegative(&'static str),
    #[error("max_warnings must be at most 16, the bits a protective-stop device reports")]
    TooManyWarnings,
    #[error("normal_jerk must be above 0, infinite for none")]
    Jerk,
    #[error("speeding_accel must be above 0 with a finite normal_jerk")]
    SpeedingAccel,
}

/// How a robot changes its speed: what its warning fields are drawn for, or what it
/// does now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rates {
    /// Normal deceleration, m/s².
    pub decel: f64,
    /// The jerk the deceleration builds up and dies away at, m/s³; infinite for none.
    pub jerk: f64,
    /// The acceleration the robot speeds up at, m/s².
    pub accel: f64,
}

/// The warning fields of one set: the speed inside each and where each begins.
#[derive(Debug, Clone, PartialEq)]
pub struct WarningPlan {
    /// The protective field drawn for this set, which the warning fields stack on, m.
    pub protective_m: f64,
    /// `speeds[0]` is the floor the fields slow the robot to (the creep speed, or the
    /// top speed of the forward set below) and `speeds[n]` the set's top speed; inside
    /// warning field `i` (1 = nearest) the robot drives at most `speeds[i - 1]`.
    pub speeds: Vec<f64>,
    /// Outer boundary of each warning field from the robot, nearest first, m.
    pub bounds_m: Vec<f64>,
    /// Room in the nearest warning field kept for the change down to the set below:
    /// what an obstacle closes at the floor speed while the scanner confirms that set,
    /// m. Zero for a plan that slows to the creep speed.
    pub switch_m: f64,
}

impl WarningPlan {
    /// How many warning fields the set draws.
    #[must_use]
    pub fn warnings(&self) -> usize {
        self.bounds_m.len()
    }

    /// The speed allowed while warning field `field` (1 = nearest) is breached. A field
    /// past the plan's last counts as the last; with no warning fields the top speed
    /// stands, the protective field being enough.
    #[must_use]
    pub fn speed_inside(&self, field: usize) -> f64 {
        let n = self.warnings();
        if n == 0 {
            return self.speeds[0];
        }
        self.speeds[field.clamp(1, n) - 1]
    }
}

impl FieldSizing {
    /// Checks every value is usable.
    ///
    /// # Errors
    /// [`SizingError`] naming the first value out of range.
    pub fn validate(&self) -> Result<(), SizingError> {
        for (name, v) in [
            ("brake_decel", self.brake_decel),
            ("normal_decel", self.normal_decel),
            ("min_band_m", self.min_band_m),
            ("max_reach_m", self.max_reach_m),
        ] {
            if !(v.is_finite() && v > 0.0) {
                return Err(SizingError::Positive(name));
            }
        }
        for (name, v) in [
            ("reaction_s", self.reaction_s),
            ("supplement_m", self.supplement_m),
            ("obstacle_speed", self.obstacle_speed),
            ("warning_reaction_s", self.warning_reaction_s),
            ("speeding_accel", self.speeding_accel),
            ("creep_speed", self.creep_speed),
        ] {
            if !(v.is_finite() && v >= 0.0) {
                return Err(SizingError::NotNegative(name));
            }
        }
        if self.normal_jerk.is_nan() || self.normal_jerk <= 0.0 {
            return Err(SizingError::Jerk);
        }
        // Left at zero under a jerk, every robot speeding up would be held to slower
        // rungs than drawn, with nothing to say why.
        if self.normal_jerk.is_finite() && self.speeding_accel <= 0.0 {
            return Err(SizingError::SpeedingAccel);
        }
        if self.max_warnings > 16 {
            return Err(SizingError::TooManyWarnings);
        }
        Ok(())
    }

    /// The protective field a robot at `speed` needs to stop before an obstacle that
    /// keeps closing in at [`obstacle_speed`](Self::obstacle_speed) while it stops:
    /// `v·T + v²/(2·a_b) + v_o·(T + v/a_b) + Z`.
    #[must_use]
    pub fn protective_length(&self, speed: f64) -> f64 {
        let stop_time = self.reaction_s + speed / self.brake_decel;
        speed * self.reaction_s
            + speed * speed / (2.0 * self.brake_decel)
            + self.obstacle_speed * stop_time
            + self.supplement_m
    }

    /// The fastest speed a protective field of `length_m` covers: the positive root of
    /// [`protective_length`](Self::protective_length). Zero when the field does not
    /// even cover the supplement.
    #[must_use]
    pub fn max_speed_for(&self, length_m: f64) -> f64 {
        let a = self.brake_decel;
        let b = self.reaction_s + self.obstacle_speed / a;
        let room = length_m - self.supplement_m - self.obstacle_speed * self.reaction_s;
        if room <= 0.0 {
            return 0.0;
        }
        a * (-b + (b * b + 2.0 * room / a).sqrt())
    }

    /// The warning fields for a set whose top speed is `top_speed` and whose protective
    /// field is drawn `protective_m` long: as many as fit, each band at least
    /// [`min_band_m`](Self::min_band_m) wide, the outermost within
    /// [`max_reach_m`](Self::max_reach_m), and no more than the scanner offers. No
    /// warning field when the top speed is at or below the creep speed or no band fits:
    /// the protective field still stops the robot, only harder.
    ///
    /// The bands stack on the protective field as drawn, not as needed: a longer drawing
    /// moves them out, so each still has its full width to slow the robot in.
    #[must_use]
    pub fn warning_plan(&self, top_speed: f64, protective_m: f64) -> WarningPlan {
        self.warning_plan_down_to(top_speed, self.creep_speed, protective_m, 0.0)
    }

    /// The warning fields for a forward set that changes down to the forward set below
    /// it, whose top speed is `floor`: as [`warning_plan`](Self::warning_plan), but the
    /// ladder slows the robot only to `floor`, where the set below takes over with its
    /// shorter protective field and its own warning fields. The nearest band also holds
    /// what an obstacle closes at `floor` for `switch_s` (the scanner's confirm timeout)
    /// while the robot waits for that set. Slowing a fast set all the way to the creep
    /// speed leaves no band within the scanner's reach above a few metres a second.
    /// See ADR-079 Am.15.
    #[must_use]
    pub fn warning_plan_down_to(
        &self,
        top_speed: f64,
        floor: f64,
        protective_m: f64,
        switch_s: f64,
    ) -> WarningPlan {
        let switch_m = floor * switch_s;
        let mut plan = WarningPlan {
            protective_m,
            speeds: vec![top_speed],
            bounds_m: Vec::new(),
            switch_m,
        };
        if top_speed <= floor {
            return plan;
        }
        for n in (1..=usize::from(self.max_warnings)).rev() {
            let speeds = Self::ladder(floor, top_speed, n);
            let mut bounds = Vec::with_capacity(n);
            let mut edge = protective_m;
            let mut fits = true;
            for i in 1..=n {
                let room = if i == 1 { switch_m } else { 0.0 };
                let band = self.band(speeds[i], speeds[i - 1]) + room;
                if band < self.min_band_m {
                    fits = false;
                    break;
                }
                edge += band;
                bounds.push(edge);
            }
            if fits && edge <= self.max_reach_m {
                plan.speeds = speeds;
                plan.bounds_m = bounds;
                return plan;
            }
        }
        plan
    }

    /// Speeds `floor..=top` in `n` steps of equal braking distance.
    fn ladder(floor: f64, top: f64, n: usize) -> Vec<f64> {
        let low = floor * floor;
        let span = top * top - low;
        // Lossless: n is at most 16.
        #[allow(clippy::cast_precision_loss)]
        let n_f = n as f64;
        (0..=n)
            .map(|i| {
                #[allow(clippy::cast_precision_loss)]
                let i_f = i as f64;
                (low + i_f / n_f * span).sqrt()
            })
            .collect()
    }

    /// The rates the warning fields are drawn for.
    #[must_use]
    pub fn normal_rates(&self) -> Rates {
        Rates {
            decel: self.normal_decel,
            jerk: self.normal_jerk,
            accel: self.speeding_accel,
        }
    }

    /// The band in which a robot at `from` slows to `to` before the obstacle crosses it,
    /// at the normal rates.
    fn band(&self, from: f64, to: f64) -> f64 {
        self.width(from, to, self.normal_rates())
    }

    /// The band in which a robot that may be at `from` slows to `to` at `rates`: the way
    /// it drives through the reaction time, the way it slows ([`slowing`]), what the
    /// obstacle closes meanwhile, and, under a jerk, how much later a robot still
    /// speeding up starts slowing ([`Self::speeding_up_m`]). It rises with `from`.
    fn width(&self, from: f64, to: f64, rates: Rates) -> f64 {
        let (distance, time) = slowing(from, to, rates.decel, rates.jerk);
        from * self.warning_reaction_s
            + distance
            + self.obstacle_speed * (self.warning_reaction_s + time)
            + self.speeding_up_m(from, rates)
    }

    /// How much farther a robot speeding up toward `top` (m/s) drives before it starts
    /// to slow, obstacle closing included, than one cruising at `top`, breached at the
    /// worst moment, m. Zero without a jerk: the acceleration drops at once, inside the
    /// reaction time a cruising robot is given too.
    ///
    /// The worst robot speeds up at `c` through the reaction time `T` and only then lets
    /// `c` die away at the jerk `J`, landing on `top` as it would have. Against a cruising
    /// robot that drives `(top + v_o)·c/J − c²T/(2J) − cT²/2 − c³/(6J²)` farther, rising
    /// with `c` up to `c* = √(2J(top + v_o)) − J·T`. The robot holds no more than
    /// `rates.accel`, nor more than speeding up from standing to `top` leaves room for:
    /// built up and let go at the jerk with the reaction between, `c²/J + c·T ≤ top`.
    fn speeding_up_m(&self, top: f64, rates: Rates) -> f64 {
        let (t, j, v_o) = (self.warning_reaction_s, rates.jerk, self.obstacle_speed);
        if !(j.is_finite() && j > 0.0 && rates.accel > 0.0 && top > 0.0) {
            return 0.0;
        }
        let room = j * (-t + t.mul_add(t, 4.0 * top / j).sqrt()) / 2.0;
        let worst = ((2.0 * j * (top + v_o)).sqrt() - j * t).max(0.0);
        let c = worst.min(rates.accel).min(room);
        let farther = (top + v_o) * c / j
            - c * c * t / (2.0 * j)
            - c * t * t / 2.0
            - c * c * c / (6.0 * j * j);
        farther.max(0.0)
    }

    /// The fastest a robot may enter a band `band_m` wide and still slow to `to` within
    /// it at `rates`: the root `u` of [`Self::width`] at those rates instead of the
    /// normal ones. It is `to` itself when the robot cannot slow at all.
    ///
    /// The root for a robot cruising into the band is found in closed form
    /// ([`Self::cruising_entry`]); a robot speeding up needs more room, so its root lies
    /// below that one and is found by halving between the two.
    #[must_use]
    pub fn entry_speed(&self, to: f64, band_m: f64, rates: Rates) -> f64 {
        let cruising = self.cruising_entry(to, band_m, rates.decel, rates.jerk);
        if cruising <= to || self.speeding_up_m(cruising, rates) <= 0.0 {
            return cruising;
        }
        if self.width(to, to, rates) > band_m {
            return to;
        }
        let (mut low, mut high) = (to, cruising);
        // Fifty halvings leave less than a nanometre a second of a few metres a second.
        for _ in 0..50 {
            let mid = f64::midpoint(low, high);
            if self.width(mid, to, rates) <= band_m {
                low = mid;
            } else {
                high = mid;
            }
        }
        low
    }

    /// The fastest a robot cruising into a band `band_m` wide may enter it and still
    /// slow to `to` within it at `decel` (m/s²) and `jerk` (m/s³, infinite for none):
    /// the root `u` of `u·T + d(u) + v_o·(T + t(u)) = w`, `d` and `t` the slowing's
    /// distance and time ([`slowing`]). It is `to` itself when the robot cannot slow at
    /// all.
    ///
    /// Where the deceleration builds up to `decel` the width is a quadratic in `u`;
    /// short of it, where `u − s < a²/J`, a cubic in `x = √((u − s)/J)`,
    /// `J·x³ + J·T·x² + 2(s + v_o)·x + (s + v_o)·T = w`, solved by Newton's method from
    /// the end where the two meet: rising and convex for `x ≥ 0`, it closes on the root
    /// from above without overshooting.
    fn cruising_entry(&self, to: f64, band_m: f64, decel: f64, jerk: f64) -> f64 {
        if !(decel.is_finite() && decel > 0.0 && jerk > 0.0) {
            return to;
        }
        let (t_r, v_o) = (self.warning_reaction_s, self.obstacle_speed);
        if jerk.is_finite() {
            let x_full = decel / jerk;
            let width = |x: f64| {
                let u = jerk.mul_add(x * x, to);
                let (distance, time) = slowing(u, to, decel, jerk);
                u * t_r + distance + v_o * (t_r + time)
            };
            if band_m < width(x_full) {
                let s = to + v_o;
                let f = |x: f64| {
                    (jerk * x).mul_add(x * (x + t_r), 2.0 * s * x) + s.mul_add(t_r, -band_m)
                };
                if f(0.0) >= 0.0 {
                    return to;
                }
                let df = |x: f64| (3.0 * jerk * x).mul_add(x, 2.0 * jerk * t_r * x) + 2.0 * s;
                let mut x = x_full;
                for _ in 0..64 {
                    let step = f(x) / df(x);
                    x -= step;
                    if step.abs() < 1e-13 {
                        break;
                    }
                }
                return jerk.mul_add(x * x, to).max(to);
            }
        }
        let ramp = if jerk.is_finite() { decel / jerk } else { 0.0 };
        let b = t_r + ramp / 2.0 + v_o / decel;
        let c =
            band_m + to * to / (2.0 * decel) - to * ramp / 2.0 + v_o * (to / decel - t_r - ramp);
        if c <= 0.0 {
            return to;
        }
        // The positive root in a form that keeps its digits as `decel` shrinks.
        let entry = 2.0 * c / (b + b.mul_add(b, 2.0 * c / decel).sqrt());
        entry.max(to)
    }

    /// The speed rung `rung` of `plan` allows when the robot changes speed at `rates`
    /// rather than at its normal ones: rung 0 is the plan's floor, and each rung above is
    /// as fast as its band still slows the robot to the rung below, never faster than the
    /// plan's own. Inside warning field `i` the robot drives at most rung `i - 1`, and
    /// rung `n` caps the set's top speed. With a deceleration and a jerk at the normal
    /// ones or above and an acceleration at the drawn one or below it is the plan's
    /// speed: none of those needs a wider band. See ADR-099.
    #[must_use]
    pub fn speed_at(&self, plan: &WarningPlan, rung: usize, rates: Rates) -> f64 {
        let rung = rung.min(plan.warnings());
        if rates.decel >= self.normal_decel
            && rates.jerk >= self.normal_jerk
            && (rates.accel <= self.speeding_accel || !rates.jerk.is_finite())
        {
            return plan.speeds[rung];
        }
        let mut speed = plan.speeds[0];
        let mut inner = plan.protective_m;
        for (i, &outer) in plan.bounds_m.iter().enumerate().take(rung) {
            // The room kept for the change down is not room to slow in.
            let room = if i == 0 { plan.switch_m } else { 0.0 };
            speed = plan.speeds[i + 1].min(self.entry_speed(speed, outer - inner - room, rates));
            inner = outer;
        }
        speed
    }
}

/// How far and how long a robot takes to slow from `from` to `to` (m/s), at `decel`
/// (m/s²) under `jerk` (m/s³, infinite for none), from no deceleration to landing on
/// `to` with none: (m, s).
///
/// The deceleration builds up at the jerk and dies away at it again. Where the speed
/// to shed is at least `a²/J` it reaches `a` and holds it between, and the way is the
/// trapezoid's `(u² − s²)/(2a)` plus `(u + s)·a/(2J)`. Short of that it peaks below `a`
/// and the slowing takes `2·√((u − s)/J)` at the mean speed `(u + s)/2`. Both are no
/// longer with a harder deceleration or a sharper jerk.
fn slowing(from: f64, to: f64, decel: f64, jerk: f64) -> (f64, f64) {
    let shed = from - to;
    if shed <= 0.0 {
        return (0.0, 0.0);
    }
    if jerk.is_finite() && shed < decel * decel / jerk {
        let time = 2.0 * (shed / jerk).sqrt();
        return ((from + to) * time / 2.0, time);
    }
    let ramp = if jerk.is_finite() { decel / jerk } else { 0.0 };
    let distance = (from * from - to * to) / (2.0 * decel) + (from + to) * ramp / 2.0;
    (distance, shed / decel + ramp)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rates slowing at `decel` under `jerk` and speeding up at 0.8 m/s².
    fn r(decel: f64, jerk: f64) -> Rates {
        Rates {
            decel,
            jerk,
            accel: 0.8,
        }
    }

    /// Illustrative values, not a site's.
    fn sizing() -> FieldSizing {
        FieldSizing {
            reaction_s: 0.30,
            brake_decel: 1.0,
            supplement_m: 0.15,
            obstacle_speed: 0.0,
            warning_reaction_s: 0.15,
            normal_decel: 0.5,
            normal_jerk: f64::INFINITY,
            speeding_accel: 0.0,
            creep_speed: 0.3,
            min_band_m: 0.30,
            max_reach_m: 10.0,
            max_warnings: 10,
        }
    }

    /// [`sizing`] drawn for a robot that slows under `jerk`, m/s³.
    fn jerked(jerk: f64) -> FieldSizing {
        FieldSizing {
            normal_jerk: jerk,
            speeding_accel: 0.8,
            ..sizing()
        }
    }

    /// The plan for a protective field drawn exactly as long as `v` needs.
    fn exact_plan(s: &FieldSizing, v: f64) -> WarningPlan {
        s.warning_plan(v, s.protective_length(v))
    }

    #[test]
    fn a_longer_protective_field_moves_the_warning_fields_out() {
        let s = sizing();
        let exact = exact_plan(&s, 1.0);
        let drawn = s.warning_plan(1.0, exact.protective_m + 0.2);
        assert_eq!(drawn.warnings(), exact.warnings());
        for (a, b) in exact.bounds_m.iter().zip(&drawn.bounds_m) {
            assert!((b - a - 0.2).abs() < 1e-12, "{a} -> {b}");
        }
    }

    #[test]
    fn the_protective_field_covers_a_full_braking_stop() {
        let s = sizing();
        // 1.5 · 0.3 + 1.5² / 2 + 0.15
        assert!((s.protective_length(1.5) - 1.725).abs() < 1e-12);
        assert!((s.max_speed_for(1.725) - 1.5).abs() < 1e-9);
        assert!(
            s.max_speed_for(0.1).abs() < 1e-12,
            "not even the supplement"
        );

        let walking = FieldSizing {
            obstacle_speed: 1.6,
            ..s
        };
        let length = walking.protective_length(1.5);
        assert!((length - 4.605).abs() < 1e-9, "{length}");
        assert!((walking.max_speed_for(length) - 1.5).abs() < 1e-9);
    }

    #[test]
    fn warning_stages_grow_with_the_square_of_the_speed() {
        let s = sizing();
        let counts: Vec<usize> = [0.3, 0.6, 0.8, 1.0, 1.2, 1.5, 2.0]
            .iter()
            .map(|&v| exact_plan(&s, v).warnings())
            .collect();
        assert_eq!(counts, [0, 1, 2, 4, 6, 9, 10]);

        let plan = exact_plan(&s, 1.5);
        assert!(
            (plan.bounds_m[8] - 5.366).abs() < 1e-3,
            "{:?}",
            plan.bounds_m
        );
        assert!((plan.speeds[0] - 0.3).abs() < 1e-12);
        assert!((plan.speeds[9] - 1.5).abs() < 1e-12);
        // Every band slows by the same braking distance, the nearest is the narrowest.
        let widths: Vec<f64> = std::iter::once(plan.protective_m)
            .chain(plan.bounds_m.iter().copied())
            .collect::<Vec<_>>()
            .windows(2)
            .map(|w| w[1] - w[0])
            .collect();
        assert!(widths.iter().all(|&w| w >= s.min_band_m));
        assert!(widths.windows(2).all(|w| w[0] <= w[1]));
    }

    #[test]
    fn the_speed_inside_a_field_steps_down_toward_the_robot() {
        let plan = exact_plan(&sizing(), 1.0);
        assert_eq!(plan.warnings(), 4);
        assert!(
            (plan.speed_inside(1) - 0.3).abs() < 1e-12,
            "creep in the nearest"
        );
        assert!(plan.speed_inside(4) < 1.0);
        assert!(
            (plan.speed_inside(9) - plan.speed_inside(4)).abs() < 1e-12,
            "past the last"
        );
        let none = exact_plan(&sizing(), 0.3);
        assert!((none.speed_inside(1) - 0.3).abs() < 1e-12);
    }

    #[test]
    fn a_short_reach_leaves_fewer_or_no_warning_fields() {
        let short = FieldSizing {
            max_reach_m: 2.0,
            ..sizing()
        };
        assert_eq!(
            exact_plan(&short, 1.5).warnings(),
            0,
            "1.725 m protective + any band > 2 m"
        );
        assert!(exact_plan(&short, 1.0).warnings() < 4);
    }

    #[test]
    fn bad_values_are_named() {
        let bad = FieldSizing {
            brake_decel: 0.0,
            ..sizing()
        };
        assert_eq!(bad.validate(), Err(SizingError::Positive("brake_decel")));
        let bad = FieldSizing {
            reaction_s: f64::NAN,
            ..sizing()
        };
        assert_eq!(bad.validate(), Err(SizingError::NotNegative("reaction_s")));
        let bad = FieldSizing {
            max_warnings: 17,
            ..sizing()
        };
        assert_eq!(bad.validate(), Err(SizingError::TooManyWarnings));
        for jerk in [0.0, -1.0, f64::NAN] {
            assert_eq!(jerked(jerk).validate(), Err(SizingError::Jerk), "{jerk}");
        }
        assert_eq!(sizing().validate(), Ok(()));
        assert_eq!(jerked(2.0).validate(), Ok(()));
    }

    #[test]
    fn the_entry_speed_undoes_the_band_at_the_normal_deceleration() {
        for jerk in [f64::INFINITY, 2.0, 0.7] {
            for obstacle_speed in [0.0, 1.6] {
                let s = FieldSizing {
                    obstacle_speed,
                    ..jerked(jerk)
                };
                // Speeds to shed both short of a²/J and past it.
                for (from, to) in [
                    (1.5, 1.2),
                    (0.8, 0.3),
                    (2.0, 0.3),
                    (1.52, 1.48),
                    (0.35, 0.3),
                ] {
                    let band = s.band(from, to);
                    let entry = s.entry_speed(to, band, s.normal_rates());
                    assert!(
                        (entry - from).abs() < 1e-9,
                        "J {jerk}, {from} -> {to}: {entry}"
                    );
                }
            }
        }
    }

    /// Under a jerk the deceleration first builds up and last dies away: the trapezoid's
    /// band is short of what the robot slows in, by `(u + s)·a/(2J)` where it reaches the
    /// full deceleration. Short of that it never reaches `a` and the gap is smaller, yet
    /// a step of a few hundredths of a m/s, as a ladder's are, then takes several times
    /// the trapezoid's way.
    #[test]
    fn a_band_drawn_under_a_jerk_holds_the_ramps_of_the_deceleration() {
        let s = sizing();
        let cruising = |jerk: f64| Rates {
            accel: 0.0,
            ..r(0.5, jerk)
        };
        let ramp = |u: f64, to: f64| (u + to) * 0.5 / (2.0 * 2.0);
        let gap = |u: f64, to: f64| {
            s.width(u, to, cruising(2.0)) - s.width(u, to, cruising(f64::INFINITY))
        };
        assert!((gap(1.2, 0.3) - ramp(1.2, 0.3)).abs() < 1e-12);
        let (u, to) = (1.52, 1.48);
        assert!(
            0.0 < gap(u, to) && gap(u, to) < ramp(u, to),
            "{}",
            gap(u, to)
        );
        let way = |jerk: f64| super::slowing(u, to, 0.5, jerk).0;
        assert!(way(2.0) > 3.0 * way(f64::INFINITY));
        assert!(way(0.7) > way(1.0) && way(1.0) > way(2.0));
    }

    /// Under a jerk a robot still speeding up starts slowing later: zero without a jerk,
    /// more the softer the jerk, no more than its acceleration and the room from standing
    /// allow, and on top of the cruising band.
    #[test]
    fn a_band_under_a_jerk_holds_a_robot_still_speeding_up() {
        let s = sizing();
        assert!(s.speeding_up_m(1.5, r(0.5, f64::INFINITY)).abs() < 1e-12);
        let up = |top: f64, jerk: f64, accel: f64| {
            s.speeding_up_m(
                top,
                Rates {
                    accel,
                    ..r(0.5, jerk)
                },
            )
        };
        assert!(up(1.0, 0.7, 0.8) > up(1.0, 1.0, 0.8) && up(1.0, 1.0, 0.8) > up(1.0, 2.0, 0.8));
        assert!(up(1.0, 2.0, 0.8) > up(1.0, 2.0, 0.4) && up(1.0, 2.0, 0.4) > 0.0);
        assert!(up(1.0, 2.0, 0.0).abs() < 1e-12);
        // Speeding up at 0.8 m/s² under 2 m/s³ through 0.15 s, landing on 1 m/s.
        let c: f64 = 0.8;
        let (j, t) = (2.0, 0.15);
        let expected = c / j - c * c * t / (2.0 * j) - c * t * t / 2.0 - c.powi(3) / (6.0 * j * j);
        assert!((up(1.0, 2.0, 0.8) - expected).abs() < 1e-12);
        // At a creeping top there is no room to reach 0.8 m/s² from standing.
        assert!(up(0.3, 0.7, 0.8) < up(0.3, 0.7, 10.0) + 1e-12);
        assert!((up(0.3, 0.7, 0.8) - up(0.3, 0.7, 10.0)).abs() < 1e-12);
        let jerked = jerked(2.0);
        let band = jerked.band(1.0, 0.9);
        assert!(
            (band
                - jerked.width(
                    1.0,
                    0.9,
                    Rates {
                        accel: 0.0,
                        ..r(0.5, 2.0)
                    }
                )
                - up(1.0, 2.0, 0.8))
            .abs()
                < 1e-12
        );
    }

    /// The plan's own speeds stand without recomputing only where no rate the robot
    /// changes speed at needs a wider band than drawn: a harder deceleration, a sharper
    /// jerk or a gentler acceleration never does.
    #[test]
    fn harder_rates_never_need_a_wider_band() {
        let drawn = jerked(1.0).normal_rates();
        let s = sizing();
        for (u, to) in [(1.6, 1.55), (1.2, 0.3), (0.5, 0.3), (2.0, 1.0)] {
            let base = s.width(u, to, drawn);
            for decel in [0.5, 0.7, 1.2] {
                for jerk in [1.0, 1.5, 3.0, 10.0, f64::INFINITY] {
                    for accel in [0.0, 0.2, 0.5, 0.8] {
                        let w = s.width(u, to, Rates { decel, jerk, accel });
                        assert!(
                            w <= base + 1e-12,
                            "{u} -> {to} at {decel} / {jerk} / {accel}: {w} > {base}"
                        );
                    }
                }
            }
        }
    }

    /// A slowing that obeys the jerk, stepped finely: the deceleration builds up at `j`
    /// toward `a` and lets go at `j` just in time to land on `to`. Returns the way it
    /// takes, m, after `reaction` s at `from`.
    fn stepped_slowing(from: f64, to: f64, a: f64, j: f64, reaction: f64) -> f64 {
        let dt = 1e-5;
        let (mut v, mut acc, mut x) = (from, 0.0_f64, from * reaction);
        while v > to + 1e-9 {
            // Let go once what is left to shed is what dying away sheds.
            let letting_go = v - to <= acc * acc / (2.0 * j) + 1e-12;
            acc = if letting_go {
                (acc - j * dt).max(0.0)
            } else {
                (acc + j * dt).min(a)
            };
            if letting_go && acc == 0.0 {
                break;
            }
            let next = (v - acc * dt).max(to);
            x += f64::midpoint(v, next) * dt;
            v = next;
        }
        x
    }

    /// Every band of a plan drawn under a jerk, entered at its rung's speed, slows the
    /// robot to the rung below within it, at jerks from 0.7 to 2 m/s³ and at a gentler
    /// deceleration or jerk than drawn for, at the speeds [`FieldSizing::speed_at`]
    /// leaves.
    #[test]
    fn a_jerk_limited_slowing_ends_inside_each_warning_band() {
        for drawn in [0.7, 1.0, 1.4, 2.0] {
            let s = jerked(drawn);
            let plan = s.warning_plan_down_to(1.52, 1.23, s.protective_length(1.52) + 0.2, 0.2);
            let n = plan.warnings();
            assert!(n >= 1, "J {drawn}");
            for (decel, jerk) in [
                (0.5, drawn),
                (0.55, drawn),
                (0.5, drawn / 2.0),
                (0.4, drawn),
            ] {
                let mut inner = plan.protective_m;
                for rung in 1..=n {
                    let (from, to) = (
                        s.speed_at(&plan, rung, r(decel, jerk)),
                        s.speed_at(&plan, rung - 1, r(decel, jerk)),
                    );
                    let room = if rung == 1 { plan.switch_m } else { 0.0 };
                    let width = plan.bounds_m[rung - 1] - inner - room;
                    let way = stepped_slowing(from, to, decel, jerk, s.warning_reaction_s);
                    assert!(
                        way <= width + 1e-4,
                        "drawn J {drawn}, slowing {decel} / {jerk}, rung {rung}: {from} -> {to} takes {way} of {width}"
                    );
                    assert!(from <= plan.speeds[rung] + 1e-12);
                    inner = plan.bounds_m[rung - 1];
                }
            }
        }
    }

    #[test]
    fn a_softer_jerk_than_drawn_for_lowers_the_rungs_and_a_sharper_one_does_not_raise_them() {
        let s = jerked(2.0);
        let plan = s.warning_plan(1.5, s.protective_length(1.5));
        let n = plan.warnings();
        assert!(n >= 2);
        for rung in 0..=n {
            let drawn = plan.speeds[rung];
            assert!((s.speed_at(&plan, rung, r(0.5, 2.0)) - drawn).abs() < 1e-12);
            assert!((s.speed_at(&plan, rung, r(0.5, f64::INFINITY)) - drawn).abs() < 1e-12);
            assert!((s.speed_at(&plan, rung, r(0.6, 3.0)) - drawn).abs() < 1e-12);
        }
        assert!(s.speed_at(&plan, n, r(0.5, 1.0)) < plan.speeds[n] - 1e-3);
        assert!(
            (s.speed_at(&plan, n, r(0.5, 0.0)) - s.creep_speed).abs() < 1e-12,
            "no jerk to slow by"
        );
    }

    #[test]
    fn a_lower_deceleration_lowers_every_rung_until_each_band_still_slows_the_robot() {
        for obstacle_speed in [0.0, 1.6] {
            let s = FieldSizing {
                obstacle_speed,
                max_reach_m: 30.0,
                ..sizing()
            };
            let plan = s.warning_plan(1.5, s.protective_length(1.5) + 0.5);
            let n = plan.warnings();
            assert!(n >= 1, "{obstacle_speed}");
            for decel in [0.4, 0.25, 0.1] {
                let slow = FieldSizing {
                    normal_decel: decel,
                    ..s
                };
                let mut inner = plan.protective_m;
                for rung in 1..=n {
                    let (from, to) = (
                        s.speed_at(&plan, rung, r(decel, f64::INFINITY)),
                        s.speed_at(&plan, rung - 1, r(decel, f64::INFINITY)),
                    );
                    let width = plan.bounds_m[rung - 1] - inner;
                    assert!(
                        slow.band(from, to) <= width + 1e-9,
                        "rung {rung} at {decel}: {from} -> {to} needs {} of {width}",
                        slow.band(from, to)
                    );
                    assert!(from <= plan.speeds[rung] + 1e-12);
                    inner = plan.bounds_m[rung - 1];
                }
                assert!(
                    s.speed_at(&plan, n, r(decel, f64::INFINITY)) < plan.speeds[n] - 1e-3,
                    "{decel}"
                );
            }
        }
    }

    #[test]
    fn no_deceleration_leaves_the_creep_speed_and_the_normal_one_the_plan() {
        let s = sizing();
        let plan = exact_plan(&s, 1.5);
        let n = plan.warnings();
        for rung in 0..=n {
            assert!((s.speed_at(&plan, rung, r(0.0, f64::INFINITY)) - s.creep_speed).abs() < 1e-12);
            assert!(
                (s.speed_at(&plan, rung, r(s.normal_decel, f64::INFINITY)) - plan.speeds[rung])
                    .abs()
                    < 1e-12
            );
            assert!(
                (s.speed_at(&plan, rung, r(2.0, f64::INFINITY)) - plan.speeds[rung]).abs() < 1e-12
            );
        }
        // Without warning fields the protective field alone stops the robot: no cap.
        let bare = s.warning_plan(0.3, s.protective_length(0.3));
        assert_eq!(bare.warnings(), 0);
        assert!((s.speed_at(&bare, 0, r(0.1, f64::INFINITY)) - 0.3).abs() < 1e-12);
    }

    /// A 3 m/s set slowing to the creep speed has no band within a 10 m reach; slowing
    /// only to the 2.88 m/s set below, it has several, the nearest wide enough to slow
    /// to 2.88 and to wait out the change down.
    #[test]
    fn a_fast_set_slows_to_the_set_below_and_keeps_room_for_the_change_down() {
        let s = sizing();
        let (top, floor, switch_s) = (3.0, 2.88, 0.2);
        let protective = s.protective_length(top);
        assert_eq!(s.warning_plan(top, protective).warnings(), 0);

        let plan = s.warning_plan_down_to(top, floor, protective, switch_s);
        assert!(plan.warnings() >= 5, "{:?}", plan.bounds_m);
        assert!(*plan.bounds_m.last().unwrap() <= s.max_reach_m);
        assert!((plan.speeds[0] - floor).abs() < 1e-12);
        assert!((plan.speed_inside(1) - floor).abs() < 1e-12);
        assert!((plan.switch_m - floor * switch_s).abs() < 1e-12);
        let nearest = plan.bounds_m[0] - plan.protective_m;
        let needed = s.band(plan.speeds[1], floor) + floor * switch_s;
        assert!((nearest - needed).abs() < 1e-9, "{nearest} vs {needed}");

        let to_creep = s.warning_plan(1.5, s.protective_length(1.5));
        assert!(
            to_creep.switch_m.abs() < 1e-12,
            "no change down below creep"
        );
        assert!(
            s.warning_plan_down_to(1.0, 1.0, 1.0, switch_s)
                .bounds_m
                .is_empty()
        );
    }

    #[test]
    fn a_gentler_deceleration_does_not_count_the_room_kept_for_the_change_down() {
        let s = sizing();
        let plan = s.warning_plan_down_to(1.6, 1.2, 1.95, 0.2);
        let decel = 0.25;
        let slow = FieldSizing {
            normal_decel: decel,
            ..s
        };
        let entry = s.speed_at(&plan, 1, r(decel, f64::INFINITY));
        let room = plan.bounds_m[0] - plan.protective_m - plan.switch_m;
        assert!(slow.band(entry, plan.speeds[0]) <= room + 1e-9);
        assert!(entry < plan.speeds[1]);
    }
}
