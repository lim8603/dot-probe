//! Protective Stop port — Layer 1 behavioral contract.
//!
//! Answers the system-level question **"do I need to stop?"**
//!
//! Sources: E-Stop relay/button, safety scanners, bumpers, contact strips.
//!
//! Contract for consumers: any source returning `true` triggers a
//! protective stop.
//!
//! See [`ProtectiveStopPort`] for the trait contract and
//! [`StubProtectiveStop`] for the test stub.

pub mod port;
pub mod stub;
pub mod types;

pub use port::{DEFAULT_SELF_TEST_DEADLINE, ProtectiveStopPort};
pub use stub::{StubProtectiveStop, StubProtectiveStopNone};
pub use types::{ProtectiveStopCapability, SafetyZone, SelfTest};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_info::DeviceInfo;
    use crate::types::SensorStatus;

    // ── SafetyZone ─────────────────────────────────────────

    #[test]
    fn safety_zone_display() {
        assert_eq!(
            SafetyZone::HardwareProtective.to_string(),
            "HardwareProtective"
        );
        assert_eq!(
            SafetyZone::SoftwareProtective.to_string(),
            "SoftwareProtective"
        );
        assert_eq!(SafetyZone::Warning.to_string(), "Warning");
        assert_eq!(SafetyZone::Custom(3).to_string(), "Custom(3)");
    }

    #[test]
    fn safety_zone_equality_and_hash() {
        use std::collections::HashSet;
        let mut set = HashSet::new();
        set.insert(SafetyZone::HardwareProtective);
        set.insert(SafetyZone::SoftwareProtective);
        set.insert(SafetyZone::Warning);
        set.insert(SafetyZone::Custom(0));
        set.insert(SafetyZone::Custom(1));
        assert_eq!(set.len(), 5);

        // Duplicate insertion.
        set.insert(SafetyZone::SoftwareProtective);
        assert_eq!(set.len(), 5);
    }

    #[test]
    fn safety_zone_clone_copy() {
        let zone = SafetyZone::HardwareProtective;
        let cloned = zone;
        assert_eq!(zone, cloned);
    }

    /// Urgency ordering: `HardwareProtective` (most urgent) < `SoftwareProtective`
    /// < `Warning` < `Custom(0)` < `Custom(1)` < ...
    #[test]
    fn safety_zone_ord_urgency_order() {
        assert!(SafetyZone::HardwareProtective < SafetyZone::SoftwareProtective);
        assert!(SafetyZone::SoftwareProtective < SafetyZone::Warning);
        assert!(SafetyZone::Warning < SafetyZone::Custom(0));
        assert!(SafetyZone::Custom(0) < SafetyZone::Custom(1));
        assert!(SafetyZone::Custom(254) < SafetyZone::Custom(255));
    }

    /// `min()` picks the most critical violated zone.
    #[test]
    fn safety_zone_min_picks_most_urgent() {
        let violated = vec![
            SafetyZone::Warning,
            SafetyZone::Custom(5),
            SafetyZone::SoftwareProtective,
        ];
        assert_eq!(
            violated.into_iter().min(),
            Some(SafetyZone::SoftwareProtective)
        );

        let with_hw = vec![
            SafetyZone::SoftwareProtective,
            SafetyZone::HardwareProtective,
            SafetyZone::Warning,
        ];
        assert_eq!(
            with_hw.into_iter().min(),
            Some(SafetyZone::HardwareProtective)
        );
    }

    // ── ProtectiveStopCapability ───────────────────────────

    #[test]
    fn capability_empty_and_all() {
        let empty = ProtectiveStopCapability::empty();
        assert_eq!(empty.bits(), 0);
        assert!(!empty.contains(ProtectiveStopCapability::E_STOP));

        let all = ProtectiveStopCapability::all();
        assert!(all.contains(ProtectiveStopCapability::E_STOP));
        assert!(all.contains(ProtectiveStopCapability::ZONE_MONITORING));
        assert!(all.contains(ProtectiveStopCapability::MUTING));
    }

    #[test]
    fn capability_bitor() {
        let caps = ProtectiveStopCapability::E_STOP | ProtectiveStopCapability::ZONE_MONITORING;
        assert!(caps.contains(ProtectiveStopCapability::E_STOP));
        assert!(caps.contains(ProtectiveStopCapability::ZONE_MONITORING));
        assert!(!caps.contains(ProtectiveStopCapability::MUTING));
    }

    #[test]
    fn capability_bitand() {
        let a = ProtectiveStopCapability::E_STOP | ProtectiveStopCapability::MUTING;
        let b = ProtectiveStopCapability::E_STOP | ProtectiveStopCapability::ZONE_MONITORING;
        let intersection = a & b;
        assert!(intersection.contains(ProtectiveStopCapability::E_STOP));
        assert!(!intersection.contains(ProtectiveStopCapability::ZONE_MONITORING));
        assert!(!intersection.contains(ProtectiveStopCapability::MUTING));
    }

    #[test]
    fn capability_not() {
        let caps = ProtectiveStopCapability::E_STOP;
        let inverted = !caps;
        assert!(!inverted.contains(ProtectiveStopCapability::E_STOP));
        assert!(inverted.contains(ProtectiveStopCapability::ZONE_MONITORING));
        assert!(inverted.contains(ProtectiveStopCapability::MUTING));
    }

    #[test]
    fn capability_sub() {
        let all = ProtectiveStopCapability::all();
        let without_muting = all - ProtectiveStopCapability::MUTING;
        assert!(without_muting.contains(ProtectiveStopCapability::E_STOP));
        assert!(without_muting.contains(ProtectiveStopCapability::ZONE_MONITORING));
        assert!(!without_muting.contains(ProtectiveStopCapability::MUTING));
    }

    #[test]
    fn capability_intersects() {
        let a = ProtectiveStopCapability::E_STOP;
        let b = ProtectiveStopCapability::E_STOP | ProtectiveStopCapability::ZONE_MONITORING;
        assert!(a.intersects(b));

        let c = ProtectiveStopCapability::MUTING;
        assert!(!a.intersects(c));
    }

    #[test]
    fn capability_union() {
        let a = ProtectiveStopCapability::E_STOP;
        let b = ProtectiveStopCapability::ZONE_MONITORING;
        let u = a.union(b);
        assert!(u.contains(ProtectiveStopCapability::E_STOP));
        assert!(u.contains(ProtectiveStopCapability::ZONE_MONITORING));
    }

    // ── StubProtectiveStop ─────────────────────────────────

    #[test]
    fn stub_initial_state() {
        let stub = StubProtectiveStop::new(
            "estop-1",
            ProtectiveStopCapability::E_STOP | ProtectiveStopCapability::ZONE_MONITORING,
        );
        assert_eq!(stub.device_id(), "estop-1");
        assert!(!stub.emergency_stop_active());
        assert!(!stub.is_zone_violated(SafetyZone::HardwareProtective));
        assert!(!stub.is_zone_violated(SafetyZone::SoftwareProtective));
        assert!(!stub.is_zone_violated(SafetyZone::Warning));
        assert!(!stub.is_zone_violated(SafetyZone::Custom(0)));
        assert_eq!(stub.health().status, SensorStatus::Ok);
    }

    #[test]
    fn stub_emergency_stop_toggle() {
        let mut stub = StubProtectiveStop::new("estop-1", ProtectiveStopCapability::E_STOP);
        assert!(!stub.emergency_stop_active());

        stub.set_emergency_stop(true);
        assert!(stub.emergency_stop_active());

        stub.set_emergency_stop(false);
        assert!(!stub.emergency_stop_active());
    }

    #[test]
    fn stub_zone_violation() {
        let mut stub = StubProtectiveStop::new(
            "scanner-1",
            ProtectiveStopCapability::E_STOP | ProtectiveStopCapability::ZONE_MONITORING,
        );

        stub.set_zone_violated(SafetyZone::SoftwareProtective, true);
        assert!(stub.is_zone_violated(SafetyZone::SoftwareProtective));
        assert!(!stub.is_zone_violated(SafetyZone::HardwareProtective));

        stub.set_zone_violated(SafetyZone::HardwareProtective, true);
        assert!(stub.is_zone_violated(SafetyZone::HardwareProtective));

        // Clear software zone.
        stub.set_zone_violated(SafetyZone::SoftwareProtective, false);
        assert!(!stub.is_zone_violated(SafetyZone::SoftwareProtective));
        assert!(stub.is_zone_violated(SafetyZone::HardwareProtective));
    }

    #[test]
    fn stub_custom_zone() {
        let mut stub =
            StubProtectiveStop::new("scanner-1", ProtectiveStopCapability::ZONE_MONITORING);

        stub.set_zone_violated(SafetyZone::Custom(42), true);
        assert!(stub.is_zone_violated(SafetyZone::Custom(42)));
        assert!(!stub.is_zone_violated(SafetyZone::Custom(43)));
    }

    #[test]
    fn stub_clear_resets_all() {
        let mut stub = StubProtectiveStop::new(
            "estop-1",
            ProtectiveStopCapability::E_STOP | ProtectiveStopCapability::ZONE_MONITORING,
        );

        stub.set_emergency_stop(true);
        stub.set_zone_violated(SafetyZone::HardwareProtective, true);

        stub.clear();

        assert!(!stub.emergency_stop_active());
        assert!(!stub.is_zone_violated(SafetyZone::HardwareProtective));
    }

    #[test]
    fn stub_health_override() {
        let mut stub = StubProtectiveStop::new("estop-1", ProtectiveStopCapability::E_STOP);
        assert_eq!(stub.health().status, SensorStatus::Ok);

        stub.set_health(crate::types::SensorHealth {
            status: SensorStatus::Stale,
            last_update_ms: 100,
            error_count: 1,
        });
        assert_eq!(stub.health().status, SensorStatus::Stale);
    }

    #[test]
    fn stub_device_info() {
        let stub = StubProtectiveStop::new("estop-front", ProtectiveStopCapability::E_STOP);
        assert_eq!(stub.device_id(), "estop-front");
    }

    // ── StubProtectiveStopNone ─────────────────────────────

    #[test]
    fn stub_none_always_safe() {
        let stub = StubProtectiveStopNone::new("none");
        assert!(!stub.emergency_stop_active());
        assert!(!stub.is_zone_violated(SafetyZone::HardwareProtective));
        assert!(!stub.is_zone_violated(SafetyZone::SoftwareProtective));
        assert!(!stub.is_zone_violated(SafetyZone::Warning));
        assert!(!stub.is_zone_violated(SafetyZone::Custom(255)));
        assert_eq!(stub.capabilities(), ProtectiveStopCapability::empty());
        assert_eq!(stub.health().status, SensorStatus::Ok);
    }

    #[test]
    fn stub_none_device_info() {
        let stub = StubProtectiveStopNone::new("no-estop");
        assert_eq!(stub.device_id(), "no-estop");
    }

    // ── Trait object safety ────────────────────────────────

    #[test]
    fn trait_object_dispatches() {
        let stub = StubProtectiveStop::new(
            "scanner-1",
            ProtectiveStopCapability::E_STOP | ProtectiveStopCapability::ZONE_MONITORING,
        );
        let port: Box<dyn ProtectiveStopPort> = Box::new(stub);
        assert!(!port.emergency_stop_active());
        assert!(!port.is_zone_violated(SafetyZone::SoftwareProtective));
        assert_eq!(port.device_id(), "scanner-1");
    }

    #[test]
    fn trait_object_none_dispatches() {
        let stub = StubProtectiveStopNone::new("none");
        let port: Box<dyn ProtectiveStopPort> = Box::new(stub);
        assert!(!port.emergency_stop_active());
        assert_eq!(port.capabilities(), ProtectiveStopCapability::empty());
    }

    // ── DeviceInfo upcasting (edition 2024 trait upcasting) ──

    #[test]
    fn trait_upcast_to_device_info() {
        let stub = StubProtectiveStop::new("estop-1", ProtectiveStopCapability::E_STOP);
        let port: Box<dyn ProtectiveStopPort> = Box::new(stub);
        let info: &dyn DeviceInfo = &*port;
        assert_eq!(info.device_id(), "estop-1");
    }
}
