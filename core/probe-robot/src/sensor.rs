//! Sensor Port Traits — re-exported from `probe-device`.
//!
//! This module exists for backwards compatibility. The canonical
//! definitions live in `probe-device::sensor`.

pub use probe_device::sensor::{
    ScannerPort, ImuPort,
    StubScanner, StubImu,
};
