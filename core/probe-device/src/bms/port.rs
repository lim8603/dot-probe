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

use crate::device_info::DeviceInfo;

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
///
/// # Timestamp clock source
///
/// Drivers MUST stamp [`BmsTelemetry::timestamp_ms`] using a local
/// monotonic clock (e.g. `std::time::Instant` relative to driver
/// start) — **not** the BMS IC on-chip clock. BMS IC clocks drift and
/// reset on power-cycle, which breaks the "now" reference used by
/// downstream time-series monitors such as `ChargeProgressMonitor`.
/// See [`BmsTelemetry::timestamp_ms`] for full contract.
pub trait BmsPort: DeviceInfo {
    /// Capability flags — what the BMS reports / supports. Algorithms
    /// check this once at initialization.
    fn capabilities(&self) -> BmsCapability;

    /// Number of series-connected cells in the pack (e.g., `12` for 12S).
    /// Used by [`BmsTelemetry::validate_for_capabilities`] to length-check
    /// per-cell vectors.
    fn cell_count(&self) -> u32;

    /// Latest telemetry frame. `None` if no data has been received yet.
    ///
    /// Implementations guarantee the returned frame has already passed
    /// [`BmsTelemetry::validate`] and
    /// [`BmsTelemetry::validate_for_capabilities`].
    fn latest_telemetry(&self) -> Option<&BmsTelemetry>;
}
