//! Test stub implementations for [`PositionFeedbackPort`].

use crate::device_info::DeviceInfo;
use crate::types::{SensorHealth, SensorStatus};

use super::port::PositionFeedbackPort;
use super::types::PositionFeedbackCapability;

// ── StubPositionFeedback ───────────────────────────────────

/// Test stub for [`PositionFeedbackPort`].
///
/// Allows injecting position values for unit tests.
#[derive(Debug)]
pub struct StubPositionFeedback {
    id: String,
    capabilities: PositionFeedbackCapability,
    rate_hz: f64,
    health: SensorHealth,
    position: f64,
    valid: bool,
}

impl StubPositionFeedback {
    /// Creates a new stub with the given initial state.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        capabilities: PositionFeedbackCapability,
        position: f64,
        valid: bool,
    ) -> Self {
        Self {
            id: id.into(),
            capabilities,
            rate_hz: 100.0,
            health: SensorHealth {
                status: SensorStatus::Ok,
                last_update_ms: 0,
                error_count: 0,
            },
            position,
            valid,
        }
    }

    /// Sets the position value.
    pub fn set_position(&mut self, position: f64) {
        self.position = position;
    }

    /// Sets the validity flag.
    pub fn set_valid(&mut self, valid: bool) {
        self.valid = valid;
    }

    /// Overrides the health status reported by [`DeviceInfo::health`].
    pub fn set_health(&mut self, health: SensorHealth) {
        self.health = health;
    }

    /// Resets to default: position `0.0`, invalid.
    pub fn clear(&mut self) {
        self.position = 0.0;
        self.valid = false;
    }
}

impl DeviceInfo for StubPositionFeedback {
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

impl PositionFeedbackPort for StubPositionFeedback {
    fn capabilities(&self) -> PositionFeedbackCapability {
        self.capabilities
    }

    fn position(&self) -> f64 {
        self.position
    }

    fn is_valid(&self) -> bool {
        self.valid
    }
}

// ── StubPositionFeedbackNone ───────────────────────────────

/// Stub for robots with no position feedback hardware installed.
///
/// - `position()` → `0.0`
/// - `is_valid()` → `false`
/// - `capabilities()` → empty
#[derive(Debug)]
pub struct StubPositionFeedbackNone {
    id: String,
}

impl StubPositionFeedbackNone {
    /// Creates a no-op position feedback stub.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self { id: id.into() }
    }
}

impl DeviceInfo for StubPositionFeedbackNone {
    fn device_id(&self) -> &str {
        &self.id
    }

    fn update_rate_hz(&self) -> f64 {
        0.0
    }

    fn health(&self) -> SensorHealth {
        SensorHealth {
            status: SensorStatus::Ok,
            last_update_ms: 0,
            error_count: 0,
        }
    }
}

impl PositionFeedbackPort for StubPositionFeedbackNone {
    fn capabilities(&self) -> PositionFeedbackCapability {
        PositionFeedbackCapability::empty()
    }

    fn position(&self) -> f64 {
        0.0
    }

    fn is_valid(&self) -> bool {
        false
    }
}
