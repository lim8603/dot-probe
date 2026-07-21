//! Common metadata trait shared by device-category Port traits.
//!
//! TASK-081A (MS-010 Phase 1) — unifies the `device_id()` /
//! `update_rate_hz()` / `health()` contract that is currently duplicated
//! across [`BmsPort`](crate::bms::BmsPort),
//! [`ContactorPort`](crate::contactor::ContactorPort), and
//! [`BrakePort`](crate::brake::BrakePort). Carries identity and
//! sensor-level health only — domain-specific capability types
//! (`BmsCapability`, `ContactorCapability`, `BrakeCapability`) stay on
//! the category Port because they share no common supertype.
//!
//! # Relationship to ADR-012 Layer 1
//!
//! ADR-012 defines Layer 1 *behavioural* contracts (`ProtectiveStopPort`,
//! `PowerStatePort`, `IdentificationPort`, ...). `DeviceInfo` is
//! orthogonal: every Port — Layer 1 behavioural or MS-010 Phase 1
//! read/command — inherits `DeviceInfo` to expose common metadata to
//! infrastructure (`DeviceManager`, `SensorUpdateTask`) without
//! requiring knowledge of the specific category.
//!
//! See ADR-006 (Robot Port Architecture), ADR-012 (2-Layer Device),
//! ADR-013 Amendment 2026-04-18 (slot module pattern).

use crate::types::SensorHealth;

/// Cumulative lifetime counters for predictive maintenance.
///
/// TASK-089 (MS-010) — aggregated by the runtime's `MaintenanceTask` and
/// persisted to the robot-local store (`SQLite`). These are **monotonic
/// lifetime aggregates**, distinct from
/// [`SensorHealth::error_count`](crate::types::SensorHealth::error_count),
/// which tracks only the *recent* freshness-error count reset on recovery.
///
/// A device that does not track maintenance data reports
/// [`MaintenanceCounters::ZERO`] (the [`DeviceInfo::maintenance`] default).
/// `#[non_exhaustive]`: semver-stable ports API (ADR-019 §4) — drivers
/// construct via [`new`](Self::new) / [`ZERO`](Self::ZERO).
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct MaintenanceCounters {
    /// Total powered-on / operating hours over the device's lifetime.
    pub total_hours: f64,
    /// Completed actuation cycles (lift raise/lower, gripper grasp,
    /// contactor close, etc.) — `0` for devices with no cyclic action.
    pub cycle_count: u64,
    /// Cumulative lifetime error / fault count.
    pub error_count: u64,
}

impl MaintenanceCounters {
    /// All-zero counters — the baseline for a freshly commissioned device
    /// and the [`DeviceInfo::maintenance`] default.
    pub const ZERO: Self = Self {
        total_hours: 0.0,
        cycle_count: 0,
        error_count: 0,
    };

    /// Full counters — the construction path for drivers that track
    /// maintenance data.
    #[must_use]
    pub const fn new(total_hours: f64, cycle_count: u64, error_count: u64) -> Self {
        Self {
            total_hours,
            cycle_count,
            error_count,
        }
    }
}

impl Default for MaintenanceCounters {
    fn default() -> Self {
        Self::ZERO
    }
}

/// Common metadata contract shared by all device-category Port traits.
///
/// Implementations expose identity, nominal update rate, and sensor-level
/// health so that infrastructure components (device managers, sensor
/// update tasks, health aggregators) can interact with any device
/// through `&dyn DeviceInfo` without knowing its specific category.
///
/// # Contract
///
/// - `device_id()` MUST return a stable, non-empty identifier unique
///   within the host robot's device set. Drivers typically derive it
///   from hardware serial or configuration id.
/// - `update_rate_hz()` reports the *nominal* publish rate for the
///   device's primary telemetry; a stub with no cached telemetry MAY
///   return `0.0`.
/// - `health()` reflects sensor-level freshness and error state,
///   distinct from domain-level protection flags carried inside
///   telemetry frames.
/// - `maintenance()` reports cumulative lifetime counters for predictive
///   maintenance; the default returns [`MaintenanceCounters::ZERO`] so
///   only devices that track wear need override it.
pub trait DeviceInfo: Send + Sync {
    /// Unique device identifier (e.g., `"bms_main"`,
    /// `"contactor_bank_main"`, `"brake_main"`).
    fn device_id(&self) -> &str;

    /// Nominal telemetry update rate in Hz.
    fn update_rate_hz(&self) -> f64;

    /// Current health/freshness status (sensor-level — distinct from
    /// domain-level protection flags reported inside telemetry frames).
    fn health(&self) -> SensorHealth;

    /// Cumulative lifetime maintenance counters (TASK-089).
    ///
    /// The default returns [`MaintenanceCounters::ZERO`]; devices that
    /// track operating hours / actuation cycles / lifetime errors override
    /// this so the runtime's `MaintenanceTask` can persist them.
    fn maintenance(&self) -> MaintenanceCounters {
        MaintenanceCounters::ZERO
    }
}

#[cfg(test)]
mod tests {
    use super::DeviceInfo;

