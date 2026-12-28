//! Standard gamepad (Xbox / `PlayStation` / …) `JoystickPort` driver.
//!
//! The universal driver layer of ADR-018. It uses
//! [`gilrs`](https://docs.rs/gilrs) to normalize any vendor's pad onto the
//! standard SDL layout, then maps that onto the raw
//! [`probe_device::JoystickState`] (sticks / triggers / standard buttons /
//! deadman). It carries **no** vehicle or attachment semantics — that is the
//! per-model `TeleopBinding` layer in `probe-runtime`.
//!
//! ```no_run
//! use probe_device_gamepad::{GamepadDriver, GamepadConfig};
//! use probe_device::Connectable;
//!
//! let mut driver = GamepadDriver::new("gamepad-main", GamepadConfig::default());
//! driver.connect(std::time::Duration::from_millis(200)).unwrap();
//! // ... hand to RobotProcess::attach_joystick, which polls it at 10 ms.
//! ```
//!
//! The deadman / enabling switch maps from configurable hold buttons
//! ([`GamepadConfig::enable_buttons`], default both bumpers). When all are
//! released the runtime joystick thread neutralizes the command.

mod driver;
mod mapping;

pub use driver::GamepadDriver;
pub use mapping::{GamepadConfig, GamepadReader, apply_deadzone, build_state, map_button};

#[cfg(test)]
mod tests {
    use super::*;
    use probe_device::{Connectable, JoystickPort, JoystickState};

    #[test]
    fn driver_is_send_for_joystick_thread() {
        // The runtime JoystickThread requires `JoystickPort + Connectable + Send`.
        const fn assert_send<T: Send>() {}
        let _ = assert_send::<GamepadDriver>;
    }

    #[test]
    fn disconnected_driver_reports_neutral_and_errors_on_read() {
        use probe_device::DeviceDriver;
        let mut driver = GamepadDriver::new("gp-1", GamepadConfig::default());
        assert!(!driver.is_connected());
        assert_eq!(driver.latest_state(), JoystickState::NEUTRAL);
        assert!(driver.read().is_err());
    }
}
