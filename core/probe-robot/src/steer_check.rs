//! The robot's check of its steering, standing still: each steering wheel is
//! turned a set angle one way, then the other way, then back straight, its drive
//! held at zero speed, and what its feedback and switches read is compared with
//! what was asked.
//!
//! Following a straight link the steering is asked for next to nothing, so a
//! wheel that turns the wrong way or late does not show there; turned on purpose
//! it does. The encoder alone cannot tell a wheel whose motor and encoder are
//! both reversed, as the two agree with each other: a model that fits limit or
//! home switches has them read where its cams are, and they tell, provided a
//! switch detects on one side only. See ADR-090.

use crate::drive::{SteerSwitch, SteerSwitches, SwitchInput};

/// The turns of one check, as shares of [`SteerCheckSpec::sweep_rad`].
const TURNS: [f64; 3] = [1.0, -1.0, 0.0];

/// How a model checks its steering.
#[derive(Debug, Clone, PartialEq)]
pub struct SteerCheckSpec {
    /// How far each wheel is turned either way (rad).
    pub sweep_rad: f64,
    /// How far off the angle asked a wheel may settle (rad).
    pub tolerance_rad: f64,
    /// How long a wheel stays within the tolerance to count as there (ms): one
    /// swinging through it is not.
    pub settle_ms: u64,
    /// How long one turn may take to get there (ms).
    pub move_ms: u64,
    /// The switches fitted, and where each detects its cam.
    pub switches: Vec<SteerSwitch>,
}

impl Default for SteerCheckSpec {
    /// A 10° turn each way, checked to 1°, settled for 100 ms, within 1 s a turn:
    /// starting points to measure each model against. 10° is the error past which
    /// the runtime already holds a steering wheel to a creep, ten times the
    /// tolerance and far inside the cable-wrap limit. 1 s is about four times what a
    /// turn takes the simulated servo, settling included; a wheel slower than that
    /// turns at under a tenth of its rated rate.
    fn default() -> Self {
        Self {
            sweep_rad: 10.0_f64.to_radians(),
            tolerance_rad: 1.0_f64.to_radians(),
            settle_ms: 100,
            move_ms: 1_000,
            switches: Vec::new(),
        }
    }
}

impl SteerCheckSpec {
    /// The longest the check can take (ms): every turn to its limit.
    #[must_use]
    pub const fn limit_ms(&self) -> u64 {
        self.move_ms * TURNS.len() as u64
    }

    /// Why the spec cannot check a robot with `wheels` steering wheels that steer
    /// no farther than `max_steer` (rad) either way, if it cannot.
    ///
    /// # Errors
    /// The setting that is out of its range.
    pub fn check(&self, wheels: usize, max_steer: f64) -> Result<(), &'static str> {
        if wheels == 0 {
            return Err("steer needs a robot with steering wheels");
        }
        if !self.tolerance_rad.is_finite() || self.tolerance_rad <= 0.0 {
            return Err("steer.tolerance_deg must be above 0");
        }
        if !self.sweep_rad.is_finite() || self.sweep_rad < 2.0 * self.tolerance_rad {
            return Err("steer.sweep_deg must be at least twice steer.tolerance_deg");
        }
        if self.sweep_rad > max_steer {
            return Err("steer.sweep_deg must not pass the robot's steering limit");
        }
        if self.move_ms == 0 || self.settle_ms >= self.move_ms {
            return Err("steer.settle_ms must be below steer.move_ms");
        }
        for (i, switch) in self.switches.iter().enumerate() {
            if switch.steer >= wheels {
                return Err("steer.switches: wheel is not one the robot has");
            }
            if !(switch.from_rad.is_finite() && switch.to_rad.is_finite())
                || switch.from_rad > switch.to_rad
            {
                return Err("steer.switches: from_deg must not pass to_deg");
            }
            if self.switches[..i]
                .iter()
                .any(|s| s.steer == switch.steer && s.input == switch.input)
            {
                return Err("steer.switches: one entry per wheel and input");
            }
        }
        Ok(())
    }
}

/// Why a wheel failed the check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SteerFailure {
    /// It turned away from the angle asked.
    Reversed,
    /// It went most of the way, but did not settle within the tolerance.
    Off,
    /// It did not get halfway in the time a turn may take: slow, or not turning.
    Slow,
    /// A switch read otherwise than where its cam is.
    Switch(SwitchInput),
}

/// Why the check found nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SteerUnconfirmed {
    /// It could not start, or was stopped before it was done: a stop, a pause,
    /// the operating switch off automatic, a task.
    Interrupted,
    /// The model fits switches its drive does not report.
    NoSwitches,
}

/// What the check found.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SteerOutcome {
    Passed,
    /// Wheel `wheel` failed, asked to `asked_rad` and read at `read_rad`: the
    /// robot must not drive until a person has seen to it.
    Failed {
        wheel: usize,
        failure: SteerFailure,
        asked_rad: f64,
        read_rad: f64,
    },
    Unconfirmed(SteerUnconfirmed),
}

/// Where the robot's steering checks stand, as the control loop publishes it every
/// tick.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SteerCheckReport {
    /// How many checks were asked for since start-up: the report of one asked
    /// for after another reads a higher round.
    pub round: u32,
    /// What the latest check found; `None` while it runs, and before any.
    pub outcome: Option<SteerOutcome>,
    /// How long the latest check has gone on since it was asked for, its start
    /// warning included (ms): it grows every control tick the check goes on, so a
    /// reader on another clock can tell a check under way from a runtime gone quiet.
    pub elapsed_ms: u64,
    /// The longest the latest check may go on, on the same clock (ms): the start
    /// warning, then every turn to its limit. Zero before any check.
    pub limit_ms: u64,
}

