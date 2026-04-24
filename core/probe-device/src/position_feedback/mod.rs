//! Position Feedback port — Layer 1 behavioral contract.
//!
//! Answers the system-level question **"what is the position/angle?"**
//!
//! Sources: absolute encoders, inclinometers, linear encoders.
//!
//! See [`PositionFeedbackPort`] for the trait contract and
//! [`StubPositionFeedback`] for the test stub.

pub mod port;
pub mod stub;
pub mod types;

pub use port::PositionFeedbackPort;
pub use stub::{StubPositionFeedback, StubPositionFeedbackNone};
pub use types::PositionFeedbackCapability;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_info::DeviceInfo;
    use crate::types::SensorStatus;

    // ── PositionFeedbackCapability ─────────────────────────

    #[test]
    fn capability_empty_and_all() {
        let empty = PositionFeedbackCapability::empty();
        assert_eq!(empty.bits(), 0);

        let all = PositionFeedbackCapability::all();
        assert!(all.contains(PositionFeedbackCapability::ABSOLUTE));
        assert!(all.contains(PositionFeedbackCapability::MULTI_TURN));
        assert!(all.contains(PositionFeedbackCapability::HOMING_REQUIRED));
    }

    #[test]
    fn capability_bitor() {
        let caps = PositionFeedbackCapability::ABSOLUTE | PositionFeedbackCapability::MULTI_TURN;
        assert!(caps.contains(PositionFeedbackCapability::ABSOLUTE));
        assert!(caps.contains(PositionFeedbackCapability::MULTI_TURN));
        assert!(!caps.contains(PositionFeedbackCapability::HOMING_REQUIRED));
    }

    #[test]
    fn capability_bitand() {
        let a = PositionFeedbackCapability::ABSOLUTE | PositionFeedbackCapability::HOMING_REQUIRED;
        let b = PositionFeedbackCapability::ABSOLUTE | PositionFeedbackCapability::MULTI_TURN;
        let intersection = a & b;
        assert!(intersection.contains(PositionFeedbackCapability::ABSOLUTE));
        assert!(!intersection.contains(PositionFeedbackCapability::HOMING_REQUIRED));
    }

    #[test]
    fn capability_not() {
        let caps = PositionFeedbackCapability::ABSOLUTE;
        let inverted = !caps;
        assert!(!inverted.contains(PositionFeedbackCapability::ABSOLUTE));
        assert!(inverted.contains(PositionFeedbackCapability::MULTI_TURN));
        assert!(inverted.contains(PositionFeedbackCapability::HOMING_REQUIRED));
    }

    #[test]
    fn capability_sub() {
        let all = PositionFeedbackCapability::all();
        let without = all - PositionFeedbackCapability::HOMING_REQUIRED;
        assert!(without.contains(PositionFeedbackCapability::ABSOLUTE));
        assert!(!without.contains(PositionFeedbackCapability::HOMING_REQUIRED));
    }

    // ── StubPositionFeedback ───────────────────────────────

    #[test]
    fn stub_initial_state() {
        let stub = StubPositionFeedback::new(
            "encoder-1",
            PositionFeedbackCapability::ABSOLUTE,
            1.57,
            true,
        );
        assert_eq!(stub.device_id(), "encoder-1");
        assert!((stub.position() - 1.57).abs() < f64::EPSILON);
        assert!(stub.is_valid());
        assert_eq!(stub.health().status, SensorStatus::Ok);
    }

    #[test]
    fn stub_set_position() {
        let mut stub =
            StubPositionFeedback::new("encoder-1", PositionFeedbackCapability::ABSOLUTE, 0.0, true);
        stub.set_position(2.72);
        assert!((stub.position() - 2.72).abs() < f64::EPSILON);
    }

    #[test]
    fn stub_set_valid() {
        let mut stub = StubPositionFeedback::new(
            "encoder-1",
            PositionFeedbackCapability::HOMING_REQUIRED,
            0.0,
            false,
        );
        assert!(!stub.is_valid());

        stub.set_valid(true);
        assert!(stub.is_valid());
    }

    #[test]
    fn stub_clear_resets() {
        let mut stub =
            StubPositionFeedback::new("encoder-1", PositionFeedbackCapability::ABSOLUTE, 2.0, true);
        stub.clear();
        assert!((stub.position()).abs() < f64::EPSILON);
        assert!(!stub.is_valid());
    }

    #[test]
    fn stub_health_override() {
        let mut stub =
            StubPositionFeedback::new("encoder-1", PositionFeedbackCapability::ABSOLUTE, 0.0, true);
        stub.set_health(crate::types::SensorHealth {
            status: SensorStatus::Error,
            last_update_ms: 300,
            error_count: 2,
        });
        assert_eq!(stub.health().status, SensorStatus::Error);
    }

    // ── StubPositionFeedbackNone ───────────────────────────

    #[test]
    fn stub_none_defaults() {
        let stub = StubPositionFeedbackNone::new("none");
        assert!((stub.position()).abs() < f64::EPSILON);
        assert!(!stub.is_valid());
        assert_eq!(stub.capabilities(), PositionFeedbackCapability::empty());
        assert_eq!(stub.health().status, SensorStatus::Ok);
    }

    // ── Trait object safety ────────────────────────────────

    #[test]
    fn trait_object_dispatches() {
        let stub =
            StubPositionFeedback::new("encoder-1", PositionFeedbackCapability::ABSOLUTE, 0.5, true);
        let port: Box<dyn PositionFeedbackPort> = Box::new(stub);
        assert!((port.position() - 0.5).abs() < f64::EPSILON);
        assert!(port.is_valid());
        assert_eq!(port.device_id(), "encoder-1");
    }

    #[test]
    fn trait_upcast_to_device_info() {
        let stub =
            StubPositionFeedback::new("encoder-1", PositionFeedbackCapability::ABSOLUTE, 0.0, true);
        let port: Box<dyn PositionFeedbackPort> = Box::new(stub);
        let info: &dyn DeviceInfo = &*port;
        assert_eq!(info.device_id(), "encoder-1");
    }
}
