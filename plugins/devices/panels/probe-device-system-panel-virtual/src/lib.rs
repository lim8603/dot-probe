//! `VirtualSystemPanel` — behavioural virtual [`SystemPanelPort`].
//!
//! Models the robot's system panel with a reset button that a [`PanelButton`] presses
//! and releases from outside the device thread: a test, or a simulation acting for the
//! person at the robot. A virtual robot with it runs the real reset handling, timed by
//! the runtime.
//!
//! Its [`LinkCause`] makes it go silent or drop off. See ADR-101.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use probe_device::{
    Connectable, DeviceDriver, DeviceError, DeviceInfo, SensorHealth, SensorStatus, SystemPanelPort,
};
use probe_device_link_virtual::LinkCause;

/// The button up, its last release read.
const UP: u8 = 0;
/// The button held by a press.
const HELD: u8 = 1;
/// The button let go, its release not read yet.
const LET_GO: u8 = 2;

/// The reset button of a [`VirtualSystemPanel`], held outside its device thread.
///
/// One press holds it at a time: a press while another holds it is refused, so two
/// hands never let go of each other's press and turn a long press short. A press
/// lets the button go as it ends, one given up on the way too.
///
/// The panel reads the button only once a cycle, so a release and the next press
/// between two reads would never be seen apart: the runtime would time the two as
/// one press, from the first going down to the second let go, and two short presses
/// could ask for a system reset. A press is refused, then, until the panel has read
/// the last one let go.
#[derive(Debug, Clone, Default)]
pub struct PanelButton(Arc<AtomicU8>);

impl PanelButton {
    /// Holds the button down until the returned press ends; `None` while another
    /// press holds it or the panel has yet to read the last one let go.
    #[must_use]
    pub fn press(&self) -> Option<Press> {
        self.0
            .compare_exchange(UP, HELD, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| Press(Arc::clone(&self.0)))
    }

    /// Whether the last press was let go and the panel has yet to read it so.
    #[must_use]
    pub fn release_unread(&self) -> bool {
        self.0.load(Ordering::Acquire) == LET_GO
    }

    /// The button as a panel cycle reads it, held or not, taking a release not yet
    /// read as read. A cycle that fails takes it too: the runtime forgets a press
    /// over a lost panel, release and all.
    fn take(&self) -> bool {
        let state = self.0.load(Ordering::Acquire);
        if state == LET_GO {
            let _ = self
                .0
                .compare_exchange(LET_GO, UP, Ordering::AcqRel, Ordering::Acquire);
        }
        state == HELD
    }
}

/// A press of a [`PanelButton`]: the button is let go as it is dropped.
#[derive(Debug)]
pub struct Press(Arc<AtomicU8>);

impl Drop for Press {
    fn drop(&mut self) {
        self.0.store(LET_GO, Ordering::Release);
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
        let held = self.button.take();
        if !self.connected {
            return Err(DeviceError::NotConnected);
        }
        self.link.request(&mut self.connected)?;
        self.read = Some(held);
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
        let mut panel = VirtualSystemPanel::new("panel-v", button.clone());
        panel.connect(Duration::from_millis(1)).unwrap();
        let first = button.press().expect("free");
        assert!(
            button.clone().press().is_none(),
            "another hand finds it held"
        );
        drop(first);
        panel.read().unwrap();
        assert!(
            button.press().is_some(),
            "let go and read so, it takes a press again"
        );
    }

    #[test]
    fn a_press_waits_for_the_last_ones_release_to_be_read() {
        let button = PanelButton::default();
        let mut panel = VirtualSystemPanel::new("panel-v", button.clone());
        panel.connect(Duration::from_millis(1)).unwrap();
        let first = button.press().expect("free");
        panel.read().unwrap();
        drop(first);
        assert!(
            button.press().is_none(),
            "unread, the release would join the two presses into one"
        );
        panel.read().unwrap();
        assert_eq!(panel.reset_pressed(), Some(false), "the release is read");
        assert!(button.press().is_some(), "read, it takes a press again");
    }

    #[test]
    fn a_release_a_failed_read_met_is_taken_with_it() {
        let button = PanelButton::default();
        let mut panel = VirtualSystemPanel::new("panel-v", button.clone());
        drop(button.press().expect("free"));
        assert_eq!(panel.read().unwrap_err(), DeviceError::NotConnected);
        assert!(
            button.press().is_some(),
            "a lost panel forgets the press, release and all"
        );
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
