//! Layer 1 behavioral port: Power State.
//!
//! Answers the system-level question **"SOC, charging, can I operate?"**
//!
//! A BMS driver can implement both [`BmsPort`](crate::bms::BmsPort)
//! (device-level telemetry) and `PowerStatePort` (behavioral summary)
//! simultaneously. Alternatively, a higher-level aggregator can read
//! `BmsPort` + [`ContactorPort`](crate::contactor::ContactorPort) and
//! provide `PowerStatePort` — driver's choice.
//!
//! ADR-012 plans a Layer 2 extension (`BmsHardware`) that adds cell
//! voltages, protection flags, and detailed diagnostics for maintenance
//! UIs; it is not defined yet.

use super::types::PowerStateCapability;
use crate::device_info::DeviceInfo;

/// Layer 1 behavioral port for power state.
///
/// # Contract
///
/// - `soc()` returns the state-of-charge as a ratio in `[0.0, 1.0]`.
///   When [`SOC_REPORTING`](PowerStateCapability::SOC_REPORTING) is not
///   declared, the driver returns a conservative default (e.g., `0.5`).
/// - `is_charging()` returns `true` when a charger is actively supplying
///   energy. When
///   [`CHARGING_DETECTION`](PowerStateCapability::CHARGING_DETECTION) is
///   not declared, always returns `false`.
/// - `can_operate()` returns `true` when the power system permits
///   autonomous operation. The driver factors in SOC thresholds, thermal
///   limits (if
///   [`TEMPERATURE_AWARE`](PowerStateCapability::TEMPERATURE_AWARE)),
///   and contactor state internally.
///
/// # Capability gating
///
/// | Capability | Gates |
/// |------------|-------|
/// | `SOC_REPORTING` | `soc()` returns a measured (not default) value |
/// | `CHARGING_DETECTION` | `is_charging()` is meaningful |
/// | `TEMPERATURE_AWARE` | `can_operate()` factors in thermal state |
pub trait PowerStatePort: DeviceInfo {
    /// Returns the capability flags declared by this driver.
    fn capabilities(&self) -> PowerStateCapability;

    /// Returns the state-of-charge as a ratio in `[0.0, 1.0]`.
    ///
    /// `0.0` = empty, `1.0` = full. When
    /// [`SOC_REPORTING`](PowerStateCapability::SOC_REPORTING) is not
    /// declared, the driver returns a conservative default.
    fn soc(&self) -> f32;

    /// Returns `true` when a charger is actively supplying energy.
    ///
    /// Only meaningful when
    /// [`CHARGING_DETECTION`](PowerStateCapability::CHARGING_DETECTION) is
    /// declared. Drivers without charging detection MUST return `false`.
    fn is_charging(&self) -> bool;

    /// Returns `true` when the power system permits autonomous operation.
    ///
    /// The driver factors in SOC thresholds, contactor state, thermal
    /// limits (if
    /// [`TEMPERATURE_AWARE`](PowerStateCapability::TEMPERATURE_AWARE)),
    /// and any other power-domain constraints internally. Consumers treat
    /// this as a single yes/no gate.
    fn can_operate(&self) -> bool;
}
