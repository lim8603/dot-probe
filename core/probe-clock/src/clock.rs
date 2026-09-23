use crate::error::ClockError;
use crate::types::DeterminismLevel;

/// Deterministic simulation clock.
///
/// Drives `sim_time` via explicit ticks. Supports pause, resume, step,
/// and rate control. All events and state must reference `sim_time`,
/// never wall time; Level 0 runs depend on it. The clock carries the
/// [`DeterminismLevel`] but does not enforce it.
#[derive(Debug, Clone)]
pub struct SimClock {
    /// Current simulation time in milliseconds.
    sim_time_ms: u64,
    /// Milliseconds per tick (default: 100 ms = 10 Hz).
    tick_interval_ms: u64,
    /// Playback rate multiplier (1.0 = real-time).
    ///
    /// Advisory value for the external runtime loop driver. `tick()` and
    /// `advance()` always progress by exact discrete amounts — `rate` does
    /// not scale them. The runtime uses this to adjust how frequently it
    /// calls `tick()`.
    rate: f64,
    paused: bool,
    determinism: DeterminismLevel,
}

impl SimClock {
    /// Create a new clock starting at time 0.
    ///
    /// # Panics
    ///
    /// Debug-asserts that `tick_interval_ms > 0`.
    #[must_use]
    pub fn new(determinism: DeterminismLevel, tick_interval_ms: u64) -> Self {
        debug_assert!(tick_interval_ms > 0, "tick_interval_ms must be > 0");
        Self {
            sim_time_ms: 0,
            tick_interval_ms,
            rate: 1.0,
            paused: false,
            determinism,
        }
    }

    /// Create with default 100 ms tick interval.
    #[must_use]
    pub fn with_defaults(determinism: DeterminismLevel) -> Self {
        Self::new(determinism, 100)
    }

    /// Current simulation time in milliseconds.
    #[must_use]
    pub fn sim_time_ms(&self) -> u64 {
        self.sim_time_ms
    }

    /// Current tick interval.
    #[must_use]
    pub fn tick_interval_ms(&self) -> u64 {
        self.tick_interval_ms
    }

    /// Current playback rate.
    #[must_use]
    pub fn rate(&self) -> f64 {
        self.rate
    }

