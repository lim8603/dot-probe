//! Joystick port — manual-control input contract.
//!
//! Answers the system-level question **"what is the operator commanding
//! manually?"**
//!
//! Sources: USB HID gamepads, industrial wired pendants, serial joysticks.
//!
//! Consumer: the runtime `JoystickThread` polls the driver on a dedicated
//! RT thread and republishes the latest [`JoystickState`] (subject to the
//! staleness / deadman fail-safe) for the control loop to arbitrate.
//!
//! A joystick is a [`Connectable`](crate::driver::Connectable) device:
//! the concrete driver also implements
//! [`DeviceDriver`](crate::driver::DeviceDriver) (the `read()` cycle that
//! refreshes [`latest_state`](JoystickPort::latest_state)) and
//! [`Connectable`](crate::driver::Connectable) (transport lifecycle).

use super::types::{JoystickCapability, JoystickState};
use crate::device_info::DeviceInfo;

/// Manual-control input port.
///
/// # Contract
///
/// - `latest_state()` returns the most recent input snapshot produced by
///   the driver's last successful `read()`. It is purely a getter — it
///   does not poll hardware (that is `DeviceDriver::read`).
/// - `capabilities()` declares optional features (analog axes, throttle,
///   deadman switch).
///
/// # Fail-safe expectations
///
/// Drivers SHOULD report `deadman = false` whenever the enabling switch is
/// released or its state is unknown, and SHOULD sanitize stick/trigger values
/// (see [`JoyStick::sanitized`](super::JoyStick::sanitized) /
/// [`JoyTriggers::sanitized`](super::JoyTriggers::sanitized)). The runtime
/// additionally forces [`JoystickState::NEUTRAL`] when reads go stale, so a
/// disconnected joystick can never latch a motion command.
pub trait JoystickPort: DeviceInfo {
    /// Returns the capability flags declared by this driver.
    fn capabilities(&self) -> JoystickCapability;

    /// Returns the latest manual-input snapshot.
    ///
    /// Reflects the driver's most recent `read()`. Between reads the value
    /// is unchanged; the runtime relies on
    /// [`JoystickState::seq`](super::JoystickState::seq) to detect a stall.
    fn latest_state(&self) -> JoystickState;
}
