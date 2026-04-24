//! Stub scanner — used for unit tests and simulation until real drivers (MS-010).

use crate::device_info::DeviceInfo;
use crate::types::SensorHealth;

use super::port::ScannerPort;
use super::types::{ScanData, ScannerType};

/// Stub 2D scanner — returns a configurable static scan.
///
/// Used for unit tests and simulation until real drivers (MS-010).
#[derive(Debug)]
pub struct StubScanner {
    id: String,
    scanner_type: ScannerType,
    rate_hz: f64,
    scan: Option<ScanData>,
    health: SensorHealth,
}

impl StubScanner {
    /// Create a stub with no initial scan data.
    #[must_use]
    pub fn new(id: impl Into<String>, scanner_type: ScannerType, rate_hz: f64) -> Self {
        Self {
            id: id.into(),
            scanner_type,
            rate_hz,
            scan: None,
            health: SensorHealth::ok(0),
        }
    }

    /// Inject scan data AND reset health to `Ok` (for test setup).
    ///
    /// This is the appropriate call when simulating a fresh, successful
    /// sensor read: the scan is published and the health state is
    /// unconditionally re-initialised to `SensorHealth::ok(timestamp)`.
    ///
    /// If the test needs to preserve a previously injected degraded
    /// health state (e.g., to verify a `Stale` annotation survives a
    /// subsequent scan arrival), use [`update_scan`](Self::update_scan)
    /// instead — that variant only bumps the `last_update_ms` field.
    pub fn set_scan(&mut self, scan: ScanData) {
        let ts = scan.timestamp_ms();
        self.scan = Some(scan);
        self.health = SensorHealth::ok(ts);
    }

    /// Inject scan data while preserving the current `SensorStatus`.
    ///
    /// Only `last_update_ms` is refreshed from the incoming scan; the
    /// `status` and `error_count` fields are left intact. Use this when
    /// modelling a sensor that is still publishing data but whose health
    /// state was marked degraded by an out-of-band check (staleness
    /// monitor, self-test failure, etc.).
    pub fn update_scan(&mut self, scan: ScanData) {
        let ts = scan.timestamp_ms();
        self.scan = Some(scan);
        self.health.last_update_ms = ts;
    }

    /// Update health status (for test setup).
    pub fn set_health(&mut self, health: SensorHealth) {
        self.health = health;
    }

    /// Clear scan data (simulate sensor disconnection).
    pub fn clear(&mut self) {
        self.scan = None;
    }
}

impl DeviceInfo for StubScanner {
    fn device_id(&self) -> &str {
        &self.id
    }
    fn update_rate_hz(&self) -> f64 {
        self.rate_hz
    }
    fn health(&self) -> SensorHealth {
        self.health
    }
}

impl ScannerPort for StubScanner {
    fn scanner_type(&self) -> ScannerType {
        self.scanner_type
    }
    fn latest_scan(&self) -> Option<&ScanData> {
        self.scan.as_ref()
    }
}