    /// Whether the clock is paused.
    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.paused
    }

    /// Determinism level.
    #[must_use]
    pub fn determinism(&self) -> DeterminismLevel {
        self.determinism
    }

    /// Advance the clock by one tick.
    ///
    /// # Errors
    ///
    /// Returns `ClockError::Paused` if the clock is paused.
    pub fn tick(&mut self) -> Result<u64, ClockError> {
        if self.paused {
            return Err(ClockError::Paused);
        }
        self.sim_time_ms = self
            .sim_time_ms
            .checked_add(self.tick_interval_ms)
            .ok_or(ClockError::Overflow)?;
        Ok(self.sim_time_ms)
    }

    /// Advance the clock by exactly one tick, even when paused (single-step).
    ///
    /// Uses saturating arithmetic — will not wrap on overflow.
    pub fn step(&mut self) -> u64 {
        self.sim_time_ms = self.sim_time_ms.saturating_add(self.tick_interval_ms);
        self.sim_time_ms
    }

    /// Advance the clock by a specific number of milliseconds.
    ///
    /// # Errors
    ///
    /// Returns `ClockError::Paused` if the clock is paused.
    /// Returns `ClockError::Overflow` if the resulting time would overflow `u64`.
    pub fn advance(&mut self, delta_ms: u64) -> Result<u64, ClockError> {
        if self.paused {
            return Err(ClockError::Paused);
        }
        self.sim_time_ms = self
            .sim_time_ms
            .checked_add(delta_ms)
            .ok_or(ClockError::Overflow)?;
        Ok(self.sim_time_ms)
    }

    /// Pause the clock.
    ///
    /// # Errors
    ///
    /// Returns `ClockError::Paused` if already paused.
    pub fn pause(&mut self) -> Result<(), ClockError> {
        if self.paused {
            return Err(ClockError::Paused);
        }
        self.paused = true;
        Ok(())
    }

    /// Resume the clock.
    ///
    /// # Errors
    ///
    /// Returns `ClockError::AlreadyRunning` if not paused.
    pub fn resume(&mut self) -> Result<(), ClockError> {
        if !self.paused {
            return Err(ClockError::AlreadyRunning);
        }
        self.paused = false;
        Ok(())
    }

    /// Set the playback rate multiplier (e.g. 2.0 = double speed).
    ///
    /// Advisory for the runtime loop — does not affect `tick()` or `advance()`
    /// increments.
    ///
    /// # Errors
    ///
    /// Returns `ClockError::InvalidRate` if rate is not finite or <= 0.
    pub fn set_rate(&mut self, rate: f64) -> Result<(), ClockError> {
        if !rate.is_finite() || rate <= 0.0 {
            return Err(ClockError::InvalidRate(rate));
        }
        self.rate = rate;
        Ok(())
    }

    /// Set the tick interval.
    ///
    /// # Errors
    ///
    /// Returns `ClockError::InvalidTickInterval` if `ms` is 0.
    pub fn set_tick_interval(&mut self, ms: u64) -> Result<(), ClockError> {
        if ms == 0 {
            return Err(ClockError::InvalidTickInterval(ms));
        }
        self.tick_interval_ms = ms;
        Ok(())
    }

    /// Reset the clock to time 0.
    ///
    /// Preserves `tick_interval_ms` and `determinism` (construction-time config).
    /// Resets `sim_time_ms`, `paused`, and `rate` to initial values.
    pub fn reset(&mut self) {
        self.sim_time_ms = 0;
        self.paused = false;
        self.rate = 1.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tick_advances_time() {
        let mut clock = SimClock::with_defaults(DeterminismLevel::FullyDeterministic);
        assert_eq!(clock.sim_time_ms(), 0);

        clock.tick().unwrap();
        assert_eq!(clock.sim_time_ms(), 100);

        clock.tick().unwrap();
        assert_eq!(clock.sim_time_ms(), 200);
    }

    #[test]
    fn tick_fails_when_paused() {
        let mut clock = SimClock::with_defaults(DeterminismLevel::FullyDeterministic);
        clock.pause().unwrap();
        assert!(clock.tick().is_err());
    }

    #[test]
    fn step_works_when_paused() {
        let mut clock = SimClock::with_defaults(DeterminismLevel::FullyDeterministic);
        clock.pause().unwrap();
        let t = clock.step();
        assert_eq!(t, 100);
    }

    #[test]
    fn advance_by_delta() {
        let mut clock = SimClock::new(DeterminismLevel::SemiDeterministic, 50);
        clock.advance(250).unwrap();
        assert_eq!(clock.sim_time_ms(), 250);
    }

    #[test]
    fn pause_resume_cycle() {
        let mut clock = SimClock::with_defaults(DeterminismLevel::FullyDeterministic);
        clock.pause().unwrap();
        assert!(clock.is_paused());

        clock.resume().unwrap();
        assert!(!clock.is_paused());

        // Double pause → error.
        clock.pause().unwrap();
        assert!(clock.pause().is_err());

        // Double resume → error.
        clock.resume().unwrap();
        assert!(clock.resume().is_err());
    }

    #[test]
    fn rate_control() {
        let mut clock = SimClock::with_defaults(DeterminismLevel::FullyDeterministic);
        clock.set_rate(2.0).unwrap();
        assert!((clock.rate() - 2.0).abs() < f64::EPSILON);

        // Invalid rates.
        assert!(clock.set_rate(0.0).is_err());
        assert!(clock.set_rate(-1.0).is_err());
        assert!(matches!(clock.set_rate(f64::NAN), Err(ClockError::InvalidRate(r)) if r.is_nan()));
        assert!(clock.set_rate(f64::INFINITY).is_err());
        assert!(clock.set_rate(f64::NEG_INFINITY).is_err());
    }

    #[test]
    fn reset() {
        let mut clock = SimClock::with_defaults(DeterminismLevel::FullyDeterministic);
        clock.tick().unwrap();
        clock.tick().unwrap();
        clock.set_rate(3.0).unwrap();
        clock.reset();

        assert_eq!(clock.sim_time_ms(), 0);
        assert!(!clock.is_paused());
        assert!((clock.rate() - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn advance_zero_is_noop() {
        let mut clock = SimClock::with_defaults(DeterminismLevel::FullyDeterministic);
        clock.tick().unwrap();
        let before = clock.sim_time_ms();
        clock.advance(0).unwrap();
        assert_eq!(clock.sim_time_ms(), before);
    }

    #[test]
    fn advance_fails_when_paused() {
        let mut clock = SimClock::with_defaults(DeterminismLevel::FullyDeterministic);
        clock.pause().unwrap();
        assert!(clock.advance(100).is_err());
    }

    #[test]
    fn step_then_tick_consistency() {
        let mut clock = SimClock::new(DeterminismLevel::FullyDeterministic, 50);
        clock.pause().unwrap();
        let t1 = clock.step();
        assert_eq!(t1, 50);
        clock.resume().unwrap();
        let t2 = clock.tick().unwrap();
        assert_eq!(t2, 100);
    }

    #[test]
    fn multiple_steps() {
        let mut clock = SimClock::new(DeterminismLevel::FullyDeterministic, 10);
        clock.pause().unwrap();
        clock.step();
        clock.step();
        clock.step();
        assert_eq!(clock.sim_time_ms(), 30);
    }

    #[test]
    fn determinism_level_getter() {
        let clock = SimClock::with_defaults(DeterminismLevel::SemiDeterministic);
        assert_eq!(clock.determinism(), DeterminismLevel::SemiDeterministic);
    }

    #[test]
    fn set_tick_interval() {
        let mut clock = SimClock::with_defaults(DeterminismLevel::FullyDeterministic);
        assert_eq!(clock.tick_interval_ms(), 100);
        clock.set_tick_interval(50).unwrap();
        assert_eq!(clock.tick_interval_ms(), 50);
        clock.tick().unwrap();
        assert_eq!(clock.sim_time_ms(), 50);

        // Zero interval is invalid.
        assert_eq!(
            clock.set_tick_interval(0),
            Err(ClockError::InvalidTickInterval(0))
        );
    }

    #[test]
    fn tick_returns_new_time() {
        let mut clock = SimClock::new(DeterminismLevel::FullyDeterministic, 100);
        let t = clock.tick().unwrap();
        assert_eq!(t, 100);
        assert_eq!(t, clock.sim_time_ms());
    }

    #[test]
    fn advance_returns_new_time() {
        let mut clock = SimClock::with_defaults(DeterminismLevel::FullyDeterministic);
        let t = clock.advance(250).unwrap();
        assert_eq!(t, 250);
        assert_eq!(t, clock.sim_time_ms());
    }

    #[test]
    fn custom_tick_interval() {
        let mut clock = SimClock::new(DeterminismLevel::FullyDeterministic, 50);
        clock.tick().unwrap();
        assert_eq!(clock.sim_time_ms(), 50);
    }
}
