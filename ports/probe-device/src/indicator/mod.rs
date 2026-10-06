//! Indicator port — Layer 1 behavioral contract.
//!
//! Answers the system-level question **"what should the robot display?"**
//!
//! This is the only Layer 1 **output (command) port**.
//!
//! See [`IndicatorPort`] for the trait contract and
//! [`StubIndicator`] for the test stub.

pub mod port;
pub mod stub;
pub mod types;

pub use port::IndicatorPort;
pub use stub::{StubIndicator, StubIndicatorNone};
pub use types::{IndicatorCapability, IndicatorMode};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_info::DeviceInfo;
    use crate::types::SensorStatus;

    // ── IndicatorMode ──────────────────────────────────────

    #[test]
    fn mode_display() {
        assert_eq!(IndicatorMode::Off.to_string(), "Off");
        assert_eq!(IndicatorMode::Idle.to_string(), "Idle");
        assert_eq!(IndicatorMode::Active.to_string(), "Active");
        assert_eq!(IndicatorMode::Warning.to_string(), "Warning");
        assert_eq!(IndicatorMode::Error.to_string(), "Error");
        assert_eq!(IndicatorMode::Emergency.to_string(), "Emergency");
        assert_eq!(IndicatorMode::Charging.to_string(), "Charging");
        assert_eq!(IndicatorMode::StartWarning.to_string(), "StartWarning");
        assert_eq!(IndicatorMode::Custom(42).to_string(), "Custom(42)");
    }

    #[test]
    fn mode_equality() {
        assert_eq!(IndicatorMode::Warning, IndicatorMode::Warning);
        assert_ne!(IndicatorMode::Warning, IndicatorMode::Error);
        assert_eq!(IndicatorMode::Custom(1), IndicatorMode::Custom(1));
        assert_ne!(IndicatorMode::Custom(1), IndicatorMode::Custom(2));
    }

    // ── IndicatorCapability ────────────────────────────────

    #[test]
    fn capability_empty_and_all() {
        let empty = IndicatorCapability::empty();
        assert_eq!(empty.bits(), 0);

        let all = IndicatorCapability::all();
        assert!(all.contains(IndicatorCapability::LAMP));
        assert!(all.contains(IndicatorCapability::BUZZER));
        assert!(all.contains(IndicatorCapability::DISPLAY));
    }

    #[test]
    fn capability_bitor() {
        let caps = IndicatorCapability::LAMP | IndicatorCapability::BUZZER;
        assert!(caps.contains(IndicatorCapability::LAMP));
        assert!(caps.contains(IndicatorCapability::BUZZER));
        assert!(!caps.contains(IndicatorCapability::DISPLAY));
    }

    #[test]
    fn capability_bitand() {
        let a = IndicatorCapability::LAMP | IndicatorCapability::DISPLAY;
        let b = IndicatorCapability::LAMP | IndicatorCapability::BUZZER;
        let intersection = a & b;
        assert!(intersection.contains(IndicatorCapability::LAMP));
        assert!(!intersection.contains(IndicatorCapability::DISPLAY));
    }

    #[test]
    fn capability_not() {
        let caps = IndicatorCapability::LAMP;
        let inverted = !caps;
        assert!(!inverted.contains(IndicatorCapability::LAMP));
        assert!(inverted.contains(IndicatorCapability::BUZZER));
        assert!(inverted.contains(IndicatorCapability::DISPLAY));
    }

    #[test]
    fn capability_sub() {
        let all = IndicatorCapability::all();
        let without = all - IndicatorCapability::BUZZER;
        assert!(without.contains(IndicatorCapability::LAMP));
        assert!(!without.contains(IndicatorCapability::BUZZER));
    }

    // ── StubIndicator ──────────────────────────────────────

    #[test]
    fn stub_initial_mode_is_off() {
        let stub = StubIndicator::new("lamp-1", IndicatorCapability::LAMP);
        assert_eq!(stub.current_mode(), IndicatorMode::Off);
        assert_eq!(stub.device_id(), "lamp-1");
        assert_eq!(stub.health().status, SensorStatus::Ok);
    }

    #[test]
    fn stub_set_mode_and_read_back() {
        let mut stub = StubIndicator::new(
            "lamp-1",
            IndicatorCapability::LAMP | IndicatorCapability::BUZZER,
        );
        stub.set_mode(IndicatorMode::Warning);
        assert_eq!(stub.current_mode(), IndicatorMode::Warning);

        stub.set_mode(IndicatorMode::Emergency);
        assert_eq!(stub.current_mode(), IndicatorMode::Emergency);
    }

    #[test]
    fn stub_set_mode_idempotent() {
        let mut stub = StubIndicator::new("lamp-1", IndicatorCapability::LAMP);
        stub.set_mode(IndicatorMode::Active);
        stub.set_mode(IndicatorMode::Active);
        assert_eq!(stub.current_mode(), IndicatorMode::Active);
    }

    #[test]
    fn stub_clear_resets_to_off() {
        let mut stub = StubIndicator::new("lamp-1", IndicatorCapability::LAMP);
        stub.set_mode(IndicatorMode::Error);
        assert_eq!(stub.current_mode(), IndicatorMode::Error);

        stub.clear();
        assert_eq!(stub.current_mode(), IndicatorMode::Off);
    }

    #[test]
    fn stub_health_override() {
        let mut stub = StubIndicator::new("lamp-1", IndicatorCapability::LAMP);
        stub.set_health(crate::types::SensorHealth {
            status: SensorStatus::Stale,
            last_update_ms: 100,
            error_count: 1,
        });
        assert_eq!(stub.health().status, SensorStatus::Stale);
    }

    // ── StubIndicatorNone ──────────────────────────────────

    #[test]
    fn stub_none_ignores_set_mode() {
        let mut stub = StubIndicatorNone::new("none");
        stub.set_mode(IndicatorMode::Emergency);
        assert_eq!(stub.current_mode(), IndicatorMode::Off);
        assert_eq!(stub.capabilities(), IndicatorCapability::empty());
    }

    // ── Trait object safety ────────────────────────────────

    #[test]
    fn trait_object_dispatches() {
        let stub = StubIndicator::new("lamp-1", IndicatorCapability::LAMP);
        let mut port: Box<dyn IndicatorPort> = Box::new(stub);
        port.set_mode(IndicatorMode::Charging);
        assert_eq!(port.current_mode(), IndicatorMode::Charging);
        assert_eq!(port.device_id(), "lamp-1");
    }

    #[test]
    fn trait_upcast_to_device_info() {
        let stub = StubIndicator::new("lamp-1", IndicatorCapability::LAMP);
        let port: Box<dyn IndicatorPort> = Box::new(stub);
        let info: &dyn DeviceInfo = &*port;
        assert_eq!(info.device_id(), "lamp-1");
    }
}
