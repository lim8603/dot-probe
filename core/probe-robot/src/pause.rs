//! The safety pause: stop while a pausing alarm is raised, move on once every one has
//! stayed clear for its resume hold (ADR-079 Amendment 2).
//!
//! A pause is not a run state. The robot keeps its task and path, and the run axis keeps
//! saying what it is doing; only its speed is held at zero. Time is counted in control
//! ticks, so nothing here reads a clock.

use crate::alarm::{Pause, StopMode};

/// The pause carried from tick to tick.
#[derive(Debug, Clone, Copy, Default)]
pub struct SafetyPause {
    held: Option<Held>,
}

#[derive(Debug, Clone, Copy)]
struct Held {
    mode: StopMode,
    /// The longest resume hold any pausing alarm asked for since the pause began.
    resume_hold_ms: u32,
    /// Time every pausing alarm has stayed clear; a new one starts it again.
    clear_ms: u64,
}

/// What one tick of the pause says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PauseStep {
    /// How to stand still this tick, `None` when the robot may move.
    pub hold: Option<StopMode>,
    /// The pause began this tick.
    pub started: bool,
    /// The pause ended this tick.
    pub resumed: bool,
}

impl SafetyPause {
    /// Advances by one tick of `delta_ms`, given what the raised alarms ask for now.
    pub fn step(&mut self, ask: Option<Pause>, delta_ms: u64) -> PauseStep {
        let mut step = PauseStep::default();
        match (ask, self.held.as_mut()) {
            (Some(ask), Some(held)) => {
                held.mode = ask.mode;
                held.resume_hold_ms = held.resume_hold_ms.max(ask.resume_hold_ms);
                held.clear_ms = 0;
            }
            (Some(ask), None) => {
                self.held = Some(Held {
                    mode: ask.mode,
                    resume_hold_ms: ask.resume_hold_ms,
                    clear_ms: 0,
                });
                step.started = true;
            }
            (None, Some(held)) => {
                held.clear_ms = held.clear_ms.saturating_add(delta_ms);
                if held.clear_ms >= u64::from(held.resume_hold_ms) {
                    self.held = None;
                    step.resumed = true;
                }
            }
            (None, None) => {}
        }
        step.hold = self.held.map(|h| h.mode);
        step
    }

    /// How long the pause still lasts if every pausing alarm stays clear, ms; `None`
    /// with no pause.
    #[must_use]
    pub fn left_ms(&self) -> Option<u64> {
        self.held
            .map(|held| u64::from(held.resume_hold_ms).saturating_sub(held.clear_ms))
    }

    /// Whether the robot is held by a pause, counting the resume hold.
    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.held.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DECEL: Pause = Pause {
        mode: StopMode::Decelerate,
        resume_hold_ms: 3_000,
    };

    #[test]
    fn a_pause_holds_until_the_alarms_stay_clear_for_the_hold() {
        let mut pause = SafetyPause::default();
        let first = pause.step(Some(DECEL), 20);
        assert!(first.started);
        assert_eq!(first.hold, Some(StopMode::Decelerate));

        // Cleared: still held for 3 s of ticks.
        for _ in 0..149 {
            let step = pause.step(None, 20);
            assert_eq!(step.hold, Some(StopMode::Decelerate));
            assert!(!step.resumed);
        }
        let last = pause.step(None, 20);
        assert!(last.resumed);
        assert_eq!(last.hold, None);
        assert!(!pause.is_paused());
    }

    #[test]
    fn an_alarm_back_inside_the_hold_starts_it_again() {
        let mut pause = SafetyPause::default();
        pause.step(Some(DECEL), 20);
        for _ in 0..100 {
            pause.step(None, 20);
        }
        let again = pause.step(Some(DECEL), 20);
        assert!(!again.started, "the same pause goes on");
        for _ in 0..149 {
            assert!(!pause.step(None, 20).resumed);
        }
        assert!(pause.step(None, 20).resumed);
    }

    #[test]
    fn the_longest_hold_asked_during_the_pause_counts() {
        let mut pause = SafetyPause::default();
        pause.step(
            Some(Pause {
                mode: StopMode::Immediate,
                resume_hold_ms: 5_000,
            }),
            20,
        );
        pause.step(Some(DECEL), 20);
        for _ in 0..249 {
            assert!(!pause.step(None, 20).resumed);
        }
        assert!(pause.step(None, 20).resumed);
    }
}
