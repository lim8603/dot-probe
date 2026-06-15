//! Stub IMU — used for unit tests and simulation until real drivers (MS-010).

use crate::device_info::DeviceInfo;
use crate::error::ValidationError;
use crate::types::SensorHealth;

use super::port::ImuPort;
use super::types::{ImuCapability, ImuData};

/// Stub IMU — returns configurable static readings.
///
/// Used for unit tests and simulation until real drivers (MS-010).
#[derive(Debug)]
pub struct StubImu {
    id: String,
    capabilities: ImuCapability,
    rate_hz: f64,
    reading: Option<ImuData>,
    health: SensorHealth,
}

impl StubImu {
    /// Create a 6-DOF stub (gyro + accel) with no initial data.
    #[must_use]
    pub fn new_6dof(id: impl Into<String>, rate_hz: f64) -> Self {
        Self {
            id: id.into(),
            capabilities: ImuCapability::GYROSCOPE | ImuCapability::ACCELEROMETER,
            rate_hz,
            reading: None,
            health: SensorHealth::ok(0),
        }
    }

    /// Create an AHRS stub (gyro + accel + orientation) with no initial data.
    #[must_use]
    pub fn new_ahrs(id: impl Into<String>, rate_hz: f64) -> Self {
        Self {
            id: id.into(),
            capabilities: ImuCapability::GYROSCOPE
                | ImuCapability::ACCELEROMETER
                | ImuCapability::ORIENTATION,
            rate_hz,
            reading: None,
            health: SensorHealth::ok(0),
        }
    }

    /// Create a 9-DOF stub (gyro + accel + magnetometer) with no initial data.
    #[must_use]
    pub fn new_9dof(id: impl Into<String>, rate_hz: f64) -> Self {
        Self {
            id: id.into(),
            capabilities: ImuCapability::GYROSCOPE
                | ImuCapability::ACCELEROMETER
                | ImuCapability::MAGNETOMETER,
            rate_hz,
            reading: None,
            health: SensorHealth::ok(0),
        }
    }

    /// Create a stub with custom capabilities.
    #[must_use]
    pub fn with_capabilities(
        id: impl Into<String>,
        capabilities: ImuCapability,
        rate_hz: f64,
    ) -> Self {
        Self {
            id: id.into(),
            capabilities,
            rate_hz,
            reading: None,
            health: SensorHealth::ok(0),
        }
    }

    /// Inject IMU reading (for test setup).
    ///
    /// # Panics
    ///
    /// Panics in debug builds if `reading` omits any field declared by the
    /// stub's configured capabilities. In release builds, the reading is
    /// stored as-is — callers that want the check in release should call
    /// [`try_set_reading`](Self::try_set_reading) instead.
    pub fn set_reading(&mut self, reading: ImuData) {
        debug_assert!(
            reading.validate_for_capabilities(self.capabilities).is_ok(),
            "StubImu `{}`: reading violates capability contract: {:?}",
            self.id,
            reading.validate_for_capabilities(self.capabilities),
        );
        self.health = SensorHealth::ok(reading.timestamp_ms);
        self.reading = Some(reading);
    }

    /// Fallible variant of [`set_reading`](Self::set_reading).
    ///
    /// Returns the capability contract violation as an error instead of
    /// panicking. Useful when driving the stub from external JSON fixtures.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError::MissingCapabilityField`] if `reading` omits
    /// any field declared by the stub's capabilities.
    pub fn try_set_reading(&mut self, reading: ImuData) -> Result<(), ValidationError> {
        reading.validate_for_capabilities(self.capabilities)?;
        self.health = SensorHealth::ok(reading.timestamp_ms);
        self.reading = Some(reading);
        Ok(())
    }

    /// Update health status (for test setup).
    pub fn set_health(&mut self, health: SensorHealth) {
        self.health = health;
    }

    /// Clear reading (simulate sensor disconnection).
    pub fn clear(&mut self) {
        self.reading = None;
    }
}

impl DeviceInfo for StubImu {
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

impl ImuPort for StubImu {
    fn capabilities(&self) -> ImuCapability {
        self.capabilities
    }
    fn latest_reading(&self) -> Option<&ImuData> {
        self.reading.as_ref()
    }
}
