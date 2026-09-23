//! Layer 1 behavioral port: Protective Stop.
//!
//! Answers the system-level question **"do I need to stop?"**
//!
//! Multiple hardware types can implement this trait:
//!
//! - E-Stop relay/button — only `emergency_stop_active()` is meaningful.
//! - Safety scanner (e.g., SICK, Keyence) — both methods are meaningful.
//! - Bumper / contact strip — maps to
//!   [`HardwareProtective`](super::SafetyZone::HardwareProtective) zone.
//!
//! The safety consumer collects all `ProtectiveStopPort` implementations
//! and aggregates them: **any source returning `true` → protective stop.**
//!
//! ADR-012 plans Layer 2 extensions (`EStopHardware`,
//! `ProximitySensorHardware`) that add diagnostic detail (raw distances,
//! dual-circuit status) for maintenance UIs; they are not defined yet.

use super::types::{ProtectiveStopCapability, SafetyZone};
use crate::device_info::DeviceInfo;

/// Layer 1 behavioral port for protective stop sources.
///
/// # Contract
///
/// - `emergency_stop_active()` returns `true` when the hardware E-Stop
///   circuit is open (operator pressed the button). Latches until physical
///   reset.
/// - `is_zone_violated(zone)` returns `true` when the specified zone
///   category has at least one active breach. Only meaningful when
///   [`capabilities()`](ProtectiveStopPort::capabilities) includes
///   [`ZONE_MONITORING`](ProtectiveStopCapability::ZONE_MONITORING);
///   otherwise always returns `false`.
///
/// # Capability gating
///
/// | Capability | Gates |
/// |------------|-------|
/// | [`E_STOP`](ProtectiveStopCapability::E_STOP) | `emergency_stop_active()` meaningful |
/// | [`ZONE_MONITORING`](ProtectiveStopCapability::ZONE_MONITORING) | `is_zone_violated()` meaningful |
/// | [`MUTING`](ProtectiveStopCapability::MUTING) | Zone muting supported (driver-internal control) |
pub trait ProtectiveStopPort: DeviceInfo {
    /// Returns the capability flags declared by this driver.
    fn capabilities(&self) -> ProtectiveStopCapability;

    /// Returns `true` when the hardware E-Stop circuit is activated.
    ///
    /// E-Stop is a user-initiated trigger (physical button/relay), not a
    /// zone-based detection. Latches until physical reset regardless of
    /// software state.
    fn emergency_stop_active(&self) -> bool;

    /// Returns `true` when the specified [`SafetyZone`] category has at
    /// least one active breach.
    ///
    /// Zone categories are ordered by urgency (`HardwareProtective` <
    /// `SoftwareProtective` < `Warning` < `Custom`), so
    /// `violated.iter().min()` yields the most critical zone.
    ///
    /// Only meaningful when
    /// [`capabilities()`](ProtectiveStopPort::capabilities) includes
    /// [`ZONE_MONITORING`](ProtectiveStopCapability::ZONE_MONITORING).
    /// Drivers without zone monitoring MUST return `false` for all zones.
    fn is_zone_violated(&self, zone: SafetyZone) -> bool;
}
