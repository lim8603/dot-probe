//! Stub scanner for unit tests and simulation.

use crate::device_info::DeviceInfo;
use crate::error::{ValidationError, ensure_non_decreasing};
use crate::types::SensorHealth;

use super::port::ScannerPort;
use super::types::{ScanData, ScannerType};

/// Stub 2D scanner — returns a configurable static scan.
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
    ///
    /// # Panics
    ///
    /// Panics in debug builds if `scan` fails [`ScanData::validate`] or is
    /// older than the published scan. Use
    /// [`try_set_scan`](Self::try_set_scan) to get a `Result` instead.
    pub fn set_scan(&mut self, scan: ScanData) {
        self.debug_assert_publishable(&scan);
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
    ///
    /// # Panics
    ///
    /// Panics in debug builds under the same conditions as
    /// [`set_scan`](Self::set_scan).
    pub fn update_scan(&mut self, scan: ScanData) {
        self.debug_assert_publishable(&scan);
        let ts = scan.timestamp_ms();
        self.scan = Some(scan);
        self.health.last_update_ms = ts;
    }

    /// Fallible variant of [`set_scan`](Self::set_scan).
    ///
    /// # Errors
    ///
    /// Forwards any [`ValidationError`] raised by [`ScanData::validate`],
    /// and returns [`ValidationError::TimestampRegression`] when the scan
    /// is older than the published one. Nothing is stored on error.
    pub fn try_set_scan(&mut self, scan: ScanData) -> Result<(), ValidationError> {
        scan.validate()?;
        ensure_non_decreasing(self.published_ms(), scan.timestamp_ms())?;
        self.set_scan(scan);
        Ok(())
    }

    fn published_ms(&self) -> Option<u64> {
        self.scan.as_ref().map(ScanData::timestamp_ms)
    }

    fn debug_assert_publishable(&self, scan: &ScanData) {
        debug_assert!(
            scan.validate().is_ok(),
            "StubScanner `{}`: scan failed validation: {:?}",
            self.id,
            scan.validate(),
        );
        debug_assert!(
            ensure_non_decreasing(self.published_ms(), scan.timestamp_ms()).is_ok(),
            "StubScanner `{}`: timestamp regression: {:?}",
            self.id,
            ensure_non_decreasing(self.published_ms(), scan.timestamp_ms()),
        );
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
