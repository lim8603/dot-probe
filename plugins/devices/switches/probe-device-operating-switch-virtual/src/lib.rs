//! `VirtualOperatingSwitch` — behavioural virtual [`OperatingSwitchPort`].
//!
//! Models the robot's operating switch held in one position for the life of the
//! process. A virtual robot with it runs the real mode handling: the software
//! switch is refused and the mode is the switch's.

use probe_device::{
    Connectable, DeviceDriver, DeviceError, DeviceInfo, OperatingSwitchPort, SensorHealth,
    SensorStatus, SwitchPosition,
};

/// Behavioural virtual operating switch.
#[derive(Debug)]
pub struct VirtualOperatingSwitch {
    id: String,
    position: SwitchPosition,
    /// Whether a cycle has read the switch since it connected.
    read: bool,
    connected: bool,
}

impl VirtualOperatingSwitch {
    /// A switch held at `position`.
    #[must_use]
    pub fn new(id: impl Into<String>, position: SwitchPosition) -> Self {
        Self {
            id: id.into(),
            position,
            read: false,
            connected: false,
        }
    }
}

impl DeviceInfo for VirtualOperatingSwitch {
    fn device_id(&self) -> &str {
        &self.id
    }
    fn update_rate_hz(&self) -> f64 {
        10.0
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

impl DeviceDriver for VirtualOperatingSwitch {
    fn read(&mut self) -> Result<(), DeviceError> {
        if !self.connected {
            return Err(DeviceError::NotConnected);
        }
        self.read = true;
        Ok(())
    }

    fn write(&mut self) -> Result<(), DeviceError> {
        Ok(())
    }
}

impl Connectable for VirtualOperatingSwitch {
    fn connect(&mut self, _timeout: std::time::Duration) -> Result<(), DeviceError> {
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
    fn reset(&mut self) -> Result<(), DeviceError> {
        self.connected = false;
        self.read = false;
        Ok(())
    }
}

impl OperatingSwitchPort for VirtualOperatingSwitch {
    fn position(&self) -> Option<SwitchPosition> {
        self.read.then_some(self.position)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn the_position_is_known_from_the_first_read() {
        let mut s = VirtualOperatingSwitch::new("sw-v", SwitchPosition::Manual);
        s.connect(Duration::from_millis(1)).unwrap();
        assert_eq!(s.position(), None, "nothing read yet");
        s.read().unwrap();
        assert_eq!(s.position(), Some(SwitchPosition::Manual));
    }

    #[test]
    fn a_reset_switch_is_read_again() {
        let mut s = VirtualOperatingSwitch::new("sw-v", SwitchPosition::Automatic);
        s.connect(Duration::from_millis(1)).unwrap();
        s.read().unwrap();
        s.reset().unwrap();
        assert_eq!(s.position(), None);
        assert_eq!(s.read().unwrap_err(), DeviceError::NotConnected);
    }
}
