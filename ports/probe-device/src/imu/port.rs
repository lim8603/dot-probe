//! IMU Port trait — read-only interface consumed by localization
//! (dead-reckoning fusion, motion compensation) and safety algorithms.
//!
//! The driver lifecycle belongs to [`DeviceDriver`](crate::DeviceDriver) /
//! [`Connectable`](crate::Connectable). The `DeviceInfo` supertrait shares
//! `device_id()` / `update_rate_hz()` / `health()` with every other
//! device-category Port.

use crate::device_info::DeviceInfo;

use super::types::{ImuCapability, ImuData};

/// Read-only interface to an IMU sensor.
///
/// Implementations: device-specific drivers, a virtual IMU for
/// simulation, and test stubs.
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
