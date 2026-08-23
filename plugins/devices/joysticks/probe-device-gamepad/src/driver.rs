//! gilrs-backed [`JoystickPort`] driver.
//!
//! Owns a [`gilrs::Gilrs`] context and polls the first connected gamepad.
//! Built to be owned by the runtime `JoystickThread`: the context is created
//! inside [`connect`](Connectable::connect) (on the joystick thread) and only
//! ever used from there.

use std::sync::Mutex;
use std::time::Duration;

use gilrs::{Axis, Button, Gamepad, GamepadId, Gilrs};
use probe_device::{
    Connectable, DeviceDriver, DeviceError, DeviceInfo, JoystickCapability, JoystickPort,
    JoystickState, SensorHealth, SensorStatus,
};

use crate::mapping::{GamepadConfig, GamepadReader, build_state};

/// Adapts a live gilrs [`Gamepad`] to the testable [`GamepadReader`] trait.
struct GilrsReader<'a>(&'a Gamepad<'a>);

impl GamepadReader for GilrsReader<'_> {
    fn axis(&self, axis: Axis) -> f64 {
        f64::from(self.0.value(axis))
    }
    fn pressed(&self, button: Button) -> bool {
        self.0.is_pressed(button)
    }
    fn trigger_value(&self, button: Button) -> f64 {
        self.0
            .button_data(button)
            .map_or(0.0, |d| f64::from(d.value()))
    }
}

/// Standard-gamepad [`JoystickPort`] driver backed by gilrs.
pub struct GamepadDriver {
    id: String,
    config: GamepadConfig,
    // `gilrs::Gilrs` is `Send` but not `Sync` (it holds an mpsc receiver),
    // and `DeviceInfo: Send + Sync`. A `Mutex` restores `Sync`; since the
    // driver is used single-threaded (owned by the JoystickThread), `read`
    // takes `&mut self` and reaches the inner value via `get_mut` — no lock.
    gilrs: Option<Mutex<Gilrs>>,
    active: Option<GamepadId>,
    state: JoystickState,
    seq: u64,
}

impl GamepadDriver {
    /// Creates a new, disconnected driver with the given id and config.
    #[must_use]
    pub fn new(id: impl Into<String>, config: GamepadConfig) -> Self {
        Self {
            id: id.into(),
            config,
            gilrs: None,
            active: None,
            state: JoystickState::NEUTRAL,
            seq: 0,
        }
    }

    /// Picks the first connected gamepad as the active one (if any).
    fn select_active(gilrs: &Gilrs) -> Option<GamepadId> {
        gilrs.gamepads().next().map(|(id, _)| id)
    }
}

impl DeviceInfo for GamepadDriver {
    fn device_id(&self) -> &str {
        &self.id
    }

    fn update_rate_hz(&self) -> f64 {
        // Nominal — the JoystickThread drives the actual poll cadence.
        100.0
    }

    fn health(&self) -> SensorHealth {
        let status = if self.gilrs.is_some() && self.active.is_some() {
            SensorStatus::Ok
        } else {
            SensorStatus::Error
        };
        SensorHealth {
            status,
            last_update_ms: 0,
            error_count: 0,
        }
    }
}

impl JoystickPort for GamepadDriver {
    fn capabilities(&self) -> JoystickCapability {
        JoystickCapability::ANALOG_STICKS
            | JoystickCapability::ANALOG_TRIGGERS
            | JoystickCapability::DEADMAN
    }

    fn latest_state(&self) -> JoystickState {
        self.state
    }
}

impl DeviceDriver for GamepadDriver {
    fn read(&mut self) -> Result<(), DeviceError> {
        let gilrs = self
            .gilrs
            .as_mut()
            .ok_or(DeviceError::NotConnected)?
            .get_mut()
            .map_err(|_| {
                // A poisoned lock means a previous read panicked holding it.
                // This is a real device driver, so it reports rather than
                // panics: the supervisor decides whether a joystick that
                // cannot be read is worth stopping for (RSK-014 (3)).
                DeviceError::InvalidState("gilrs mutex poisoned by a previous panic".into())
            })?;

        // Drain pending events to advance gilrs's internal gamepad state.
        while gilrs.next_event().is_some() {}

        // Resolve (or re-resolve) the active gamepad.
        let active = match self.active {
            Some(id) if gilrs.connected_gamepad(id).is_some() => id,
            _ => Self::select_active(gilrs).ok_or(DeviceError::NotConnected)?,
        };
        self.active = Some(active);

        self.seq = self.seq.wrapping_add(1);
        let gamepad = gilrs.gamepad(active);
        let reader = GilrsReader(&gamepad);
        self.state = build_state(&reader, &self.config, self.seq);
        Ok(())
    }

    fn write(&mut self) -> Result<(), DeviceError> {
        // Input-only device (force feedback not implemented).
        Ok(())
    }
}

impl Connectable for GamepadDriver {
    fn connect(&mut self, _timeout: Duration) -> Result<(), DeviceError> {
        let gilrs = Gilrs::new().map_err(|e| DeviceError::Transport(format!("gilrs init: {e}")))?;
        self.active = Self::select_active(&gilrs);
        self.gilrs = Some(Mutex::new(gilrs));
        Ok(())
    }

    fn disconnect(&mut self, _timeout: Duration) -> Result<(), DeviceError> {
        self.gilrs = None;
        self.active = None;
        Ok(())
    }

    fn is_connected(&self) -> bool {
        self.gilrs.is_some()
    }

    fn reset(&mut self) -> Result<(), DeviceError> {
        self.gilrs = None;
        self.active = None;
        self.state = JoystickState::NEUTRAL;
        Ok(())
    }
}
