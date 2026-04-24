//! IMU Port trait — read-only interface consumed by localization
//! (dead-reckoning fusion, motion compensation) and safety algorithms.
//!
//! TASK-034 (MS-004 Phase 4) scope: read-only interface. Full device
//! lifecycle (`Connectable`, `DeviceDriver`) is MS-010 scope.
//! TASK-081C (MS-010 Phase 1): absorbed the `DeviceInfo` supertrait
//! so that `device_id()` / `update_rate_hz()` / `health()` are shared
//! with every other device-category Port (BMS / Contactor / Brake / Scanner).

use crate::device_info::DeviceInfo;

use super::types::{ImuCapability, ImuData};

/// Read-only interface to an IMU sensor.
///
/// Implementations: device-specific drivers (MS-010), virtual IMU
/// (MS-006), test stubs.
///
/// # Contract
///
/// Every field declared in [`capabilities`](Self::capabilities) MUST be
/// populated (`Some(_)`) on every reading returned by
/// [`latest_reading`](Self::latest_reading). Use
/// [`ImuData::validate_for_capabilities`] on the driver side before publish.
pub trait ImuPort: DeviceInfo {
    /// Capability flags — what data fields this IMU provides.
    /// Algorithms check this once at initialization.
    fn capabilities(&self) -> ImuCapability;

    /// Latest IMU reading. `None` if no data has been received yet.
    ///
    /// Implementations guarantee every field declared by
    /// [`capabilities`](Self::capabilities) is `Some(_)`.
    fn latest_reading(&self) -> Option<&ImuData>;
}
