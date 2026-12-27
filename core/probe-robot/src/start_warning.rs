//! The warning before an automatic robot starts after a long standstill.
//!
//! People near a robot that has stood still for a while come to expect it to stay
//! put. So in automatic mode, a robot that has stood for longer than
//! [`StartWarningConfig::standstill_ms`] holds still for
//! [`StartWarningConfig::warning_ms`] while its indicators give the start warning, and
//! only then drives off. The brake stays held through the warning: a standing robot
//! is held, and the brake is released as part of starting.
//!
//! Standing is a commanded speed of zero, whatever the reason: a pause, a stop, a
//! wait between tasks or on the path, or the power being off, so the first start
//! after power-up is warned too. A shorter stop starts again at once. Manual and maintenance modes
//! drive only while a person holds the control, and are never warned. See ADR-079.

/// How long a standstill calls for a warning, and how long the warning lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartWarningConfig {
    /// A standstill longer than this, in milliseconds, is warned before the start.
    pub standstill_ms: u64,
    /// How long the robot warns and holds still before it starts, in milliseconds.
    /// 0 gives no warning.
    pub warning_ms: u64,
}

impl Default for StartWarningConfig {
    fn default() -> Self {
        Self {
            standstill_ms: 10_000,
            warning_ms: 2_000,
        }
    }
}

/// Where the robot is on its way from standing to driving.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// Not on its way: the next start is judged from the standstill.
    Standing,
    /// Warning, with this many milliseconds left before it may start.
    Warning { left_ms: u64 },
    /// Warned of the start it is about to make: it may drive, and that start is
    /// not warned again.
    Warned,
    /// Stood too briefly to need a warning, or on its way: it may drive.
    Cleared,
}

/// The start warning's state, stepped once per control tick.
#[derive(Debug, Clone)]
pub struct StartWarning {
    config: StartWarningConfig,
    /// How long the commanded speed has been zero; saturated at start-up, so the
    /// first start counts as one after a long standstill.
    standstill_ms: u64,
    /// The standstill a warned start ended, kept until the robot moves: a start
    /// stood again before the wheels turn, the brake still held, goes back to it,
    /// for the robot never left the standstill it warned of.
    unmoved_ms: Option<u64>,
    phase: Phase,
}

impl StartWarning {
    #[must_use]
    pub fn new(config: StartWarningConfig) -> Self {
        Self {
            config,
            standstill_ms: u64::MAX,
            unmoved_ms: None,
            phase: Phase::Standing,
        }
    }

    /// Goes by `config` from the next start judged on; a warning under way ends as it
    /// began.
    pub fn set_config(&mut self, config: StartWarningConfig) {
        self.config = config;
    }

    /// Adds a tick of `delta_ms` to the standstill when the robot stood through it, and
    /// ends the standstill when it moved.
    pub fn observe(&mut self, stood: bool, delta_ms: u64) {
        self.standstill_ms = if stood {
            self.standstill_ms.saturating_add(delta_ms)
        } else {
            self.unmoved_ms = None;
            0
        };
    }

    /// The robot wants to drive this tick: whether it must still hold still for the
    /// warning. The first call after a long standstill starts the warning; later calls
    /// count it down by `delta_ms`.
    pub fn hold(&mut self, delta_ms: u64) -> bool {
        match self.phase {
            Phase::Cleared | Phase::Warned => false,
            Phase::Standing => {
                if self.standstill_ms > self.config.standstill_ms && self.config.warning_ms > 0 {
                    self.phase = Phase::Warning {
                        left_ms: self.config.warning_ms,
                    };
                    true
                } else {
                    self.phase = Phase::Cleared;
                    false
                }
            }
            Phase::Warning { left_ms } => {
                if left_ms > delta_ms {
                    self.phase = Phase::Warning {
                        left_ms: left_ms - delta_ms,
                    };
                    true
                } else {
                    // The standstill was warned of: the start it ends is not warned
                    // again by [`Self::sets_off`], unless the robot stands on first.
                    self.phase = Phase::Warned;
                    false
                }
            }
        }
    }

