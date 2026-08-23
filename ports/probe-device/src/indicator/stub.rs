//! Test stub implementations for [`IndicatorPort`].

use std::sync::Mutex;

use crate::device_info::DeviceInfo;
use crate::types::{SensorHealth, SensorStatus};

use super::port::IndicatorPort;
use super::types::{IndicatorCapability, IndicatorMode};

// ── StubIndicator ──────────────────────────────────────────

/// Test stub for [`IndicatorPort`].
///
/// `set_mode()` stores the mode via interior mutability (Mutex).
/// `current_mode()` returns whatever was last set.
#[derive(Debug)]
pub struct StubIndicator {
    id: String,
    capabilities: IndicatorCapability,
    rate_hz: f64,
    health: SensorHealth,
    mode: Mutex<IndicatorMode>,
}

#[expect(
    clippy::expect_used,
    reason = "simulation stub: a poisoned mutex means another thread panicked holding it, and the port methods here are infallible or return domain errors that do not describe a poisoned lock. Real device drivers get no such allowance — that is the point of the gate. RSK-014 (3) / TASK-140"
)]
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
            mode: Mutex::new(IndicatorMode::Off),
        }
    }

    /// Overrides the health status reported by [`DeviceInfo::health`].
    pub fn set_health(&mut self, health: SensorHealth) {
        self.health = health;
    }

    /// Resets mode to `Off`.
    ///
    /// # Panics
    ///
    /// Panics if the internal mutex is poisoned.
    pub fn clear(&mut self) {
        *self.mode.get_mut().expect("mutex poisoned") = IndicatorMode::Off;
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

#[expect(
    clippy::expect_used,
    reason = "simulation stub: a poisoned mutex means another thread panicked holding it, and the port methods here are infallible or return domain errors that do not describe a poisoned lock. Real device drivers get no such allowance — that is the point of the gate. RSK-014 (3) / TASK-140"
)]
impl IndicatorPort for StubIndicator {
    fn capabilities(&self) -> IndicatorCapability {
        self.capabilities
    }

    fn set_mode(&self, mode: IndicatorMode) {
        *self.mode.lock().expect("mutex poisoned") = mode;
    }

    fn current_mode(&self) -> IndicatorMode {
        *self.mode.lock().expect("mutex poisoned")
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

    fn set_mode(&self, _mode: IndicatorMode) {
        // No hardware — silently ignore.
    }

    fn current_mode(&self) -> IndicatorMode {
        IndicatorMode::Off
    }
}