    use crate::bms::{BmsCapability, StubBms};
    use crate::brake::{BrakeCapability, StubBrake, StubBrakeNone};
    use crate::contactor::{ContactorCapability, ContactorId, StubContactorBank};
    use crate::types::{SensorHealth, SensorStatus};

    #[test]
    fn device_info_is_object_safe() {
        let stub = StubBms::new("bms_main", BmsCapability::empty(), 12, 10.0);
        let info: &dyn DeviceInfo = &stub;
        assert_eq!(info.device_id(), "bms_main");
    }

    #[test]
    fn stub_bms_implements_device_info() {
        let stub = StubBms::new("bms_main", BmsCapability::empty(), 12, 10.0);
        let info: &dyn DeviceInfo = &stub;
        assert_eq!(info.device_id(), "bms_main");
        assert!((info.update_rate_hz() - 10.0).abs() < f64::EPSILON);
        assert_eq!(info.health().status, SensorStatus::Ok);
    }

    #[test]
    fn stub_contactor_implements_device_info() {
        let stub = StubContactorBank::new(
            "contactor_bank_main",
            ContactorCapability::empty(),
            vec![ContactorId::Main],
            50.0,
        );
        let info: &dyn DeviceInfo = &stub;
        assert_eq!(info.device_id(), "contactor_bank_main");
        assert!((info.update_rate_hz() - 50.0).abs() < f64::EPSILON);
        assert_eq!(info.health().status, SensorStatus::Ok);
    }

    #[test]
    fn stub_brake_implements_device_info() {
        let stub = StubBrake::new("brake_main", BrakeCapability::empty(), Vec::new(), 100.0);
        let info: &dyn DeviceInfo = &stub;
        assert_eq!(info.device_id(), "brake_main");
        assert!((info.update_rate_hz() - 100.0).abs() < f64::EPSILON);
        assert_eq!(info.health().status, SensorStatus::Ok);
    }

    #[test]
    fn stub_brake_none_implements_device_info() {
        let stub = StubBrakeNone::new("brake_none");
        let info: &dyn DeviceInfo = &stub;
        assert_eq!(info.device_id(), "brake_none");
        assert!(info.update_rate_hz().abs() < f64::EPSILON);
        assert_eq!(info.health().status, SensorStatus::Ok);
    }

    #[test]
    fn port_trait_upcasts_to_device_info() {
        let stub = StubBms::new("bms_up", BmsCapability::empty(), 12, 5.0);
        let port: Box<dyn crate::bms::BmsPort> = Box::new(stub);
        let info: &dyn DeviceInfo = port.as_ref();
        assert_eq!(info.device_id(), "bms_up");
        assert!((info.update_rate_hz() - 5.0).abs() < f64::EPSILON);
    }

    #[test]
    fn heterogeneous_device_info_collection() {
        let bms = StubBms::new("bms_het", BmsCapability::empty(), 12, 10.0);
        let contactor = StubContactorBank::new(
            "contactor_het",
            ContactorCapability::empty(),
            vec![ContactorId::Main],
            50.0,
        );
        let brake = StubBrake::new("brake_het", BrakeCapability::empty(), Vec::new(), 100.0);

        let devices: Vec<&dyn DeviceInfo> = vec![&bms, &contactor, &brake];
        let ids: Vec<&str> = devices.iter().map(|d| d.device_id()).collect();
        assert_eq!(ids, vec!["bms_het", "contactor_het", "brake_het"]);

        let total_rate: f64 = devices.iter().map(|d| d.update_rate_hz()).sum();
        assert!((total_rate - 160.0).abs() < f64::EPSILON);

        assert!(
            devices
                .iter()
                .all(|d| d.health().status == SensorStatus::Ok)
        );
    }

    #[test]
    fn maintenance_default_is_zero() {
        // Stubs that don't override `maintenance()` report ZERO.
        let stub = StubBms::new("bms_main", BmsCapability::empty(), 12, 10.0);
        let info: &dyn DeviceInfo = &stub;
        assert_eq!(info.maintenance(), super::MaintenanceCounters::ZERO);
        assert_eq!(
            super::MaintenanceCounters::default(),
            super::MaintenanceCounters::ZERO
        );
    }

    #[test]
    fn maintenance_counters_fields() {
        let c = super::MaintenanceCounters {
            total_hours: 12.5,
            cycle_count: 3,
            error_count: 1,
        };
        assert!((c.total_hours - 12.5).abs() < f64::EPSILON);
        assert_eq!(c.cycle_count, 3);
        assert_eq!(c.error_count, 1);
        assert_ne!(c, super::MaintenanceCounters::ZERO);
    }

    #[test]
    fn device_info_health_reflects_stub_override() {
        let mut stub = StubBms::new("bms_degraded", BmsCapability::empty(), 12, 10.0);
        stub.set_health(SensorHealth {
            status: SensorStatus::Stale,
            last_update_ms: 42,
            error_count: 3,
        });
        let info: &dyn DeviceInfo = &stub;
        assert_eq!(info.health().status, SensorStatus::Stale);
        assert_eq!(info.health().error_count, 3);
    }
}