    /// The robot, still held but to go on by itself in `left_ms`, stands this tick of
    /// `delta_ms`: warns of that start ahead, so that the warning is over as the hold is.
    /// The standstill is judged as it will be then. A warning longer than what is left of
    /// the hold runs on past it ([`Self::hold`]). Returns whether the start is being
    /// warned of, or has been.
    pub fn ahead(&mut self, left_ms: u64, delta_ms: u64) -> bool {
        match self.phase {
            Phase::Standing => {
                let stood_ms = self.standstill_ms.saturating_add(left_ms);
                let due = self.config.warning_ms > 0
                    && left_ms <= self.config.warning_ms
                    && stood_ms > self.config.standstill_ms;
                if due {
                    self.phase = Phase::Warning {
                        left_ms: self.config.warning_ms,
                    };
                }
                due
            }
            Phase::Warning { .. } => {
                self.hold(delta_ms);
                true
            }
            Phase::Warned => true,
            Phase::Cleared => false,
        }
    }

    /// The robot, already cleared to drive, moves this tick: whether the standstill
    /// it ends calls for the warning first, which it then starts. A robot stands
    /// while it drives too, at the end of the route it was let on or held to a
    /// speed of 0, and a person near it expects it to stay put as after any other
    /// standstill. Judged only as it moves, so a long wait warns once, at its end,
    /// rather than over and over while the robot still stands.
    pub fn sets_off(&mut self) -> bool {
        if self.phase == Phase::Warned {
            // The start warned of: a wait for the brake after it is a standstill
            // of its own, counted afresh, the one warned of kept until it moves.
            self.phase = Phase::Cleared;
            self.unmoved_ms = Some(self.standstill_ms);
            self.standstill_ms = 0;
            return false;
        }
        let due = matches!(self.phase, Phase::Cleared)
            && self.standstill_ms > self.config.standstill_ms
            && self.config.warning_ms > 0;
        if due {
            self.phase = Phase::Warning {
                left_ms: self.config.warning_ms,
            };
        }
        due
    }

    /// Warns the next start whatever the standstill, as if after a long one. A
    /// warning already under way runs its course; once the robot moves, the start
    /// after is judged from its standstill again.
    pub fn warn_next(&mut self) {
        self.standstill_ms = u64::MAX;
    }

    /// The robot, wanting to drive, has nowhere to go this tick: at the end of what
    /// it was let drive, or held to a speed of 0. A warning under way, or one just
    /// given, is dropped with the start it warned of not made; the standstill goes
    /// on, and the start is judged again from it by [`Self::sets_off`]. A start
    /// warned of and not yet moved, its brake still held, goes back to the
    /// standstill it ended. See ADR-079 D24.
    pub fn held_back(&mut self) {
        if matches!(self.phase, Phase::Warning { .. } | Phase::Warned) {
            self.phase = Phase::Cleared;
        }
        self.back_to_unmoved();
    }

    /// The robot does not want to drive this tick: a pause, the operating switch off
    /// automatic, no path. A warning in progress is dropped, and the next start is
    /// judged again from the standstill, the one a start warned of and not yet
    /// moved ended included.
    pub fn stand(&mut self) {
        self.phase = Phase::Standing;
        self.back_to_unmoved();
    }

    /// Joins the standstill counted since a warned start to the one it ended,
    /// when the robot has not moved since.
    fn back_to_unmoved(&mut self) {
        if let Some(before) = self.unmoved_ms.take() {
            self.standstill_ms = before.saturating_add(self.standstill_ms);
        }
    }

    /// Whether the robot is giving the start warning.
    #[must_use]
    pub fn is_warning(&self) -> bool {
        matches!(self.phase, Phase::Warning { .. })
    }

