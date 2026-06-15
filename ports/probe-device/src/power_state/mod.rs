//! Power State port — Layer 1 behavioral contract.
//!
//! Answers the system-level question **"SOC, charging, can I operate?"**
//!
//! Sources: BMS, Contactor, power management unit.
//!
//! Consumer: `RobotProcess` / `safety_thread` — `can_operate() == false`
//! blocks autonomous motion.
//!
//! See [`PowerStatePort`] for the trait contract and
//! [`StubPowerState`] for the test stub.

pub mod port;
pub mod stub;
pub mod types;

pub use port::PowerStatePort;
pub use stub::{StubPowerState, StubPowerStateNone};
pub use types::PowerStateCapability;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_info::DeviceInfo;
    use crate::types::SensorStatus;

    // ── PowerStateCapability ───────────────────────────────

    #[test]
    fn capability_empty_and_all() {
        let empty = PowerStateCapability::empty();
        assert_eq!(empty.bits(), 0);

        let all = PowerStateCapability::all();
        assert!(all.contains(PowerStateCapability::SOC_REPORTING));
        assert!(all.contains(PowerStateCapability::CHARGING_DETECTION));
        assert!(all.contains(PowerStateCapability::TEMPERATURE_AWARE));
    }

    #[test]
    fn capability_bitor() {
        let caps = PowerStateCapability::SOC_REPORTING | PowerStateCapability::CHARGING_DETECTION;
        assert!(caps.contains(PowerStateCapability::SOC_REPORTING));
        assert!(caps.contains(PowerStateCapability::CHARGING_DETECTION));
        assert!(!caps.contains(PowerStateCapability::TEMPERATURE_AWARE));
    }

    #[test]
    fn capability_bitand() {
        let a = PowerStateCapability::SOC_REPORTING | PowerStateCapability::TEMPERATURE_AWARE;
        let b = PowerStateCapability::SOC_REPORTING | PowerStateCapability::CHARGING_DETECTION;
        let intersection = a & b;
        assert!(intersection.contains(PowerStateCapability::SOC_REPORTING));
        assert!(!intersection.contains(PowerStateCapability::CHARGING_DETECTION));
        assert!(!intersection.contains(PowerStateCapability::TEMPERATURE_AWARE));
    }

    #[test]
    fn capability_not() {
        let caps = PowerStateCapability::SOC_REPORTING;
        let inverted = !caps;
        assert!(!inverted.contains(PowerStateCapability::SOC_REPORTING));
        assert!(inverted.contains(PowerStateCapability::CHARGING_DETECTION));
        assert!(inverted.contains(PowerStateCapability::TEMPERATURE_AWARE));
    }

    #[test]
    fn capability_sub() {
        let all = PowerStateCapability::all();
        let without = all - PowerStateCapability::TEMPERATURE_AWARE;
        assert!(without.contains(PowerStateCapability::SOC_REPORTING));
        assert!(without.contains(PowerStateCapability::CHARGING_DETECTION));
        assert!(!without.contains(PowerStateCapability::TEMPERATURE_AWARE));
    }

    #[test]
    fn capability_intersects() {
        let a = PowerStateCapability::SOC_REPORTING;
        let b = PowerStateCapability::SOC_REPORTING | PowerStateCapability::CHARGING_DETECTION;
        assert!(a.intersects(b));

        let c = PowerStateCapability::TEMPERATURE_AWARE;
        assert!(!a.intersects(c));
    }

    #[test]
    fn capability_union() {
        let a = PowerStateCapability::SOC_REPORTING;
        let b = PowerStateCapability::CHARGING_DETECTION;
        let u = a.union(b);
        assert!(u.contains(PowerStateCapability::SOC_REPORTING));
        assert!(u.contains(PowerStateCapability::CHARGING_DETECTION));
    }

    // ── StubPowerState ─────────────────────────────────────

    #[test]
    fn stub_initial_state() {
        let stub = StubPowerState::new(
            "bms-main",
            PowerStateCapability::SOC_REPORTING | PowerStateCapability::CHARGING_DETECTION,
            0.85,
            false,
            true,
        );
        assert_eq!(stub.device_id(), "bms-main");
        assert!((stub.soc() - 0.85).abs() < f32::EPSILON);
        assert!(!stub.is_charging());
        assert!(stub.can_operate());
        assert_eq!(stub.health().status, SensorStatus::Ok);
    }

    #[test]
    fn stub_set_soc() {
        let mut stub =
            StubPowerState::new("bms", PowerStateCapability::SOC_REPORTING, 1.0, false, true);
        assert!((stub.soc() - 1.0).abs() < f32::EPSILON);

        stub.set_soc(0.42);
        assert!((stub.soc() - 0.42).abs() < f32::EPSILON);

        // Boundary values.
        stub.set_soc(0.0);
        assert!(stub.soc().abs() < f32::EPSILON);

        stub.set_soc(1.0);
        assert!((stub.soc() - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn stub_set_charging() {
        let mut stub = StubPowerState::new(
            "bms",
            PowerStateCapability::CHARGING_DETECTION,
            0.5,
            false,
            true,
        );
        assert!(!stub.is_charging());

        stub.set_charging(true);
        assert!(stub.is_charging());

        stub.set_charging(false);
        assert!(!stub.is_charging());
    }

    #[test]
    fn stub_set_can_operate() {
        let mut stub = StubPowerState::new("bms", PowerStateCapability::all(), 0.5, false, true);
        assert!(stub.can_operate());

        stub.set_can_operate(false);
        assert!(!stub.can_operate());
    }

    #[test]
    fn stub_clear_resets_defaults() {
        let mut stub = StubPowerState::new("bms", PowerStateCapability::all(), 0.3, true, false);

        stub.clear();

        assert!((stub.soc() - 1.0).abs() < f32::EPSILON);
        assert!(!stub.is_charging());
        assert!(stub.can_operate());
    }

    #[test]
    fn stub_health_override() {
        let mut stub =
            StubPowerState::new("bms", PowerStateCapability::SOC_REPORTING, 0.5, false, true);
        assert_eq!(stub.health().status, SensorStatus::Ok);

        stub.set_health(crate::types::SensorHealth {
            status: SensorStatus::Error,
            last_update_ms: 200,
            error_count: 3,
        });
        assert_eq!(stub.health().status, SensorStatus::Error);
    }

    #[test]
    fn stub_device_info() {
        let stub = StubPowerState::new(
            "power-unit-1",
            PowerStateCapability::all(),
            0.9,
            false,
            true,
        );
        assert_eq!(stub.device_id(), "power-unit-1");
    }

    // ── StubPowerStateNone ─────────────────────────────────

    #[test]
    fn stub_none_defaults() {
        let stub = StubPowerStateNone::new("none");
        assert!((stub.soc() - 1.0).abs() < f32::EPSILON);
        assert!(!stub.is_charging());
        assert!(stub.can_operate());
        assert_eq!(stub.capabilities(), PowerStateCapability::empty());
        assert_eq!(stub.health().status, SensorStatus::Ok);
    }

    #[test]
    fn stub_none_device_info() {
        let stub = StubPowerStateNone::new("no-power");
        assert_eq!(stub.device_id(), "no-power");
    }

    // ── Trait object safety ────────────────────────────────

    #[test]
    fn trait_object_dispatches() {
        let stub = StubPowerState::new(
            "bms-1",
            PowerStateCapability::SOC_REPORTING,
            0.75,
            false,
            true,
        );
        let port: Box<dyn PowerStatePort> = Box::new(stub);
        assert!((port.soc() - 0.75).abs() < f32::EPSILON);
        assert!(port.can_operate());
        assert_eq!(port.device_id(), "bms-1");
    }

    #[test]
    fn trait_object_none_dispatches() {
        let stub = StubPowerStateNone::new("none");
        let port: Box<dyn PowerStatePort> = Box::new(stub);
        assert!((port.soc() - 1.0).abs() < f32::EPSILON);
        assert!(port.can_operate());
    }

    // ── DeviceInfo upcasting (edition 2024 trait upcasting) ──

    #[test]
    fn trait_upcast_to_device_info() {
        let stub = StubPowerState::new("bms-1", PowerStateCapability::all(), 0.5, false, true);
        let port: Box<dyn PowerStatePort> = Box::new(stub);
        let info: &dyn DeviceInfo = &*port;
        assert_eq!(info.device_id(), "bms-1");
    }
}
