//! Stub vision sensor — used for unit tests and simulation until real
//! drivers (MS-010).

use crate::device_info::DeviceInfo;
use crate::error::ValidationError;
use crate::types::SensorHealth;

use super::port::VisionPort;
use super::types::{VisionCapability, VisionFrame};

/// Stub vision sensor — returns a configurable static frame.
#[derive(Debug)]
pub struct StubVision {
    id: String,
    capabilities: VisionCapability,
    rate_hz: f64,
    frame: Option<VisionFrame>,
    health: SensorHealth,
}

impl StubVision {
    /// Create a stub with no initial frame data.
    #[must_use]
    pub fn new(id: impl Into<String>, capabilities: VisionCapability, rate_hz: f64) -> Self {
        Self {
            id: id.into(),
            capabilities,
            rate_hz,
            frame: None,
            health: SensorHealth::ok(0),
        }
    }

    /// Inject a frame AND reset health to `Ok`.
    ///
    /// # Panics
    ///
    /// Panics in debug builds if `frame` fails
    /// [`VisionFrame::validate`]. Use [`try_set_frame`](Self::try_set_frame)
    /// to get a `Result` instead.
    pub fn set_frame(&mut self, frame: VisionFrame) {
        debug_assert!(
            frame.validate().is_ok(),
            "StubVision `{}`: frame failed validation: {:?}",
            self.id,
            frame.validate(),
        );
        self.health = SensorHealth::ok(frame.timestamp_ms());
        self.frame = Some(frame);
    }

    /// Fallible variant of [`set_frame`](Self::set_frame).
    ///
    /// # Errors
    ///
    /// Forwards any [`ValidationError`] raised by
    /// [`VisionFrame::validate`].
    pub fn try_set_frame(&mut self, frame: VisionFrame) -> Result<(), ValidationError> {
        frame.validate()?;
        self.health = SensorHealth::ok(frame.timestamp_ms());
        self.frame = Some(frame);
        Ok(())
    }

    /// Update health status (for test setup — simulate staleness / errors).
    pub fn set_health(&mut self, health: SensorHealth) {
        self.health = health;
    }

    /// Clear frame (simulate sensor disconnection).
    pub fn clear(&mut self) {
        self.frame = None;
    }
}

impl DeviceInfo for StubVision {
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

impl VisionPort for StubVision {
    fn capabilities(&self) -> VisionCapability {
        self.capabilities
    }
    fn latest_frame(&self) -> Option<&VisionFrame> {
        self.frame.as_ref()
    }
}
