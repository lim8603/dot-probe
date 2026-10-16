//! Layer 1 behavioral port: Payload sensor.
//!
//! Answers **"is there a payload where this sensor looks?"** — a sensor of the
//! robot's that tells, ahead of a transfer at equipment that gives no signals,
//! whether the port holds a payload: from the entry node before the robot goes in
//! (a distance sensor, a camera, a scanner at the fork's tip), or once the fork is
//! in and before it lifts (a switch at the fork's root, the depth it went in).
//! Which of the two a sensor serves, the robot's model says. See ADR-085.

use crate::device_info::DeviceInfo;
use crate::types::{SensorHealth, SensorStatus};

/// Layer 1 behavioral port for a payload sensor.
///
/// # Contract
///
/// `payload()` is what the last cycle read: `Some(true)` for a payload there,
/// `Some(false)` for none, `None` before the first read or when the reading cannot
/// tell, which the robot takes as no reading.
pub trait PayloadSensorPort: DeviceInfo {
    fn payload(&self) -> Option<bool>;
}

/// Test stub for [`PayloadSensorPort`]: the reading is set by the test.
#[derive(Debug)]
pub struct StubPayloadSensor {
    id: String,
    payload: Option<bool>,
}

impl StubPayloadSensor {
    /// A sensor reading `payload`.
    #[must_use]
    pub fn new(id: impl Into<String>, payload: Option<bool>) -> Self {
        Self {
            id: id.into(),
            payload,
        }
    }

    /// Changes what it reads.
    pub fn set_payload(&mut self, payload: Option<bool>) {
        self.payload = payload;
    }
}

impl DeviceInfo for StubPayloadSensor {
    fn device_id(&self) -> &str {
        &self.id
    }

    fn update_rate_hz(&self) -> f64 {
        20.0
    }

    fn health(&self) -> SensorHealth {
        SensorHealth {
            status: SensorStatus::Ok,
            last_update_ms: 0,
            error_count: 0,
        }
    }
}

impl PayloadSensorPort for StubPayloadSensor {
    fn payload(&self) -> Option<bool> {
        self.payload
    }
}
