//! Test stub implementations for [`PowerStatePort`].

use crate::device_info::DeviceInfo;
use crate::types::{SensorHealth, SensorStatus};

use super::port::PowerStatePort;
use super::types::PowerStateCapability;

// ── StubPowerState ─────────────────────────────────────────

/// Test stub for [`PowerStatePort`].
///
/// Allows injecting SOC, charging, and operation readiness for unit tests.
///
/// # Example
///
/// ```
/// use probe_device::power_state::{PowerStatePort, StubPowerState, PowerStateCapability};
///
/// let mut stub = StubPowerState::new(
///     "bms-main",
///     PowerStateCapability::SOC_REPORTING | PowerStateCapability::CHARGING_DETECTION,
///     0.85,   // SOC
///     false,  // not charging
///     true,   // can operate
/// );
///
/// assert!((stub.soc() - 0.85).abs() < f32::EPSILON);
/// assert!(!stub.is_charging());
/// assert!(stub.can_operate());
///
/// stub.set_soc(0.15);
/// stub.set_can_operate(false);
/// assert!(!stub.can_operate());
/// ```
#[derive(Debug)]
pub struct StubPowerState {
    id: String,
    capabilities: PowerStateCapability,
    rate_hz: f64,
    health: SensorHealth,
    soc: f32,
    charging: bool,
    can_operate: bool,
}

impl StubPowerState {
    /// Creates a new stub with the given initial state.
    ///
    /// # Panics (debug only)
    ///
    /// Panics if `soc` is outside `[0.0, 1.0]`.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        capabilities: PowerStateCapability,
        soc: f32,
        charging: bool,
        can_operate: bool,
    ) -> Self {
        debug_assert!(
            (0.0..=1.0).contains(&soc),
            "SOC must be in [0.0, 1.0], got {soc}"
        );
        Self {
            id: id.into(),
            capabilities,
            rate_hz: 1.0,
            health: SensorHealth {
                status: SensorStatus::Ok,
                last_update_ms: 0,
                error_count: 0,
            },
            soc,
            charging,
            can_operate,
        }
    }

    /// Sets the state-of-charge ratio.
    ///
    /// # Panics (debug only)
    ///
    /// Panics if `soc` is outside `[0.0, 1.0]`.
    pub fn set_soc(&mut self, soc: f32) {
        debug_assert!(
            (0.0..=1.0).contains(&soc),
            "SOC must be in [0.0, 1.0], got {soc}"
        );
        self.soc = soc;
    }

    /// Sets the charging state.
    pub fn set_charging(&mut self, charging: bool) {
        self.charging = charging;
    }

    /// Sets whether the power system permits operation.
    pub fn set_can_operate(&mut self, can_operate: bool) {
        self.can_operate = can_operate;
    }

    /// Overrides the health status reported by [`DeviceInfo::health`].
    pub fn set_health(&mut self, health: SensorHealth) {
        self.health = health;
    }

    /// Resets to default state: SOC `1.0`, not charging, can operate.
    pub fn clear(&mut self) {
        self.soc = 1.0;
        self.charging = false;
        self.can_operate = true;
    }
}

impl DeviceInfo for StubPowerState {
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

impl PowerStatePort for StubPowerState {
    fn capabilities(&self) -> PowerStateCapability {
        self.capabilities
    }

    fn soc(&self) -> f32 {
        self.soc
    }

    fn is_charging(&self) -> bool {
        self.charging
    }

    fn can_operate(&self) -> bool {
        self.can_operate
    }
}

// ── StubPowerStateNone ─────────────────────────────────────

/// Stub for test scenarios with no power management.
///
/// Returns safe defaults:
/// - `soc()` → `1.0` (full charge)
/// - `is_charging()` → `false`
/// - `can_operate()` → `true`
/// - `capabilities()` → empty
#[derive(Debug)]
pub struct StubPowerStateNone {
    id: String,
}

impl StubPowerStateNone {
    /// Creates a no-op power state stub.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self { id: id.into() }
    }
}

impl DeviceInfo for StubPowerStateNone {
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

impl PowerStatePort for StubPowerStateNone {
    fn capabilities(&self) -> PowerStateCapability {
        PowerStateCapability::empty()
    }

    fn soc(&self) -> f32 {
        1.0
    }

    fn is_charging(&self) -> bool {
        false
    }

    fn can_operate(&self) -> bool {
        true
    }
}
