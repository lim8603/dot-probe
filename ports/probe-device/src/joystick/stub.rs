//! Test stub implementations for [`JoystickPort`].
//!
//! [`StubJoystick`] implements the full driver stack
//! ([`JoystickPort`] + [`DeviceDriver`] + [`Connectable`]) so it can drive
//! both the port-level unit tests and the runtime `JoystickThread`
//! integration tests. [`StubJoystickNone`] is a minimal always-neutral
//! stand-in.

use crate::device_info::DeviceInfo;
use crate::driver::{Connectable, DeviceDriver, DeviceError};
use crate::types::{SensorHealth, SensorStatus};

use super::port::JoystickPort;
use super::types::{JoystickCapability, JoystickState};

// ── StubJoystick ───────────────────────────────────────────

/// Test stub for [`JoystickPort`] with an injectable input state.
///
/// Implements the full [`Connectable`] driver stack so the runtime
/// `JoystickThread` can poll it. `read()` bumps the snapshot's
/// `seq` to model a fresh sample; setting [`fail_read`](Self::set_fail_read)
/// makes `read()` fail to model a stalled / unplugged device.
#[derive(Debug)]
pub struct StubJoystick {
    id: String,
    capabilities: JoystickCapability,
    rate_hz: f64,
    health: SensorHealth,
    state: JoystickState,
    connected: bool,
    fail_read: bool,
}

impl StubJoystick {
    /// Creates a new stub: disconnected, neutral input.
    #[must_use]
    pub fn new(id: impl Into<String>, capabilities: JoystickCapability) -> Self {
        Self {
            id: id.into(),
            capabilities,
            rate_hz: 100.0,
            health: SensorHealth {
                status: SensorStatus::Error,
                last_update_ms: 0,
                error_count: 0,
            },
            state: JoystickState::NEUTRAL,
            connected: false,
            fail_read: false,
        }
    }

    /// Replaces the input snapshot (preserving the running `seq`).
    ///
    /// The next `read()` increments `seq`, so callers usually set axes /
    /// buttons / deadman here and let the read cycle advance liveness.
    pub fn set_state(&mut self, state: JoystickState) {
        self.state = JoystickState {
            seq: self.state.seq,
            ..state
        };
    }

    /// Sets the deadman / enabling switch flag on the current snapshot.
    pub fn set_deadman(&mut self, engaged: bool) {
        self.state.deadman = engaged;
    }

    /// Makes the next `read()` calls fail (models an unplugged device).
    pub fn set_fail_read(&mut self, fail: bool) {
        self.fail_read = fail;
    }

    /// Overrides the health status reported by [`DeviceInfo::health`].
    pub fn set_health(&mut self, health: SensorHealth) {
        self.health = health;
    }
}

impl DeviceInfo for StubJoystick {
    fn device_id(&self) -> &str {
        &self.id
    }

    fn update_rate_hz(&self) -> f64 {
        self.rate_hz
    }

    fn health(&self) -> SensorHealth {
        self.health
    }
}

impl JoystickPort for StubJoystick {
    fn capabilities(&self) -> JoystickCapability {
        self.capabilities
    }

    fn latest_state(&self) -> JoystickState {
        self.state
    }
}

impl DeviceDriver for StubJoystick {
    fn read(&mut self) -> Result<(), DeviceError> {
        if !self.connected {
            return Err(DeviceError::NotConnected);
        }
        if self.fail_read {
            return Err(DeviceError::Transport("simulated joystick failure".into()));
        }
        self.state.seq = self.state.seq.wrapping_add(1);
        self.health.status = SensorStatus::Ok;
        Ok(())
    }

    fn write(&mut self) -> Result<(), DeviceError> {
        // Joystick is input-only — no command output to flush.
        Ok(())
    }
}

impl Connectable for StubJoystick {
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
        self.fail_read = false;
        self.state = JoystickState::NEUTRAL;
        self.health.status = SensorStatus::Error;
        Ok(())
    }
}

// ── StubJoystickNone ───────────────────────────────────────

/// Minimal stub that always reports a neutral, capability-less joystick.
///
/// Useful where a `JoystickPort` value is required but no manual input is
/// modeled. `read()` always succeeds as a no-op; the state never leaves
/// [`JoystickState::NEUTRAL`].
#[derive(Debug)]
pub struct StubJoystickNone {
    id: String,
    connected: bool,
}

impl StubJoystickNone {
    /// Creates a new always-neutral stub (disconnected until `connect`).
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            connected: false,
        }
    }
}

impl DeviceInfo for StubJoystickNone {
    fn device_id(&self) -> &str {
        &self.id
    }

    fn update_rate_hz(&self) -> f64 {
        0.0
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

impl JoystickPort for StubJoystickNone {
    fn capabilities(&self) -> JoystickCapability {
        JoystickCapability::empty()
    }

    fn latest_state(&self) -> JoystickState {
        JoystickState::NEUTRAL
    }
}

impl DeviceDriver for StubJoystickNone {
    fn read(&mut self) -> Result<(), DeviceError> {
        if !self.connected {
            return Err(DeviceError::NotConnected);
        }
        Ok(())
    }

    fn write(&mut self) -> Result<(), DeviceError> {
        Ok(())
    }
}

impl Connectable for StubJoystickNone {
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
        Ok(())
    }
}
