//! BMS Port trait — read-only interface consumed by safety, telemetry,
//! and energy-management algorithms.
//!
//! TASK-101 scope: read-only interface. Command surface (FET on/off,
//! charge enable) belongs to `ContactorPort` (TASK-102), and full device
//! lifecycle (`Connectable`, `DeviceDriver`) is MS-010 scope.
//!
//! # Design
//!
//! ```text
//! ┌─────────────────┐     watch channel      ┌──────────────────────┐
//! │  BMS Driver      │ ──────────────────▶  │  Safety / Telemetry   │
//! │  (MS-010 scope)  │                      │  (reads via trait)     │
//! │  writes Telemetry│                      │                        │
//! └─────────────────┘                      └──────────────────────┘
//! ```
//!
//! Drivers MUST publish only frames that pass both
//! [`BmsTelemetry::validate`] and [`BmsTelemetry::validate_for_capabilities`].

use crate::types::SensorHealth;

use super::types::{BmsCapability, BmsTelemetry};

/// Read-only interface to a Battery Management System.
///
/// Implementations: device-specific drivers (MS-010), virtual BMS
/// (MS-006 simulation), test stubs.
///
/// # Contract
///
/// Implementations MUST publish only telemetry frames that pass both
/// [`BmsTelemetry::validate`] and
/// [`BmsTelemetry::validate_for_capabilities`] against the values
/// returned from [`capabilities`](Self::capabilities) and
/// [`cell_count`](Self::cell_count).
///
/// Timestamps returned from consecutive [`latest_telemetry`](Self::latest_telemetry)
/// calls MUST be monotonically non-decreasing — drivers enforce this by
/// dropping or correcting out-of-order samples before publish.
pub trait BmsPort: Send + Sync {
    /// Unique device identifier (e.g., `"bms_main"`, `"bms_aux"`).
    fn device_id(&self) -> &str;

    /// Capability flags — what the BMS reports / supports. Algorithms
    /// check this once at initialization.
    fn capabilities(&self) -> BmsCapability;

    /// Number of series-connected cells in the pack (e.g., `12` for 12S).
    /// Used by [`BmsTelemetry::validate_for_capabilities`] to length-check
    /// per-cell vectors.
    fn cell_count(&self) -> u32;

    /// Nominal telemetry update rate in Hz.
    fn update_rate_hz(&self) -> f64;

    /// Latest telemetry frame. `None` if no data has been received yet.
    ///
    /// Implementations guarantee the returned frame has already passed
    /// [`BmsTelemetry::validate`] and
    /// [`BmsTelemetry::validate_for_capabilities`].
    fn latest_telemetry(&self) -> Option<&BmsTelemetry>;

    /// Current health/freshness status (sensor-level — distinct from
    /// pack-level [`BmsTelemetry::protection_flags`]).
    fn health(&self) -> SensorHealth;
}
