//! `VirtualSystemPanel` — behavioural virtual [`SystemPanelPort`].
//!
//! Models the robot's system panel with a reset button that a [`PanelButton`] presses
//! and releases from outside the device thread: a test, or a simulation acting for the
//! person at the robot. A virtual robot with it runs the real reset handling, timed by
//! the runtime.
//!
//! Its [`LinkCause`] makes it go silent or drop off. See ADR-101.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use probe_device::{
    Connectable, DeviceDriver, DeviceError, DeviceInfo, SensorHealth, SensorStatus, SystemPanelPort,
};
use probe_device_link_virtual::LinkCause;

/// The reset button of a [`VirtualSystemPanel`], held outside its device thread.
///
/// One press holds it at a time: a press while another holds it is refused, so two
/// hands never let go of each other's press and turn a long press short. A press
/// lets the button go as it ends, one given up on the way too.
#[derive(Debug, Clone, Default)]
pub struct PanelButton(Arc<AtomicBool>);

impl PanelButton {
    /// Holds the button down until the returned press ends; `None` while another
    /// press holds it.
    #[must_use]
    pub fn press(&self) -> Option<Press> {
        self.0
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| Press(Arc::clone(&self.0)))
    }
}

/// A press of a [`PanelButton`]: the button is let go as it is dropped.
#[derive(Debug)]
pub struct Press(Arc<AtomicBool>);

impl Drop for Press {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Behavioural virtual system panel.
#[derive(Debug)]
pub struct VirtualSystemPanel {
    id: String,
    button: PanelButton,
    /// The button as the last cycle read it; `None` before the first read.
    read: Option<bool>,
    connected: bool,
    link: LinkCause,
}

impl VirtualSystemPanel {
    /// A panel whose reset button is `button`.
    #[must_use]
    pub fn new(id: impl Into<String>, button: PanelButton) -> Self {
        Self {
            id: id.into(),
            button,
            read: None,
            connected: false,
            link: LinkCause::default(),
        }
    }

    /// The panel with its link `link`.
    #[must_use]
    pub fn with_link(mut self, link: LinkCause) -> Self {
        self.link = link;
        self
    }
}

impl DeviceInfo for VirtualSystemPanel {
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

impl DeviceDriver for VirtualSystemPanel {
    fn read(&mut self) -> Result<(), DeviceError> {
        if !self.connected {
            return Err(DeviceError::NotConnected);
        }
        self.link.request(&mut self.connected)?;
        self.read = Some(self.button.0.load(Ordering::Acquire));
        Ok(())
    }

    fn write(&mut self) -> Result<(), DeviceError> {
        Ok(())
    }
}

impl Connectable for VirtualSystemPanel {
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

impl SystemPanelPort for VirtualSystemPanel {
    fn reset_pressed(&self) -> Option<bool> {
        self.read
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn the_button_reads_as_the_last_cycle_saw_it() {
        let button = PanelButton::default();
        let mut panel = VirtualSystemPanel::new("panel-v", button.clone());
        panel.connect(Duration::from_millis(1)).unwrap();
        assert_eq!(panel.reset_pressed(), None, "nothing read yet");
        panel.read().unwrap();
        assert_eq!(panel.reset_pressed(), Some(false));
        let press = button.press().expect("the first press holds it");
        assert_eq!(panel.reset_pressed(), Some(false), "until the next read");
        panel.read().unwrap();
        assert_eq!(panel.reset_pressed(), Some(true));
        drop(press);
        panel.read().unwrap();
        assert_eq!(panel.reset_pressed(), Some(false));
    }

    #[test]
    fn one_press_holds_the_button_at_a_time() {
        let button = PanelButton::default();
        let first = button.press().expect("free");
        assert!(
            button.clone().press().is_none(),
            "another hand finds it held"
        );
        drop(first);
        assert!(button.press().is_some(), "let go, it takes a press again");
    }

    #[test]
    fn a_reset_panel_is_read_again() {
        let mut panel = VirtualSystemPanel::new("panel-v", PanelButton::default());
        panel.connect(Duration::from_millis(1)).unwrap();
        panel.read().unwrap();
        panel.reset().unwrap();
        assert_eq!(panel.reset_pressed(), None);
        assert_eq!(panel.read().unwrap_err(), DeviceError::NotConnected);
    }
}
