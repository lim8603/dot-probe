//! Device driver traits for the read → write update cycle.
//!
//! # Architecture
//!
//! ```text
//! Consumer  ←  Port trait (latest_telemetry / set_desired_state)
//!                   ↕
//! Driver    ←  DeviceDriver (read / write cycle)     ← this module
//!                   ↕
//! Transport ←  Connectable (connect / disconnect)    ← this module
//! ```
//!
//! A concrete driver (e.g., `SickScannerDriver`) implements:
//! - A Port trait (`ScannerPort`) — consumer-facing read/write interface
//! - [`DeviceDriver`] — periodic `read()` / `write()` cycle
//! - [`Connectable`] — transport lifecycle (if self-managed connection)
//!
//! The runtime (`DeviceTask` in `probe-runtime`) owns the driver and calls
//! `read()` / `write()` each cycle. Cross-thread data delivery uses the
//! runtime's shared device state, not direct Port trait calls.
//!
//! See ADR-006 for the design rationale.

use crate::device_info::DeviceInfo;
use thiserror::Error;

// ── DeviceError ────────────────────────────────────────────

/// Error type for device driver operations.
///
/// `#[non_exhaustive]`: ports are semver-stable API (ADR-019 §4) — new
/// failure modes must not be breaking.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum DeviceError {
    /// Transport connection is not established.
    #[error("device not connected")]
    NotConnected,

    /// Transport-level communication failure.
    #[error("transport error: {0}")]
    Transport(String),

    /// Device responded with a protocol-level error.
    #[error("protocol error: {0}")]
    Protocol(String),

    /// Operation timed out.
    #[error("operation timed out")]
    Timeout,

    /// Device is in a state that does not permit the operation.
    #[error("invalid state: {0}")]
    InvalidState(String),
}

// ── DeviceDriver ───────────────────────────────────────────

/// Periodic read → write cycle contract for device drivers.
///
/// The runtime's device task calls `read()` then
/// `write()` each cycle. Between these calls, consumers read Port trait
/// methods to access the latest data.
///
/// # 3-State Model
///
/// | State | Port method | Visibility |
/// |-------|------------|------------|
/// | **Input** | `latest_telemetry()`, `latest_scan()`, etc. | Consumer reads |
/// | **Command** | `set_desired_state()`, `set_mode()`, etc. | Consumer writes |
/// | **Output** | Driver internal write buffer | Consumer invisible |
///
/// # Implementation
///
/// ```rust,ignore
/// impl DeviceDriver for MyDriver {
///     fn read(&mut self) -> Result<(), DeviceError> {
///         let raw = self.transport.recv()?;
///         let parsed = self.parse(raw)?;
///         self.input = Some(parsed);  // ← Port reads this
///         Ok(())
///     }
///
///     fn write(&mut self) -> Result<(), DeviceError> {
///         if let Some(cmd) = self.command.take() {
///             let frame = self.encode(cmd);
///             self.transport.send(frame)?;
///         }
///         Ok(())
///     }
/// }
/// ```
pub trait DeviceDriver: DeviceInfo {
    /// Reads data from hardware and updates internal state.
    ///
    /// After this call, Port trait read methods (e.g.,
    /// `latest_telemetry()`) reflect the new data.
    ///
    /// A read that fails with [`DeviceError::Protocol`] or [`DeviceError::Timeout`]
    /// is called again within the same cycle, so it first drops whatever is left of
    /// the failed answer: a late reply must not be taken for the next one.
    ///
    /// A read returns within a bounded time, failing with [`DeviceError::Timeout`]
    /// when the device does not answer: only a failed read tells the device thread
    /// that what it last published is no longer current, so a read left waiting would
    /// keep a stale value standing (a reset button seen held, for one).
    ///
    /// # Errors
    ///
    /// Returns [`DeviceError`] on transport failure, parse error,
    /// or timeout.
    fn read(&mut self) -> Result<(), DeviceError>;

    /// Sends pending commands to hardware.
    ///
    /// Reads from the internal command buffer (populated by Port
    /// trait write methods like `set_desired_state()`) and transmits
    /// to the device. No-op if no commands are pending.
    ///
    /// A write that fails with [`DeviceError::Protocol`] or [`DeviceError::Timeout`]
    /// is called again within the same cycle, so it keeps the commands it could not
    /// confirm and sends them again: commands are states to hold, safe to repeat.
    ///
    /// # Errors
    ///
    /// Returns [`DeviceError`] on transport failure or protocol error.
    fn write(&mut self) -> Result<(), DeviceError>;
}

// ── Connectable ────────────────────────────────────────────

