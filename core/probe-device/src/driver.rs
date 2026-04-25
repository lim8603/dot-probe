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
//! The runtime ([`DeviceTask`]) owns the driver and calls `read()` /
//! `write()` each cycle. Cross-thread data delivery uses `SharedState`,
//! not direct Port trait calls.
//!
//! See ADR-006 Amendment 2026-04-25 for the full design rationale.
//!
//! [`DeviceTask`]: probe-runtime (TASK-082 Phase B)

use crate::device_info::DeviceInfo;
use std::fmt;

// ── DeviceError ────────────────────────────────────────────

/// Error type for device driver operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceError {
    /// Transport connection is not established.
    NotConnected,

    /// Transport-level communication failure.
    Transport(String),

    /// Device responded with a protocol-level error.
    Protocol(String),

    /// Operation timed out.
    Timeout,

    /// Device is in a state that does not permit the operation.
    InvalidState(String),
}

impl fmt::Display for DeviceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotConnected => write!(f, "device not connected"),
            Self::Transport(msg) => write!(f, "transport error: {msg}"),
            Self::Protocol(msg) => write!(f, "protocol error: {msg}"),
            Self::Timeout => write!(f, "operation timed out"),
            Self::InvalidState(msg) => write!(f, "invalid state: {msg}"),
        }
    }
}

impl std::error::Error for DeviceError {}

// ── DeviceDriver ───────────────────────────────────────────

/// Periodic read → write cycle contract for device drivers.
///
/// The runtime (`DeviceTask` or `SensorUpdateTask`) calls `read()` then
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
    /// # Errors
    ///
    /// Returns [`DeviceError`] on transport failure or protocol error.
    fn write(&mut self) -> Result<(), DeviceError>;
}

// ── Connectable ────────────────────────────────────────────

/// Transport lifecycle for devices with self-managed connections.
///
/// Relay devices (IoMap/SoftPLC) do NOT implement this — they share a
/// fieldbus connection managed by `SensorUpdateTask`.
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
/// ```
pub trait Connectable: DeviceDriver {
    /// Establishes the transport connection.
    ///
    /// Blocking is acceptable — the runtime calls this from a
    /// dedicated context (not the main event loop).
    ///
    /// # Errors
    ///
    /// Returns [`DeviceError`] if the connection cannot be established.
    fn connect(&mut self) -> Result<(), DeviceError>;

    /// Tears down the transport connection gracefully.
    ///
    /// # Errors
    ///
    /// Returns [`DeviceError`] if cleanup fails.
    fn disconnect(&mut self) -> Result<(), DeviceError>;

    /// Returns `true` when the transport connection is established.
    fn is_connected(&self) -> bool;
}

// ── Tests ──────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{SensorHealth, SensorStatus};

    // ── DeviceError ────────────────────────────────────────

    #[test]
    fn device_error_display() {
        assert_eq!(DeviceError::NotConnected.to_string(), "device not connected");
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
        fn connect(&mut self) -> Result<(), DeviceError> {
            self.connected = true;
            Ok(())
        }

        fn disconnect(&mut self) -> Result<(), DeviceError> {
            self.connected = false;
            Ok(())
        }

        fn is_connected(&self) -> bool {
            self.connected
        }
    }

    // ── DeviceDriver trait tests ───────────────────────────

    #[test]
    fn read_write_cycle() {
        let mut driver = StubConnectableDriver::new("test-1");
        driver.connect().unwrap();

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
        driver.connect().unwrap();
        driver.fail_read = true;

        let err = driver.read().unwrap_err();
        assert_eq!(err, DeviceError::Transport("simulated failure".into()));
    }

    // ── Connectable trait tests ────────────────────────────

    #[test]
    fn connect_disconnect_lifecycle() {
        let mut driver = StubConnectableDriver::new("test-1");
        assert!(!driver.is_connected());

        driver.connect().unwrap();
        assert!(driver.is_connected());

        driver.disconnect().unwrap();
        assert!(!driver.is_connected());
    }

    #[test]
    fn reconnect_cycle() {
        let mut driver = StubConnectableDriver::new("test-1");
        driver.connect().unwrap();
        driver.read().unwrap();
        assert_eq!(driver.value, 1);

        driver.disconnect().unwrap();
        assert!(driver.read().is_err());

        driver.connect().unwrap();
        driver.read().unwrap();
        assert_eq!(driver.value, 2);
    }

    // ── DeviceInfo integration ─────────────────────────────

    #[test]
    fn health_reflects_connection_state() {
        let mut driver = StubConnectableDriver::new("test-1");
        assert_eq!(driver.health().status, SensorStatus::Error);

        driver.connect().unwrap();
        assert_eq!(driver.health().status, SensorStatus::Ok);

        driver.disconnect().unwrap();
        assert_eq!(driver.health().status, SensorStatus::Error);
    }

    #[test]
    fn device_info_accessible_via_device_driver() {
        let mut driver = StubConnectableDriver::new("scanner-sick-1");
        driver.connect().unwrap();
        let dd: &dyn DeviceDriver = &driver;
        assert_eq!(dd.device_id(), "scanner-sick-1");
    }

    #[test]
    fn connectable_is_device_driver_superset() {
        let mut driver = StubConnectableDriver::new("test-1");
        driver.connect().unwrap();
        // Connectable → DeviceDriver → DeviceInfo chain
        let conn: &dyn Connectable = &driver;
        assert_eq!(conn.device_id(), "test-1");
        assert!(conn.is_connected());
    }
}
