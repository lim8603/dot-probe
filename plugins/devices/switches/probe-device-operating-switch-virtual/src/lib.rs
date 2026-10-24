//! `VirtualOperatingSwitch` — behavioural virtual [`OperatingSwitchPort`].
//!
//! Models the robot's operating switch, in the position it was built at until a
//! [`SwitchLever`] turns it: a simulation acting for the person at the robot. A
//! virtual robot with it runs the real mode handling: the software switch is refused
//! and the mode is the switch's. Its [`LinkCause`] makes it go silent or drop off.
//! See ADR-101.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use probe_device::{
    Connectable, DeviceDriver, DeviceError, DeviceInfo, OperatingSwitchPort, SensorHealth,
    SensorStatus, SwitchPosition,
};
use probe_device_link_virtual::LinkCause;

/// The lever of a [`VirtualOperatingSwitch`], turned from outside its device thread.
/// A clone turns the same switch.
#[derive(Debug, Clone)]
pub struct SwitchLever(Arc<AtomicU8>);

impl SwitchLever {
    /// Turns the switch to `position`; the next cycle reads it.
    pub fn turn(&self, position: SwitchPosition) {
        self.0.store(code(position), Ordering::Release);
    }

    fn position(&self) -> SwitchPosition {
        match self.0.load(Ordering::Acquire) {
            1 => SwitchPosition::Manual,
            2 => SwitchPosition::Maintenance,
            _ => SwitchPosition::Automatic,
        }
    }
}

const fn code(position: SwitchPosition) -> u8 {
    match position {
        SwitchPosition::Automatic => 0,
        SwitchPosition::Manual => 1,
        SwitchPosition::Maintenance => 2,
    }
}

/// Behavioural virtual operating switch.
#[derive(Debug)]
pub struct VirtualOperatingSwitch {
    id: String,
    lever: SwitchLever,
    /// The position the last cycle read; `None` before the first since it connected.
    read: Option<SwitchPosition>,
    connected: bool,
    link: LinkCause,
}

impl VirtualOperatingSwitch {
    /// A switch at `position`.
    #[must_use]
    pub fn new(id: impl Into<String>, position: SwitchPosition) -> Self {
        Self {
            id: id.into(),
            lever: SwitchLever(Arc::new(AtomicU8::new(code(position)))),
            read: None,
            connected: false,
            link: LinkCause::default(),
        }
    }

    /// The switch's lever.
    #[must_use]
    pub fn lever(&self) -> SwitchLever {
        self.lever.clone()
    }

    /// A switch whose link is `link`.
    #[must_use]
    pub fn with_link(mut self, link: LinkCause) -> Self {
        self.link = link;
        self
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
        self.link.request(&mut self.connected)?;
        self.read = Some(self.lever.position());
        Ok(())
    }

    fn write(&mut self) -> Result<(), DeviceError> {
        Ok(())
    }
}

impl Connectable for VirtualOperatingSwitch {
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
    fn reset(&mut self) -> Result<(), DeviceError> {
        self.connected = false;
        self.read = None;
        Ok(())
    }
}

impl OperatingSwitchPort for VirtualOperatingSwitch {
    fn position(&self) -> Option<SwitchPosition> {
        self.read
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

    #[test]
    fn its_lever_turns_it_from_the_next_read() {
        let mut s = VirtualOperatingSwitch::new("sw-v", SwitchPosition::Automatic);
        let lever = s.lever();
        s.connect(Duration::from_millis(1)).unwrap();
        s.read().unwrap();
        for position in [
            SwitchPosition::Manual,
            SwitchPosition::Maintenance,
            SwitchPosition::Automatic,
        ] {
            lever.turn(position);
            s.read().unwrap();
            assert_eq!(s.position(), Some(position));
        }
    }
}