/// Transport lifecycle for devices with self-managed connections.
///
/// A device on a fieldbus does NOT implement this: it owns no connection, and the
/// bus master, which is `Connectable`, serves it each cycle
/// ([`BusSlave`](crate::fieldbus::BusSlave)).
///
/// Connectable devices (BMS, Scanner, etc.) implement this for
/// individual connection management. `DeviceManager` monitors health
/// and triggers reconnection when needed.
///
/// # Lifecycle
///
/// ```text
/// Disconnected → connect() → Connected → disconnect() → Disconnected
///                    ↑                         │
///                    └─── reconnect (DeviceManager) ──┘
///
///   (any state) → reset() → Disconnected  (operator-triggered)
/// ```
///
/// # Dirty Reconnect Contract
///
/// `connect()` may be called after a failed `disconnect()`. Implementations
/// must handle this gracefully — close stale handles, clear buffers, and
/// establish a fresh connection as if starting from `Disconnected`.
pub trait Connectable: DeviceDriver {
    /// Establishes the transport connection.
    ///
    /// Blocking is acceptable — the runtime calls this from a
    /// dedicated context (not the main event loop). However,
    /// implementations **must** respect the given `timeout` and return
    /// [`DeviceError::Timeout`] if the connection cannot be established
    /// within the deadline (e.g., `TcpStream::connect_timeout()`).
    ///
    /// Must handle "dirty reconnect" — being called after a failed
    /// `disconnect()`. See trait-level documentation.
    ///
    /// # Errors
    ///
    /// Returns [`DeviceError`] if the connection cannot be established,
    /// or [`DeviceError::Timeout`] if the deadline expires.
    fn connect(&mut self, timeout: std::time::Duration) -> Result<(), DeviceError>;

    /// Tears down the transport connection gracefully.
    ///
    /// Implementations **must** respect the given `timeout` and return
    /// [`DeviceError::Timeout`] if cleanup cannot complete in time.
    ///
    /// # Errors
    ///
    /// Returns [`DeviceError`] if cleanup fails. The runtime will log
    /// the failure and may proceed with reconnect or reset.
    fn disconnect(&mut self, timeout: std::time::Duration) -> Result<(), DeviceError>;

    /// Returns `true` when the transport connection is established.
    fn is_connected(&self) -> bool;

    /// Forcefully reinitializes the driver to a clean disconnected state.
    ///
    /// This is the software equivalent of "unplug and replug." Called
    /// when an operator requests a device reset, or as a last resort
    /// by the runtime before entering error state.
    ///
    /// Implementations should:
    /// - Close any open sockets/handles (ignoring individual errors)
    /// - Clear internal buffers, command queues, and cached state
    /// - Return to a state equivalent to a freshly constructed driver
    ///
    /// After a successful reset, `is_connected()` returns `false` and
    /// `connect()` can be called to re-establish the connection.
    ///
    /// # Errors
    ///
    /// Returns [`DeviceError`] if the driver cannot be reset (e.g.,
    /// hardware is completely unresponsive). In this case, hardware
    /// intervention is required.
    fn reset(&mut self) -> Result<(), DeviceError>;
}

