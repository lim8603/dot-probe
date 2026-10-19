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

use std::time::Duration;

use super::types::{ProtectiveStopCapability, SafetyZone, SelfTest};
use crate::device_info::DeviceInfo;

/// How long a protective-stop device that tests itself may take to report the
/// result after its first answer, when its driver declares nothing else. Start-up
/// waits for the result; past it the robot faults until restarted. See ADR-090.
pub const DEFAULT_SELF_TEST_DEADLINE: Duration = Duration::from_mins(1);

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
/// | [`FIELD_SETS`](ProtectiveStopCapability::FIELD_SETS) | `select_field_set()` / `active_field_set()` meaningful |
/// | [`SPEED_MONITORING`](ProtectiveStopCapability::SPEED_MONITORING) | `speed_monitor_tripped()` meaningful |
/// | [`SELF_TEST`](ProtectiveStopCapability::SELF_TEST) | `self_test()` meaningful |
///
/// # Field sets
///
/// A safety scanner keeps its fields in sets; the robot picks the set for its
/// situation and reads which fields are breached. The set is
/// a number the device (or the safety controller in front of several scanners)
/// understands. A request is sent on the driver's next write; the device confirms
/// it through `active_field_set()`, and only a confirmed set may be relied on.
/// See ADR-079.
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

    /// The breached warning fields, bit `i` for warning field `i + 1`; field 1 is
    /// the nearest to the robot. A device with one warning field reports it as
    /// field 1, which is what this default does.
    fn warning_fields_violated(&self) -> u16 {
        u16::from(self.is_zone_violated(SafetyZone::Warning))
    }

    /// The field set the device reports active, `None` when it has not confirmed
    /// one or has no sets.
    fn active_field_set(&self) -> Option<u8> {
        None
    }

    /// Whether the device's speed monitoring has cut the drive and waits for a reset.
    /// Only meaningful with
    /// [`SPEED_MONITORING`](ProtectiveStopCapability::SPEED_MONITORING).
    fn speed_monitor_tripped(&self) -> bool {
        false
    }

    /// Asks for field set `set`, sent on the next write. A driver without
    /// [`FIELD_SETS`](ProtectiveStopCapability::FIELD_SETS) ignores it.
    fn select_field_set(&mut self, set: u8) {
        let _ = set;
    }

    /// What the device's self test found, as of the last read. A driver without
    /// [`SELF_TEST`](ProtectiveStopCapability::SELF_TEST) reports
    /// [`SelfTest::NotReported`].
    fn self_test(&self) -> SelfTest {
        SelfTest::NotReported
    }

    /// How long a device with [`SELF_TEST`](ProtectiveStopCapability::SELF_TEST) may
    /// take to report its self test's result, from its first answer: until then its
    /// [`SelfTest::NotReported`] means not yet, not never. A driver declares its
    /// device's own time; the model can set another.
    fn self_test_deadline(&self) -> Duration {
        DEFAULT_SELF_TEST_DEADLINE
    }
}
