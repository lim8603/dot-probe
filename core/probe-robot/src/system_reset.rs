//! The reset button on the system panel: how long it was held, what its release asks
//! for, and whether the robot takes a system reset.
//!
//! The button is timed on the runtime's own clock and judged when it is let go, as a
//! manual reset acts on release (ISO 13849-1): a short press is an alarm reset, a press
//! held past the long press a system reset, which ends the drive server for its agent
//! to start it again, so the start-up check runs from the beginning. While the button
//! is held past the long press, and for a moment after a refused system reset, the
//! indicators say so. See ADR-090.

use probe_device::IndicatorMode;

use crate::alarm::AlarmCode;
use crate::state::{RobotFaultState, RobotModeState, RobotRunState};

/// How long the indicators show a refused system reset, in ms.
pub const REFUSAL_SHOWN_MS: u64 = 3_000;

/// What letting the reset button go asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResetPress {
    /// Pressed for less than the long press.
    AlarmReset,
    /// Held for the long press or longer.
    SystemReset,
}

/// Why the robot refuses a system reset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemResetRefusal {
    /// It is moving: ending the process would stop it abruptly at a person's hand.
    Moving,
    /// It is in automatic, past start-up, with nothing to recover from, and may stand between the steps
    /// of an order: a person turns the key out of automatic first, which hands its
    /// work back on purpose.
    AutomaticWithNothingToRecover,
    /// No agent would start the drive server again: it would stay off.
    NoAgent,
}

impl SystemResetRefusal {
    /// The stable name logged with the refusal.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Moving => "moving",
            Self::AutomaticWithNothingToRecover => "automatic_with_nothing_to_recover",
            Self::NoAgent => "no_agent",
        }
    }
}

/// Whether the robot takes a system reset, `None` when it does.
///
/// It needs recovery when the fault axis is not clear or an alarm that refuses work is
/// raised (`blocking`): the same alarms new work is refused for, but not the robot's
/// being busy, which is no cause to recover from. A robot still starting up holds no
/// work a restart would lose, so automatic takes it too. `standing` = no motion is
/// commanded; `agent` = an agent starts the drive server again on the system-reset exit
/// code.
#[must_use]
pub fn refusal(
    mode: RobotModeState,
    run: RobotRunState,
    fault: RobotFaultState,
    blocking: Option<AlarmCode>,
    standing: bool,
    agent: bool,
) -> Option<SystemResetRefusal> {
    let needs_recovery = fault != RobotFaultState::None || blocking.is_some();
    let starting = run == RobotRunState::Initializing;
    if !standing {
        Some(SystemResetRefusal::Moving)
    } else if mode == RobotModeState::Automatic && !needs_recovery && !starting {
        Some(SystemResetRefusal::AutomaticWithNothingToRecover)
    } else if !agent {
        Some(SystemResetRefusal::NoAgent)
    } else {
        None
    }
}

/// The reset button, timed. Fed the button every control tick; no allocation.
#[derive(Debug, Clone)]
pub struct ResetButton {
    long_press_ms: u64,
    /// From when on letting the button go asks for a system reset, while it is held.
    held: Option<u64>,
    /// Until when the indicators show a refusal.
    refused_until: Option<u64>,
}

impl ResetButton {
    /// A button whose press held for `long_press_ms` or longer asks for a system reset.
    #[must_use]
    pub fn new(long_press_ms: u64) -> Self {
        Self {
            long_press_ms,
            held: None,
            refused_until: None,
        }
    }

    /// Goes by `long_press_ms` from the next press on; one under way ends by the time
    /// it began with.
    pub fn set_long_press(&mut self, long_press_ms: u64) {
        self.long_press_ms = long_press_ms;
    }

    /// Takes the button as read at `now_ms` and returns what its release asks for. A
    /// button that cannot be read forgets the press: nothing is asked for without
    /// seeing it let go.
    pub fn update(&mut self, pressed: Option<bool>, now_ms: u64) -> Option<ResetPress> {
        match (pressed, self.held) {
            (Some(true), None) => {
                self.held = Some(now_ms.saturating_add(self.long_press_ms));
                None
            }
            (Some(false), Some(long_from)) => {
                self.held = None;
                Some(if now_ms >= long_from {
                    ResetPress::SystemReset
                } else {
                    ResetPress::AlarmReset
                })
            }
            (None, _) => {
                self.held = None;
                None
            }
            (Some(_), _) => None,
        }
    }

    /// Shows a refused system reset from `now_ms`.
    pub fn refused(&mut self, now_ms: u64) {
        self.refused_until = Some(now_ms + REFUSAL_SHOWN_MS);
    }