// ── Tests ──────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{SensorHealth, SensorStatus};

    // ── DeviceError ────────────────────────────────────────

    #[test]
    fn device_error_display() {
        assert_eq!(
            DeviceError::NotConnected.to_string(),
            "device not connected"
        );
        assert_eq!(
            DeviceError::Transport("socket closed".into()).to_string(),
            "transport error: socket closed"
        );
        assert_eq!(
            DeviceError::Protocol("bad CRC".into()).to_string(),
            "protocol error: bad CRC"
        );
        assert_eq!(DeviceError::Timeout.to_string(), "operation timed out");
        assert_eq!(
            DeviceError::InvalidState("not initialized".into()).to_string(),
            "invalid state: not initialized"
        );
    }

    #[test]
    fn device_error_equality() {
        assert_eq!(DeviceError::NotConnected, DeviceError::NotConnected);
        assert_ne!(DeviceError::NotConnected, DeviceError::Timeout);
    }

    // ── Stub driver for trait testing ──────────────────────

    struct StubConnectableDriver {
        id: String,
        connected: bool,
        read_count: u32,
        write_count: u32,
        value: i32,
        fail_read: bool,
    }

    impl StubConnectableDriver {
        fn new(id: &str) -> Self {
            Self {
                id: id.into(),
                connected: false,
                read_count: 0,
                write_count: 0,
                value: 0,
                fail_read: false,
            }
        }
    }

    impl DeviceInfo for StubConnectableDriver {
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

    impl DeviceDriver for StubConnectableDriver {
        fn read(&mut self) -> Result<(), DeviceError> {
            if !self.connected {
                return Err(DeviceError::NotConnected);
            }
            if self.fail_read {
                return Err(DeviceError::Transport("simulated failure".into()));
            }
            self.read_count += 1;
            self.value += 1;
            Ok(())
        }

        fn write(&mut self) -> Result<(), DeviceError> {
            if !self.connected {
                return Err(DeviceError::NotConnected);
            }
            self.write_count += 1;
            Ok(())
        }
    }

    impl Connectable for StubConnectableDriver {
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
            self.read_count = 0;
            self.write_count = 0;
            self.value = 0;
            self.fail_read = false;
            Ok(())
        }
    }

    // ── DeviceDriver trait tests ───────────────────────────

    #[test]
    fn read_write_cycle() {
        let mut driver = StubConnectableDriver::new("test-1");
        driver.connect(std::time::Duration::from_secs(5)).unwrap();

        driver.read().unwrap();
        driver.write().unwrap();
        assert_eq!(driver.read_count, 1);
        assert_eq!(driver.write_count, 1);
        assert_eq!(driver.value, 1);

        driver.read().unwrap();
        driver.write().unwrap();
        assert_eq!(driver.read_count, 2);
        assert_eq!(driver.value, 2);
    }

    #[test]
    fn read_fails_when_disconnected() {
        let mut driver = StubConnectableDriver::new("test-1");
        let err = driver.read().unwrap_err();
        assert_eq!(err, DeviceError::NotConnected);
    }

    #[test]
    fn write_fails_when_disconnected() {
        let mut driver = StubConnectableDriver::new("test-1");
        let err = driver.write().unwrap_err();
        assert_eq!(err, DeviceError::NotConnected);
    }

    #[test]
    fn read_propagates_transport_error() {
        let mut driver = StubConnectableDriver::new("test-1");
        driver.connect(std::time::Duration::from_secs(5)).unwrap();
        driver.fail_read = true;

        let err = driver.read().unwrap_err();
        assert_eq!(err, DeviceError::Transport("simulated failure".into()));
    }

    // ── Connectable trait tests ────────────────────────────

    #[test]
    fn connect_disconnect_lifecycle() {
        let mut driver = StubConnectableDriver::new("test-1");
        assert!(!driver.is_connected());

        driver.connect(std::time::Duration::from_secs(5)).unwrap();
        assert!(driver.is_connected());

        driver
            .disconnect(std::time::Duration::from_secs(3))
            .unwrap();
        assert!(!driver.is_connected());
    }

    #[test]
    fn reconnect_cycle() {
        let mut driver = StubConnectableDriver::new("test-1");
        driver.connect(std::time::Duration::from_secs(5)).unwrap();
        driver.read().unwrap();
        assert_eq!(driver.value, 1);

        driver
            .disconnect(std::time::Duration::from_secs(3))
            .unwrap();
        assert!(driver.read().is_err());

        driver.connect(std::time::Duration::from_secs(5)).unwrap();
        driver.read().unwrap();
        assert_eq!(driver.value, 2);
    }

    // ── DeviceInfo integration ─────────────────────────────

    #[test]
    fn health_reflects_connection_state() {
        let mut driver = StubConnectableDriver::new("test-1");
        assert_eq!(driver.health().status, SensorStatus::Error);

        driver.connect(std::time::Duration::from_secs(5)).unwrap();
        assert_eq!(driver.health().status, SensorStatus::Ok);

        driver
            .disconnect(std::time::Duration::from_secs(3))
            .unwrap();
        assert_eq!(driver.health().status, SensorStatus::Error);
    }

    #[test]
    fn device_info_accessible_via_device_driver() {
        let mut driver = StubConnectableDriver::new("scanner-sick-1");
        driver.connect(std::time::Duration::from_secs(5)).unwrap();
        let dd: &dyn DeviceDriver = &driver;
        assert_eq!(dd.device_id(), "scanner-sick-1");
    }

    #[test]
    fn connectable_is_device_driver_superset() {
        let mut driver = StubConnectableDriver::new("test-1");
        driver.connect(std::time::Duration::from_secs(5)).unwrap();
        // Connectable → DeviceDriver → DeviceInfo chain
        let conn: &dyn Connectable = &driver;
        assert_eq!(conn.device_id(), "test-1");
        assert!(conn.is_connected());
    }

    // ── Reset tests ───────────────────────────────────────

    #[test]
    fn reset_returns_to_initial_state() {
        let mut driver = StubConnectableDriver::new("test-1");
        driver.connect(std::time::Duration::from_secs(5)).unwrap();
        driver.read().unwrap();
        driver.write().unwrap();
        assert!(driver.is_connected());
        assert_eq!(driver.value, 1);

        driver.reset().unwrap();
        assert!(!driver.is_connected());
        assert_eq!(driver.value, 0);
        assert_eq!(driver.read_count, 0);
        assert_eq!(driver.write_count, 0);
    }

    #[test]
    fn reset_then_reconnect() {
        let mut driver = StubConnectableDriver::new("test-1");
        driver.connect(std::time::Duration::from_secs(5)).unwrap();
        driver.read().unwrap();
        assert_eq!(driver.value, 1);

        driver.reset().unwrap();
        assert!(!driver.is_connected());

        driver.connect(std::time::Duration::from_secs(5)).unwrap();
        driver.read().unwrap();
        // value was reset to 0, so after one read it's 1 again
        assert_eq!(driver.value, 1);
    }

    #[test]
    fn reset_clears_error_state() {
        let mut driver = StubConnectableDriver::new("test-1");
        driver.connect(std::time::Duration::from_secs(5)).unwrap();
        driver.fail_read = true;
        assert!(driver.read().is_err());

        driver.reset().unwrap();
        // fail_read cleared by reset
        driver.connect(std::time::Duration::from_secs(5)).unwrap();
        assert!(driver.read().is_ok());
    }
}
