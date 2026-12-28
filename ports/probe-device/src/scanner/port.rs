//! Scanner Port trait — read-only interface consumed by localization,
//! perception, and collision-avoidance algorithms.
//!
//! The driver lifecycle belongs to [`DeviceDriver`](crate::DeviceDriver) /
//! [`Connectable`](crate::Connectable). The `DeviceInfo` supertrait shares
//! `device_id()` / `update_rate_hz()` / `health()` with every other
//! device-category Port.

use crate::device_info::DeviceInfo;

use super::types::{ScanData, ScannerType};

/// Read-only interface to a laser scanner / depth sensor.
///
/// Implementations: device-specific drivers, virtual sensors for
/// simulation, and test stubs.
///
/// # Contract
///
/// Implementations MUST publish only scans that pass [`ScanData::validate`].
/// Timestamps returned from consecutive `latest_scan()` calls MUST be
/// monotonically non-decreasing — drivers enforce this by dropping or
/// correcting out-of-order samples before publish.
pub trait ScannerPort: DeviceInfo {
    /// Hardware category of this scanner.
    fn scanner_type(&self) -> ScannerType;

    /// Latest scan data. `None` if no data has been received yet.
    ///
    /// Implementations guarantee the returned scan has already passed
    /// [`ScanData::validate`].
    fn latest_scan(&self) -> Option<&ScanData>;
}