impl SteerCheckReport {
    /// No check asked for yet.
    pub const NONE: Self = Self {
        round: 0,
        outcome: None,
        elapsed_ms: 0,
        limit_ms: 0,
    };
}

/// One check in progress, a step every control tick. It holds no allocation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SteerCheck {
    wheels: usize,
    /// The turn under way, an index into [`TURNS`].
    turn: usize,
    turn_ms: u64,
    /// Where each wheel read as the turn began (rad).
    from: [f64; 2],
    /// Where each wheel read on the last tick (rad).
    last: [f64; 2],
    settled_ms: [u64; 2],
    elapsed_ms: u64,
    outcome: Option<SteerOutcome>,
}

impl SteerCheck {
    /// A check of `wheels` steering wheels reading `at` (rad) as it begins.
    #[must_use]
    pub const fn new(wheels: usize, at: [f64; 2]) -> Self {
        Self {
            wheels,
            turn: 0,
            turn_ms: 0,
            from: at,
            last: at,
            settled_ms: [0; 2],
            elapsed_ms: 0,
            outcome: None,
        }
    }

    /// The angle each wheel is asked to now (rad): straight once the check is over.
    #[must_use]
    pub fn asked(&self, spec: &SteerCheckSpec) -> [f64; 2] {
        let share = if self.outcome.is_some() {
            0.0
        } else {
            TURNS[self.turn]
        };
        let mut asked = [0.0; 2];
        for angle in asked.iter_mut().take(self.wheels) {
            *angle = share * spec.sweep_rad;
        }
        asked
    }

    /// What the check found; `None` while it runs.
    #[must_use]
    pub const fn outcome(&self) -> Option<SteerOutcome> {
        self.outcome
    }

    /// How long the check has run (ms).
    #[must_use]
    pub const fn elapsed_ms(&self) -> u64 {
        self.elapsed_ms
    }

    /// Stops the check before it is done: it found nothing.
    pub fn interrupt(&mut self) {
        if self.outcome.is_none() {
            self.outcome = Some(SteerOutcome::Unconfirmed(SteerUnconfirmed::Interrupted));
        }
    }

    /// Judges one tick of `dt_ms`, the wheels asked to [`asked`](Self::asked) and
    /// read at `read` with `switches` after it; returns what the check found on the
    /// tick it found it.
    ///
    /// A wheel moving away from the angle asked fails at once. One that stays
    /// within the tolerance for [`SteerCheckSpec::settle_ms`] is there; once every
    /// wheel is, each fitted switch must read as its cam lies at the angle asked,
    /// and the next turn begins from where the wheels read. A turn not done in
    /// [`SteerCheckSpec::move_ms`] fails its first wheel short of it: slow if it
    /// still turns toward the angle, at a tolerance a second or faster, or got less
    /// than halfway; off if it stands most of the way there.
    pub fn step(
        &mut self,
        spec: &SteerCheckSpec,
        read: [f64; 2],
        switches: [Option<SteerSwitches>; 2],
        dt_ms: u64,
    ) -> Option<SteerOutcome> {
        if self.outcome.is_some() {
            return None;
        }
        self.elapsed_ms += dt_ms;
        self.turn_ms += dt_ms;
        let asked = self.asked(spec);
        let tolerance = spec.tolerance_rad;
        let last = std::mem::replace(&mut self.last, read);
        for wheel in 0..self.wheels {
            let want = asked[wheel] - self.from[wheel];
            let moved = read[wheel] - self.from[wheel];
            if want.abs() > tolerance && moved * want < 0.0 && moved.abs() > tolerance {
                return self.fail(wheel, SteerFailure::Reversed, asked, read);
            }
            self.settled_ms[wheel] = if (asked[wheel] - read[wheel]).abs() <= tolerance {
                self.settled_ms[wheel] + dt_ms
            } else {
                0
            };
        }
        let short = (0..self.wheels).find(|&w| self.settled_ms[w] < spec.settle_ms);
        if let Some(wheel) = short {
            if self.turn_ms < spec.move_ms {
                return None;
            }
            let want = asked[wheel] - self.from[wheel];
            let moved = read[wheel] - self.from[wheel];
            // Lossless: a tick is far inside the f64 mantissa.
            #[allow(clippy::cast_precision_loss)]
            let turning =
                (read[wheel] - last[wheel]) * want.signum() > tolerance * dt_ms as f64 / 1000.0;
            let failure = if turning || (want.abs() > tolerance && moved / want < 0.5) {
                SteerFailure::Slow
            } else {
                SteerFailure::Off
            };
            return self.fail(wheel, failure, asked, read);
        }
        for switch in spec.switches.iter().filter(|s| s.steer < self.wheels) {
            let Some(wheel) = switches[switch.steer] else {
                self.outcome = Some(SteerOutcome::Unconfirmed(SteerUnconfirmed::NoSwitches));
                return self.outcome;
            };
            if wheel.reads(switch.input) != switch.detects_at(asked[switch.steer]) {
                return self.fail(
                    switch.steer,
                    SteerFailure::Switch(switch.input),
                    asked,
                    read,
                );
            }
        }
        self.turn += 1;
        if self.turn == TURNS.len() {
            self.outcome = Some(SteerOutcome::Passed);
            return self.outcome;
        }
        self.from = read;
        self.turn_ms = 0;
        self.settled_ms = [0; 2];
        None
    }

    fn fail(
        &mut self,
        wheel: usize,
        failure: SteerFailure,
        asked: [f64; 2],
        read: [f64; 2],
    ) -> Option<SteerOutcome> {
        self.outcome = Some(SteerOutcome::Failed {
            wheel,
            failure,
            asked_rad: asked[wheel],
            read_rad: read[wheel],
        });
        self.outcome
    }
}

#[cfg(test)]
mod tests;
