//! Layer 1 behavioral port: Operating switch.
//!
//! Answers **"which operating mode has a person selected?"** — the selector or key
//! switch on the robot with the modes of ISO 3691-4: automatic, manual, maintenance.
//! Software only reads it; nothing in software turns it. A joystick is accepted only
//! while it is on manual, and turning a moving robot to manual halts it for a while.

use crate::device_info::DeviceInfo;
use crate::types::{SensorHealth, SensorStatus};

/// A position of the operating switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SwitchPosition {
    Automatic,
    Manual,
    Maintenance,
}

/// Layer 1 behavioral port for the operating switch.
///
/// # Contract
///
/// `position()` is the position read on the last cycle, `None` before the first read or
/// when the contacts give no position or more than one: a switch caught between two
/// positions selects neither.
pub trait OperatingSwitchPort: DeviceInfo {
    fn position(&self) -> Option<SwitchPosition>;
}

/// Test stub for [`OperatingSwitchPort`]: the position is set by the test.
#[derive(Debug)]
pub struct StubOperatingSwitch {
    id: String,
    position: Option<SwitchPosition>,
}

impl StubOperatingSwitch {
    /// A switch reading `position`.
    #[must_use]
    pub fn new(id: impl Into<String>, position: Option<SwitchPosition>) -> Self {
        Self {
            id: id.into(),
            position,
        }
    }

    /// Turns the switch.
    pub fn set_position(&mut self, position: Option<SwitchPosition>) {
        self.position = position;
    }
}

impl DeviceInfo for StubOperatingSwitch {
    fn device_id(&self) -> &str {
        &self.id
    }

    fn update_rate_hz(&self) -> f64 {
        10.0
    }

    fn health(&self) -> SensorHealth {
        SensorHealth {
            status: SensorStatus::Ok,
            last_update_ms: 0,
            error_count: 0,
        }
    }
}

impl OperatingSwitchPort for StubOperatingSwitch {
    fn position(&self) -> Option<SwitchPosition> {
        self.position
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stub_reads_what_it_was_turned_to() {
        let mut switch = StubOperatingSwitch::new("mode", None);
        assert_eq!(switch.position(), None);
        switch.set_position(Some(SwitchPosition::Manual));
        assert_eq!(switch.position(), Some(SwitchPosition::Manual));
    }
}