    /// What the indicators show for the button at `now_ms`, `None` when it has nothing
    /// to show: held past the long press, so letting go now asks for a system reset, or
    /// a system reset just refused.
    #[must_use]
    pub fn indicator(&self, now_ms: u64) -> Option<IndicatorMode> {
        if self.held.is_some_and(|long_from| now_ms >= long_from) {
            Some(IndicatorMode::ResetArmed)
        } else if self.refused_until.is_some_and(|until| now_ms < until) {
            Some(IndicatorMode::ResetRefused)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alarm::codes;

    #[test]
    fn a_short_press_is_an_alarm_reset_and_a_long_one_a_system_reset_on_release() {
        let mut button = ResetButton::new(10_000);
        assert_eq!(button.update(Some(false), 0), None);
        assert_eq!(button.update(Some(true), 100), None);
        assert_eq!(button.update(Some(true), 2_000), None, "nothing while held");
        assert_eq!(
            button.update(Some(false), 2_100),
            Some(ResetPress::AlarmReset)
        );

        assert_eq!(button.update(Some(true), 5_000), None);
        assert_eq!(button.indicator(14_999), None);
        assert_eq!(button.indicator(15_000), Some(IndicatorMode::ResetArmed));
        assert_eq!(
            button.update(Some(false), 15_000),
            Some(ResetPress::SystemReset)
        );
        assert_eq!(button.indicator(15_001), None);
    }

    #[test]
    fn a_long_press_set_anew_counts_from_the_next_press() {
        let mut button = ResetButton::new(10_000);
        button.update(Some(true), 0);
        button.set_long_press(5_000);
        assert_eq!(button.indicator(6_000), None);
        assert_eq!(
            button.update(Some(false), 6_000),
            Some(ResetPress::AlarmReset),
            "the press under way ends by the time it began with"
        );
        button.update(Some(true), 7_000);
        assert_eq!(
            button.update(Some(false), 12_000),
            Some(ResetPress::SystemReset)
        );
    }

    #[test]
    fn a_press_the_panel_stops_reporting_asks_for_nothing() {
        let mut button = ResetButton::new(10_000);
        button.update(Some(true), 0);
        assert_eq!(button.update(None, 20_000), None);
        assert_eq!(
            button.update(Some(false), 20_100),
            None,
            "the press was forgotten"
        );
    }

    #[test]
    fn a_refusal_shows_for_a_moment() {
        let mut button = ResetButton::new(10_000);
        button.refused(1_000);
        assert_eq!(button.indicator(1_000), Some(IndicatorMode::ResetRefused));
        assert_eq!(button.indicator(1_000 + REFUSAL_SHOWN_MS), None);
    }

    /// Every cell of the table: automatic refuses only a robot past start-up with
    /// nothing to recover from, standing between steps or waiting in traffic alike; the
    /// other modes always take it; a moving robot or one without an agent is refused
    /// whatever its mode and run.
    #[test]
    fn a_system_reset_is_taken_as_the_table_says() {
        use RobotFaultState::{EmergencyStop, Fault, None as Clear};
        use RobotModeState::{Automatic, Maintenance, Manual, SemiAutomatic, Unknown};
        use RobotRunState::{Avoiding, Idle, Initializing, Navigating, Working};
        let danger = Some(codes::LOCALIZATION_LOST);
        for mode in [Automatic, SemiAutomatic, Manual, Maintenance, Unknown] {
            for run in [Initializing, Idle, Navigating, Avoiding, Working] {
                for (fault, blocking, recovery) in [
                    (Clear, None, false),
                    (Fault, None, true),
                    (EmergencyStop, None, true),
                    (Clear, danger, true),
                ] {
                    let expected = (mode == Automatic && !recovery && run != Initializing)
                        .then_some(SystemResetRefusal::AutomaticWithNothingToRecover);
                    assert_eq!(
                        refusal(mode, run, fault, blocking, true, true),
                        expected,
                        "{mode:?} {run:?} {fault:?} {blocking:?}"
                    );
                    assert_eq!(
                        refusal(mode, run, fault, blocking, false, true),
                        Some(SystemResetRefusal::Moving)
                    );
                }
            }
        }
        assert_eq!(
            refusal(Manual, Idle, Clear, None, true, false),
            Some(SystemResetRefusal::NoAgent)
        );
        assert_eq!(
            refusal(Automatic, Initializing, Clear, None, true, false),
            Some(SystemResetRefusal::NoAgent)
        );
    }
}
