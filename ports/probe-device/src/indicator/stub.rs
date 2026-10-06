//! Test stub implementations for [`IndicatorPort`].

use crate::device_info::DeviceInfo;
use crate::types::{SensorHealth, SensorStatus};

use super::port::IndicatorPort;
use super::types::{IndicatorCapability, IndicatorMode};

// ── StubIndicator ──────────────────────────────────────────

/// Test stub for [`IndicatorPort`].
///
/// `set_mode()` stores the mode; `current_mode()` returns whatever was last set.
#[derive(Debug)]
pub struct StubIndicator {
    id: String,
    capabilities: IndicatorCapability,
    rate_hz: f64,
    health: SensorHealth,
    mode: IndicatorMode,
}

impl StubIndicator {
    /// Creates a new stub. Initial mode: `Off`.
    #[must_use]
    pub fn new(id: impl Into<String>, capabilities: IndicatorCapability) -> Self {
        Self {
            id: id.into(),
            capabilities,
            rate_hz: 1.0,
            health: SensorHealth {
                status: SensorStatus::Ok,
                last_update_ms: 0,
                error_count: 0,
            },
            mode: IndicatorMode::Off,
        }
    }

    /// Overrides the health status reported by [`DeviceInfo::health`].
    pub fn set_health(&mut self, health: SensorHealth) {
        self.health = health;
    }

    /// Resets mode to `Off`.
    pub fn clear(&mut self) {
        self.mode = IndicatorMode::Off;
    }
}

impl DeviceInfo for StubIndicator {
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

impl IndicatorPort for StubIndicator {
    fn capabilities(&self) -> IndicatorCapability {
        self.capabilities
    }

    fn set_mode(&mut self, mode: IndicatorMode) {
        self.mode = mode;
    }

    fn current_mode(&self) -> IndicatorMode {
        self.mode
    }
}

// ── StubIndicatorNone ──────────────────────────────────────

/// Stub for robots with no indicator hardware installed.
///
/// - `set_mode()` → ignored
/// - `current_mode()` → always `Off`
/// - `capabilities()` → empty
#[derive(Debug)]
pub struct StubIndicatorNone {
    id: String,
}

impl StubIndicatorNone {
    /// Creates a no-op indicator stub.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self { id: id.into() }
    }
}

impl DeviceInfo for StubIndicatorNone {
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

impl IndicatorPort for StubIndicatorNone {
    fn capabilities(&self) -> IndicatorCapability {
        IndicatorCapability::empty()
    }

    fn set_mode(&mut self, _mode: IndicatorMode) {
        // No hardware — silently ignore.
    }

    fn current_mode(&self) -> IndicatorMode {
        IndicatorMode::Off
    }
}
