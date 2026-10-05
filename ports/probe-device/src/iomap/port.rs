//! `IoMap` Port trait — read-only interface to a `SoftPLC` / `ModbusTCP` /
//! `EtherCAT` fieldbus aggregated as a flat `signal_name → value` map.
//!
//! There is no write path (digital / analog outputs) yet; it belongs with
//! the behavioural ports that drive outputs. On a fieldbus the master owns the
//! cycle and an I/O module is one of its slaves ([`crate::fieldbus`]).

use crate::device_info::DeviceInfo;

use super::types::{IoMap, IoMapCapability};

/// Read-only interface to a fieldbus signal aggregator.
///
/// Implementations: `ModbusTCP` / `EtherCAT` / `Hilscher` drivers, virtual
/// `IoMap` devices for simulation, and test stubs.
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
/// may internally hold an `IoMapPort` handle and translate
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
