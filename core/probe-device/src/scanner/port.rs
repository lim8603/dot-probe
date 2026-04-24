//! Scanner Port trait — read-only interface consumed by localization,
//! perception, and collision-avoidance algorithms.
//!
//! TASK-034 (MS-004 Phase 4) scope: read-only interface. Full device
//! lifecycle (`Connectable`, `DeviceDriver`) is MS-010 scope.
//! TASK-081C (MS-010 Phase 1): absorbed the `DeviceInfo` supertrait
//! so that `device_id()` / `update_rate_hz()` / `health()` are shared
//! with every other device-category Port (BMS / Contactor / Brake / IMU).

use crate::device_info::DeviceInfo;

use super::types::{ScanData, ScannerType};

/// Read-only interface to a laser scanner / depth sensor.
///
/// Implementations: device-specific drivers (MS-010), virtual sensors
/// (MS-006), test stubs.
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
