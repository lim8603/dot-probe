//! `LinkCause` — what a simulation does to a virtual device's link.
//!
//! A real device fails the robot computer in two ways that its driver tells apart: it
//! goes silent, answering no request until its reply time runs out, or its link drops
//! and every connect fails until the link is back. A virtual device holds a
//! [`LinkCause`] and passes each request and connect through it, so a cause set from
//! outside its device thread fails it exactly that way, and the runtime's own
//! retries, reconnects and alarms run as they would on a robot. The runtime never
//! learns a cause was set. See ADR-101.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

use probe_device::DeviceError;

/// How long a silent device keeps a request waiting before it times out: a field
/// device's usual reply timeout.
pub const REPLY_TIMEOUT: Duration = Duration::from_millis(100);

/// The state of a virtual device's link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkState {
    /// The device answers.
    Up,
    /// The device answers no request: each one times out after [`REPLY_TIMEOUT`].
    /// A connect still succeeds, as opening a port to a hung device does.
    Silent,
    /// The link is gone: the device drops off and every connect fails.
    Disconnected,
}

impl LinkState {
    const fn code(self) -> u8 {
        match self {
            Self::Up => 0,
            Self::Silent => 1,
            Self::Disconnected => 2,
        }
    }

    const fn from_code(code: u8) -> Self {
        match code {
            1 => Self::Silent,
            2 => Self::Disconnected,
            _ => Self::Up,
        }
    }
}

/// The cause on a virtual device's link, shared between the device and whatever sets
/// it. A clone sets the same link.
#[derive(Debug, Clone, Default)]
pub struct LinkCause(Arc<AtomicU8>);

impl LinkCause {
    /// Puts the link in `state`; [`LinkState::Up`] fixes it.
    pub fn set(&self, state: LinkState) {
        self.0.store(state.code(), Ordering::Release);
    }

    /// The state the link is in.
    #[must_use]
    pub fn state(&self) -> LinkState {
        LinkState::from_code(self.0.load(Ordering::Acquire))
    }

    /// Lets one request of the device's cycle, a read or a write, through the link.
    ///
    /// # Errors
    /// [`DeviceError::Timeout`] once [`REPLY_TIMEOUT`] has passed while the device is
    /// silent; the request blocks its device thread that long, as a real one does.
    /// [`DeviceError::NotConnected`] while the link is gone, and `connected` is cleared
    /// so the device reads disconnected until a connect succeeds again.
    pub fn request(&self, connected: &mut bool) -> Result<(), DeviceError> {
        match self.state() {
            LinkState::Up => Ok(()),
            LinkState::Silent => {
                std::thread::sleep(REPLY_TIMEOUT);
                Err(DeviceError::Timeout)
            }
            LinkState::Disconnected => {
                *connected = false;
                Err(DeviceError::NotConnected)
            }
        }
    }

    /// Lets a connect through the link.
    ///
    /// # Errors
    /// [`DeviceError::Transport`] while the link is gone.
    pub fn connect(&self) -> Result<(), DeviceError> {
        match self.state() {
            LinkState::Up | LinkState::Silent => Ok(()),
            LinkState::Disconnected => Err(DeviceError::Transport("no link to the device".into())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_up_link_lets_everything_through() {
        let link = LinkCause::default();
        let mut connected = true;
        assert_eq!(link.state(), LinkState::Up);
        assert!(link.request(&mut connected).is_ok());
        assert!(link.connect().is_ok());
        assert!(connected);
    }

    #[test]
    fn a_silent_device_times_out_each_request_and_still_connects() {
        let link = LinkCause::default();
        let setter = link.clone();
        setter.set(LinkState::Silent);
        let mut connected = true;
        let started = std::time::Instant::now();
        assert_eq!(link.request(&mut connected), Err(DeviceError::Timeout));
        assert!(
            started.elapsed() >= REPLY_TIMEOUT,
            "it waits its reply time"
        );
        assert!(connected, "silence is no disconnect");
        assert!(link.connect().is_ok());
    }

    #[test]
    fn a_lost_link_drops_the_device_until_it_is_fixed() {
        let link = LinkCause::default();
        link.set(LinkState::Disconnected);
        let mut connected = true;
        assert_eq!(link.request(&mut connected), Err(DeviceError::NotConnected));
        assert!(!connected);
        assert!(matches!(link.connect(), Err(DeviceError::Transport(_))));

        link.set(LinkState::Up);
        assert!(link.connect().is_ok());
        assert!(link.request(&mut connected).is_ok());
    }
}
