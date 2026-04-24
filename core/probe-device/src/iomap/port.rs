//! `IoMap` Port trait — read-only interface to a `SoftPLC` / `ModbusTCP` /
//! `EtherCAT` fieldbus aggregated as a flat `signal_name → value` map.
//!
//! TASK-081B (MS-010 Phase 1). Write path (digital / analog outputs) is
//! deliberately out of scope here; the higher-level behavioural ports
//! that need to drive outputs (`IndicatorPort` in TASK-108,
//! `ProtectiveStopPort`-side resets in TASK-107) and the shared
//! `SensorUpdateTask` that owns the fieldbus cycle (TASK-082) will
//! introduce it.

use crate::device_info::DeviceInfo;

use super::types::{IoMap, IoMapCapability};

/// Read-only interface to a fieldbus signal aggregator.
///
/// Implementations: `ModbusTCP` / `EtherCAT` / `Hilscher` drivers (MS-010),
/// virtual `IoMap` devices (MS-006), test stubs.
///
/// # Contract
///
/// Implementations MUST publish only maps that pass
/// [`IoMap::validate`]. Consumers MUST NOT assume any specific tag
/// naming convention beyond what their driver configuration
/// documents — the Layer 1 contract treats tags as opaque strings.
///
/// Timestamps returned from consecutive [`latest_map`](Self::latest_map)
/// calls MUST be monotonically non-decreasing.
///
/// # Relationship to other ports
///
/// An `IoMapPort` is expected to act as an **implementation driver** for
/// higher-level behavioural ports. A `ProtectiveStopPort` implementation
/// (TASK-107) may internally hold an `IoMapPort` handle and translate
/// `"bumper_front"` + `"estop_loop_a"` signals into its own
/// `emergency_stop_active()` / `is_zone_violated(..)` contract. That
/// driver-composition relationship is not part of the Layer 1 contract
/// here — each port is a standalone contract.
pub trait IoMapPort: DeviceInfo {
    /// Capability flags — which signal directions / transport features
    /// this fieldbus supports.
    fn capabilities(&self) -> IoMapCapability;

    /// Latest signal snapshot. `None` if no data has been received yet.
    ///
    /// Implementations guarantee the returned map has already passed
    /// [`IoMap::validate`].
    fn latest_map(&self) -> Option<&IoMap>;
}
