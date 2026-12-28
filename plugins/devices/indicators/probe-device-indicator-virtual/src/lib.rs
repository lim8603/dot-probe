//! `VirtualIndicator` — behavioural virtual [`IndicatorPort`].
//!
//! Models a tower lamp with a buzzer that shows the mode each write sends, from the
//! first write on; until then it is off. A virtual robot with it runs the real
//! indicator handling, the start warning included, and a silent one stops the robot
//! like real indicators would. See ADR-079.
//!
//! Its [`LinkCause`] makes it go silent or drop off. See ADR-101.

use probe_device::{
    Connectable, DeviceDriver, DeviceError, DeviceInfo, IndicatorCapability, IndicatorMode,
    IndicatorPort, SensorHealth, SensorStatus,
};
use probe_device_link_virtual::LinkCause;

/// Behavioural virtual indicators.
#[derive(Debug)]
pub struct VirtualIndicator {
    id: String,
    /// The mode sent, shown on the next write.
    staged: IndicatorMode,
    shown: IndicatorMode,
    connected: bool,
    link: LinkCause,
}

impl VirtualIndicator {
    /// Indicators that are off until the first write.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            staged: IndicatorMode::Off,
            shown: IndicatorMode::Off,
            connected: false,
            link: LinkCause::default(),
        }
    }

    /// The indicator with its link `link`.
    #[must_use]
    pub fn with_link(mut self, link: LinkCause) -> Self {
        self.link = link;
        self
    }
}

impl DeviceInfo for VirtualIndicator {
    fn device_id(&self) -> &str {
        &self.id
    }
    fn update_rate_hz(&self) -> f64 {
        20.0
    }
    fn health(&self) -> SensorHealth {
        SensorHealth {
            status: if self.connected {
                SensorStatus::Ok
            } else {
                SensorStatus::Error
            },
            last_update_ms: 0,
            error_count: 0,
        }
    }
}

impl DeviceDriver for VirtualIndicator {
    fn read(&mut self) -> Result<(), DeviceError> {
        if !self.connected {
            return Err(DeviceError::NotConnected);
        }
        self.link.request(&mut self.connected)?;
        Ok(())
    }

    fn write(&mut self) -> Result<(), DeviceError> {
        if !self.connected {
            return Err(DeviceError::NotConnected);
        }
        self.link.request(&mut self.connected)?;
        self.shown = self.staged;
        Ok(())
    }
}

impl Connectable for VirtualIndicator {
    fn connect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
        self.link.connect()?;
        self.connected = true;
        Ok(())
    }
    fn disconnect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
        self.connected = false;
        Ok(())
    }
    fn is_connected(&self) -> bool {
        self.connected
    }
    /// A restarted controller comes back dark.
    fn reset(&mut self) -> Result<(), DeviceError> {
        self.connected = false;
        self.shown = IndicatorMode::Off;
        Ok(())
    }
}

impl IndicatorPort for VirtualIndicator {
    fn capabilities(&self) -> IndicatorCapability {
        IndicatorCapability::LAMP | IndicatorCapability::BUZZER
    }
    fn set_mode(&mut self, mode: IndicatorMode) {
        self.staged = mode;
    }
    fn current_mode(&self) -> IndicatorMode {
        self.shown
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_mode_is_shown_from_the_next_write() {
        let mut lamp = VirtualIndicator::new("lamp");
        lamp.connect(Duration::ZERO).unwrap();
        assert_eq!(lamp.current_mode(), IndicatorMode::Off);
        lamp.read().unwrap();
        lamp.set_mode(IndicatorMode::StartWarning);
        assert_eq!(
            lamp.current_mode(),
            IndicatorMode::Off,
            "not before the write"
        );
        lamp.write().unwrap();
        assert_eq!(lamp.current_mode(), IndicatorMode::StartWarning);
    }

    #[test]
    fn a_disconnected_lamp_fails_its_cycle_and_a_reset_one_is_dark() {
        let mut lamp = VirtualIndicator::new("lamp");
        assert_eq!(lamp.read().unwrap_err(), DeviceError::NotConnected);
        lamp.connect(Duration::ZERO).unwrap();
        lamp.set_mode(IndicatorMode::Active);
        lamp.write().unwrap();
        lamp.reset().unwrap();
        assert_eq!(lamp.current_mode(), IndicatorMode::Off);
        assert_eq!(lamp.write().unwrap_err(), DeviceError::NotConnected);
    }
}