    /// How long a warning lasts, in ms.
    #[must_use]
    pub const fn warning_ms(&self) -> u64 {
        self.config.warning_ms
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TICK: u64 = 50;

    /// Ticks it holds before it may drive, wanting to drive every tick.
    fn ticks_held(w: &mut StartWarning) -> u64 {
        let mut held = 0;
        while w.hold(TICK) {
            assert!(w.is_warning());
            w.observe(true, TICK);
            held += 1;
            assert!(held < 1_000, "never cleared");
        }
        held
    }

    #[test]
    fn the_first_start_after_power_up_is_warned_for_the_warning_time() {
        let mut w = StartWarning::new(StartWarningConfig::default());
        assert!(!w.is_warning());
        assert_eq!(ticks_held(&mut w), 2_000 / TICK);
        assert!(!w.is_warning());
        // Cleared: driving on, and waiting for the brake at zero speed, holds no more.
        for _ in 0..100 {
            assert!(!w.hold(TICK));
            w.observe(true, TICK);
        }
    }

    #[test]
    fn times_set_anew_count_from_the_next_start_and_a_warning_under_way_ends_as_it_began() {
        let mut w = StartWarning::new(StartWarningConfig::default());
        assert!(w.hold(TICK));
        w.set_config(StartWarningConfig {
            standstill_ms: 3_000,
            warning_ms: 5_000,
        });
        assert_eq!(1 + ticks_held(&mut w), 2_000 / TICK, "the one under way");
        assert!(!w.sets_off());
        w.observe(false, TICK);
        w.stand();
        for _ in 0..=3_000 / TICK {
            w.observe(true, TICK);
        }
        assert_eq!(ticks_held(&mut w), 5_000 / TICK);
    }

    /// A robot cleared to drive that stood on its path, at the end of what it was
    /// let on or held to a speed of 0, is warned as it moves on after a long
    /// standstill, once, and not while it still stands; a short stand, or the
    /// start a warning just ended, is not warned.
    #[test]
    fn a_long_stand_on_the_path_is_warned_as_the_robot_moves_on() {
        let mut w = StartWarning::new(StartWarningConfig::default());
        ticks_held(&mut w);
        assert!(!w.sets_off(), "the start the warning ended");
        w.observe(false, TICK);

        for _ in 0..5_000 / TICK {
            assert!(!w.hold(TICK));
            w.observe(true, TICK);
        }
        assert!(!w.sets_off(), "a short stand");
        w.observe(false, TICK);

        for _ in 0..=10_000 / TICK {
            assert!(!w.hold(TICK), "no warning while it stands");
            w.observe(true, TICK);
        }
        assert!(w.sets_off());
        assert!(w.is_warning());
        // The tick it set off on is the warning's first.
        assert_eq!(ticks_held(&mut w), 2_000 / TICK - 1);
        assert!(!w.sets_off(), "warned once");
    }

    /// A robot held back as it warns, or just after, with nowhere to go, stands on:
    /// the warning is dropped, the standstill is not cut short, and the start it
    /// makes later is warned again. Moving on at once after the warning is no
    /// second warning, nor is a wait for the brake after it.
    #[test]
    fn a_warning_the_robot_stands_on_through_is_given_again() {
        let mut w = StartWarning::new(StartWarningConfig::default());
        assert!(w.hold(TICK));
        w.held_back();
        assert!(!w.is_warning(), "dropped");
        assert!(!w.hold(TICK), "standing on, no warning");
        w.observe(true, TICK);
        assert!(w.sets_off(), "warned as it moves");

        ticks_held(&mut w);
        w.held_back();
        for _ in 0..20 {
            w.observe(true, TICK);
        }
        assert!(w.sets_off(), "the warning it stood through is given again");

        ticks_held(&mut w);
        assert!(!w.sets_off(), "the start warned of");
        for _ in 0..20 {
            w.observe(true, TICK);
        }
        assert!(!w.sets_off(), "a wait for the brake is a short stand");
    }

    #[test]
    fn a_stop_shorter_than_the_standstill_starts_at_once_and_a_longer_one_is_warned() {
        let mut w = StartWarning::new(StartWarningConfig::default());
        ticks_held(&mut w);
        w.observe(false, TICK);

        // Five seconds at a junction.
        w.stand();
        for _ in 0..5_000 / TICK {
            w.observe(true, TICK);
        }
        assert_eq!(ticks_held(&mut w), 0);
        w.observe(false, TICK);

        // Exactly the standstill is not longer than it; one tick more is.
        w.stand();
        for _ in 0..10_000 / TICK {
            w.observe(true, TICK);
        }
        assert_eq!(ticks_held(&mut w), 0);
        w.stand();
        w.observe(true, TICK);
        assert_eq!(ticks_held(&mut w), 2_000 / TICK);
    }

    #[test]
    fn an_interrupted_warning_starts_over() {
        let mut w = StartWarning::new(StartWarningConfig::default());
        for _ in 0..10 {
            assert!(w.hold(TICK));
            w.observe(true, TICK);
        }
        // A pause before the warning ended: the next start warns in full.
        w.stand();
        assert!(!w.is_warning());
        w.observe(true, TICK);
        assert_eq!(ticks_held(&mut w), 2_000 / TICK);
    }

    #[test]
    fn the_times_come_from_the_config_and_no_warning_time_gives_none() {
        let mut w = StartWarning::new(StartWarningConfig {
            standstill_ms: 1_000,
            warning_ms: 500,
        });
        assert_eq!(ticks_held(&mut w), 500 / TICK);

        let mut off = StartWarning::new(StartWarningConfig {
            standstill_ms: 1_000,
            warning_ms: 0,
        });
        assert_eq!(ticks_held(&mut off), 0);
    }

    #[test]
    fn a_start_warned_whatever_the_standstill_is_warned_after_a_brief_stop_and_only_once() {
        let mut w = StartWarning::new(StartWarningConfig::default());
        ticks_held(&mut w);
        w.observe(false, TICK);

        // A second's stop, then a start warned whatever it.
        w.stand();
        for _ in 0..1_000 / TICK {
            w.observe(true, TICK);
        }
        w.warn_next();
        assert_eq!(ticks_held(&mut w), 2_000 / TICK);

        // Once it has moved, the start after a brief stop is not warned again.
        w.observe(false, TICK);
        w.stand();
        w.observe(true, TICK);
        assert_eq!(ticks_held(&mut w), 0);

        let mut off = StartWarning::new(StartWarningConfig {
            standstill_ms: 1_000,
            warning_ms: 0,
        });
        ticks_held(&mut off);
        off.observe(false, TICK);
        off.stand();
        off.warn_next();
        assert_eq!(ticks_held(&mut off), 0, "a model that warns of nothing");
    }

    /// A start warned of and stood again before the wheels turn, waiting on its
    /// brake, held to a speed of 0 or paused, never ended the standstill: a brief
    /// stand after it warns the start again. Once the robot moved, a brief stand
    /// starts at once.
    #[test]
    fn a_warned_start_stood_again_before_it_moved_is_warned_again() {
        let cuts = [
            (
                "held back",
                StartWarning::held_back as fn(&mut StartWarning),
            ),
            ("stood", StartWarning::stand),
        ];
        for (how, cut) in cuts {
            for moved in [false, true] {
                let mut w = StartWarning::new(StartWarningConfig::default());
                assert_eq!(ticks_held(&mut w), 2_000 / TICK);
                assert!(!w.sets_off(), "the start warned of ({how})");
                // The brake still held: it stands a tick on the start, or moves.
                w.observe(!moved, TICK);
                cut(&mut w);
                for _ in 0..500 / TICK {
                    w.observe(true, TICK);
                }
                let warned = w.hold(TICK) || w.sets_off();
                assert_eq!(warned, !moved, "{how}, moved {moved}");
            }
        }
    }
}
