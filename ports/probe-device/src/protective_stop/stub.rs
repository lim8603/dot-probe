//! Test stub implementations for [`ProtectiveStopPort`].

use std::collections::HashSet;

use crate::device_info::DeviceInfo;
use crate::types::{SensorHealth, SensorStatus};

use super::port::ProtectiveStopPort;
use super::types::{ProtectiveStopCapability, SafetyZone, SelfTest};

// ── StubProtectiveStop ─────────────────────────────────────

/// Test stub for [`ProtectiveStopPort`].
///
/// Allows injecting E-Stop state and per-zone violation state for unit
/// tests.
///
/// # Example
///
/// ```
/// use probe_device::protective_stop::{
///     ProtectiveStopPort, StubProtectiveStop, ProtectiveStopCapability, SafetyZone,
/// };
///
/// let mut stub = StubProtectiveStop::new(
///     "estop-front",
///     ProtectiveStopCapability::E_STOP | ProtectiveStopCapability::ZONE_MONITORING,
/// );
///
/// assert!(!stub.emergency_stop_active());
///
/// stub.set_emergency_stop(true);
/// assert!(stub.emergency_stop_active());
///
/// stub.set_zone_violated(SafetyZone::HardwareProtective, true);
/// assert!(stub.is_zone_violated(SafetyZone::HardwareProtective));
/// ```
#[derive(Debug)]
pub struct StubProtectiveStop {
    id: String,
    capabilities: ProtectiveStopCapability,
    rate_hz: f64,
    health: SensorHealth,
    e_stop_active: bool,
    violated_zones: HashSet<SafetyZone>,
    warning_fields: Option<u16>,
    selected_set: Option<u8>,
    active_set: Option<u8>,
    confirms_sets: bool,
    speed_tripped: bool,
    self_test: SelfTest,
}

impl StubProtectiveStop {
    /// Creates a new stub with the given id and capabilities.
    ///
    /// Initial state: E-Stop inactive, no zones violated, health `Ok`.
    #[must_use]
    pub fn new(id: impl Into<String>, capabilities: ProtectiveStopCapability) -> Self {
        Self {
            id: id.into(),
            capabilities,
            rate_hz: 10.0,
            health: SensorHealth {
                status: SensorStatus::Ok,
                last_update_ms: 0,
                error_count: 0,
            },
            e_stop_active: false,
            violated_zones: HashSet::new(),
            warning_fields: None,
            selected_set: None,
            active_set: None,
            confirms_sets: true,
            speed_tripped: false,
            self_test: SelfTest::NotReported,
        }
    }

    /// Sets the breached warning fields, bit `i` for field `i + 1`, in place of the
    /// single [`SafetyZone::Warning`] zone.
    pub fn set_warning_fields(&mut self, bits: u16) {
        self.warning_fields = Some(bits);
    }

    /// Sets the E-Stop active state.
    pub fn set_emergency_stop(&mut self, active: bool) {
        self.e_stop_active = active;
    }

    /// Sets whether a specific zone is violated.
    pub fn set_zone_violated(&mut self, zone: SafetyZone, violated: bool) {
        if violated {
            self.violated_zones.insert(zone);
        } else {
            self.violated_zones.remove(&zone);
        }
    }

    /// Overrides the health status reported by [`DeviceInfo::health`].
    pub fn set_health(&mut self, health: SensorHealth) {
        self.health = health;
    }

    /// Resets to initial state: E-Stop inactive, no zones or warning fields violated.
    /// The field set stays as it was.
    pub fn clear(&mut self) {
        self.e_stop_active = false;
        self.violated_zones.clear();
        self.warning_fields = None;
    }
}

impl DeviceInfo for StubProtectiveStop {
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

impl ProtectiveStopPort for StubProtectiveStop {
    fn capabilities(&self) -> ProtectiveStopCapability {
        self.capabilities
    }

    fn emergency_stop_active(&self) -> bool {
        self.e_stop_active
    }

    fn is_zone_violated(&self, zone: SafetyZone) -> bool {
        self.violated_zones.contains(&zone)
    }

    fn warning_fields_violated(&self) -> u16 {
        self.warning_fields
            .unwrap_or_else(|| u16::from(self.is_zone_violated(SafetyZone::Warning)))
    }

    fn active_field_set(&self) -> Option<u8> {
        self.active_set
    }

    fn speed_monitor_tripped(&self) -> bool {
        self.speed_tripped
    }

    fn self_test(&self) -> SelfTest {
        self.self_test
    }

    fn select_field_set(&mut self, set: u8) {
        if !self
            .capabilities
            .contains(ProtectiveStopCapability::FIELD_SETS)
        {
            return;
        }
        self.selected_set = Some(set);
        if self.confirms_sets {
            self.active_set = Some(set);
        }
    }
}
