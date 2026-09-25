//! Stub `IoMap` port for unit tests and simulation.

use crate::device_info::DeviceInfo;
use crate::error::{ValidationError, ensure_non_decreasing};
use crate::types::SensorHealth;

use super::port::IoMapPort;
use super::types::{IoMap, IoMapCapability, IoSignalValue};

/// Stub `IoMap` port — holds a configurable signal snapshot.
#[derive(Debug)]
pub struct StubIoMap {
    id: String,
    capabilities: IoMapCapability,
    rate_hz: f64,
    map: Option<IoMap>,
    health: SensorHealth,
}

impl StubIoMap {
    /// Create a stub with no initial map.
    #[must_use]
    pub fn new(id: impl Into<String>, capabilities: IoMapCapability, rate_hz: f64) -> Self {
        Self {
            id: id.into(),
            capabilities,
            rate_hz,
            map: None,
            health: SensorHealth::ok(0),
        }
    }

    /// Insert or overwrite a single signal in the current snapshot.
    ///
    /// Creates a fresh snapshot at `timestamp_ms = 0` if none exists;
    /// preserves the existing snapshot timestamp otherwise. Use
    /// [`set_timestamp`](Self::set_timestamp) when the test needs an
    /// explicit timestamp.
    pub fn insert_signal(&mut self, key: impl Into<String>, value: IoSignalValue) {
        let map = self.map.get_or_insert_with(|| IoMap::new(0));
        map.insert(key, value);
    }

    fn published_ms(&self) -> Option<u64> {
        self.map.as_ref().map(|m| m.timestamp_ms)
    }

    /// Replace the snapshot timestamp (and reset health to `Ok` with
    /// the new timestamp). Useful for modelling periodic publishes in
    /// tests.
    ///
    /// # Panics
    ///
    /// Panics in debug builds if `timestamp_ms` is older than the
    /// snapshot's current timestamp.
    pub fn set_timestamp(&mut self, timestamp_ms: u64) {
        debug_assert!(
            ensure_non_decreasing(self.published_ms(), timestamp_ms).is_ok(),
            "StubIoMap `{}`: timestamp regression: {:?}",
            self.id,
            ensure_non_decreasing(self.published_ms(), timestamp_ms),
        );
        if let Some(map) = self.map.as_mut() {
            map.timestamp_ms = timestamp_ms;
            self.health = SensorHealth::ok(timestamp_ms);
        }
    }

    /// Inject a complete map AND reset health to `Ok`.
    ///
    /// # Panics
    ///
    /// Panics in debug builds if `map` fails [`IoMap::validate`] or is
    /// older than the published snapshot.
    pub fn set_map(&mut self, map: IoMap) {
        debug_assert!(
            map.validate().is_ok(),
            "StubIoMap `{}`: map failed validation: {:?}",
            self.id,
            map.validate(),
        );
        debug_assert!(
            ensure_non_decreasing(self.published_ms(), map.timestamp_ms).is_ok(),
            "StubIoMap `{}`: timestamp regression: {:?}",
            self.id,
            ensure_non_decreasing(self.published_ms(), map.timestamp_ms),
        );
        self.health = SensorHealth::ok(map.timestamp_ms);
        self.map = Some(map);
    }

    /// Fallible variant of [`set_map`](Self::set_map).
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError::IoMapEmptySignalKey`] when any key is
    /// empty, or [`ValidationError::TimestampRegression`] when the map is
    /// older than the published snapshot.
    pub fn try_set_map(&mut self, map: IoMap) -> Result<(), ValidationError> {
        map.validate()?;
        ensure_non_decreasing(self.published_ms(), map.timestamp_ms)?;
        self.health = SensorHealth::ok(map.timestamp_ms);
        self.map = Some(map);
        Ok(())
    }

    /// Override health status (for test setup).
    pub fn set_health(&mut self, health: SensorHealth) {
        self.health = health;
    }

    /// Clear the map (simulate disconnection).
    pub fn clear(&mut self) {
        self.map = None;
    }
}

impl DeviceInfo for StubIoMap {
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

impl IoMapPort for StubIoMap {
    fn capabilities(&self) -> IoMapCapability {
        self.capabilities
    }
    fn latest_map(&self) -> Option<&IoMap> {
        self.map.as_ref()
    }
}
