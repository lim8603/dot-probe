//! Layer 1 behavioral port: System panel.
//!
//! Answers **"is the reset button held?"** — the button on the robot's system panel a
//! person uses to reset after a stop, beside the operating mode key (read by
//! [`OperatingSwitchPort`](crate::OperatingSwitchPort)) and the power key, which cuts
//! power in hardware and is no input to software. The driver reports only whether the
//! button is held; the runtime times the press on its own clock and decides on release
//! what it asks for (ISO 13849-1: a manual reset acts when the actuator is released).
//! See ADR-090.

use crate::device_info::DeviceInfo;
use crate::types::{SensorHealth, SensorStatus};

/// Layer 1 behavioral port for the system panel.
///
/// # Contract
///
/// `reset_pressed()` is the reset button as read on the last cycle, `None` before the
/// first read.
pub trait SystemPanelPort: DeviceInfo {
    fn reset_pressed(&self) -> Option<bool>;
}

/// Test stub for [`SystemPanelPort`]: the button is set by the test.
#[derive(Debug)]
pub struct StubSystemPanel {
    id: String,
    pressed: Option<bool>,
}

impl StubSystemPanel {
    /// A panel whose reset button reads `pressed`.
    #[must_use]
    pub fn new(id: impl Into<String>, pressed: Option<bool>) -> Self {
        Self {
            id: id.into(),
            pressed,
        }
    }

    /// Presses or releases the reset button.
    pub fn set_pressed(&mut self, pressed: Option<bool>) {
        self.pressed = pressed;
    }
}

impl DeviceInfo for StubSystemPanel {
    fn device_id(&self) -> &str {
        &self.id
    }

    fn update_rate_hz(&self) -> f64 {
        20.0
    }

    fn health(&self) -> SensorHealth {
        SensorHealth {
            status: SensorStatus::Ok,
            last_update_ms: 0,
            error_count: 0,
        }
    }
}

impl SystemPanelPort for StubSystemPanel {
    fn reset_pressed(&self) -> Option<bool> {
        self.pressed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stub_reads_what_the_test_sets() {
        let mut panel = StubSystemPanel::new("panel", None);
        assert_eq!(panel.reset_pressed(), None);
        panel.set_pressed(Some(true));
        assert_eq!(panel.reset_pressed(), Some(true));
        let info: &dyn DeviceInfo = &panel;
        assert_eq!(info.device_id(), "panel");
    }
}
