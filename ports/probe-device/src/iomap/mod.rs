//! `IoMap` (`SoftPLC` / `ModbusTCP` / `EtherCAT` / `Hilscher`) Port — trait + types + stub.
//!
//! Layer 1 behavioural contract per ADR-012. The `IoMap` slot is an
//! "infrastructure" port: it exposes a flat `signal_name → value` snapshot
//! that higher-level behavioural ports (`ProtectiveStopPort`,
//! `IndicatorPort`) can consume as a driver when their hardware happens to
//! be wired through a fieldbus.
//!
//! # Quick start
//!
//! ```ignore
//! use probe_device::iomap::{IoMapCapability, IoMapPort, IoSignalValue, StubIoMap};
//!
//! let caps = IoMapCapability::DIGITAL_IN | IoMapCapability::ANALOG_IN;
//! let mut iomap = StubIoMap::new("softplc_main", caps, 100.0);
//! iomap.insert_signal("bumper_front", IoSignalValue::Bool(false));
//! assert_eq!(
//!     iomap.latest_map().unwrap().get("bumper_front"),
//!     Some(&IoSignalValue::Bool(false)),
//! );
//! ```

pub mod port;
pub mod stub;
pub mod types;

pub use port::IoMapPort;
pub use stub::StubIoMap;
pub use types::{IoMap, IoMapCapability, IoSignalValue};

// ── Tests ─────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_info::DeviceInfo;
    use crate::error::ValidationError;
    use crate::types::{SensorHealth, SensorStatus};

    // ── IoSignalValue ─────────────────────────────────────────────────

    #[test]
    fn signal_value_kind_name() {
        assert_eq!(IoSignalValue::Bool(true).kind_name(), "Bool");
        assert_eq!(IoSignalValue::U16(0).kind_name(), "U16");
        assert_eq!(IoSignalValue::U32(0).kind_name(), "U32");
        assert_eq!(IoSignalValue::I32(-1).kind_name(), "I32");
        assert_eq!(IoSignalValue::F32(1.0).kind_name(), "F32");
    }

    #[test]
    fn signal_value_try_accessors_match_variant() {
        assert_eq!(IoSignalValue::Bool(true).try_as_bool(), Some(true));
        assert_eq!(IoSignalValue::Bool(true).try_as_u16(), None);
        assert_eq!(IoSignalValue::U16(42).try_as_u16(), Some(42));
        assert_eq!(IoSignalValue::U32(1_000).try_as_u32(), Some(1_000));
        assert_eq!(IoSignalValue::I32(-7).try_as_i32(), Some(-7));
        assert_eq!(IoSignalValue::F32(1.5).try_as_f32(), Some(1.5));
    }

    #[test]
    fn signal_value_as_bool_returns_inner_bool() {
        assert!(IoSignalValue::Bool(true).as_bool());
        assert!(!IoSignalValue::Bool(false).as_bool());
    }

    #[test]
    #[should_panic(expected = "expected Bool")]
    fn signal_value_as_bool_panics_on_wrong_variant() {
        let _ = IoSignalValue::U16(0).as_bool();
    }

    #[test]
    #[expect(
        clippy::float_cmp,
        reason = "1.5 is exactly representable; as_f32 round-trips the stored value"
    )]
    fn signal_value_as_numeric_accessors_return_inner() {
        assert_eq!(IoSignalValue::U16(42).as_u16(), 42);
        assert_eq!(IoSignalValue::U32(1_000).as_u32(), 1_000);
        assert_eq!(IoSignalValue::I32(-7).as_i32(), -7);
        assert_eq!(IoSignalValue::F32(1.5).as_f32(), 1.5);
    }

    #[test]
    #[should_panic(expected = "expected U16")]
    fn signal_value_as_u16_panics_on_wrong_variant() {
        let _ = IoSignalValue::Bool(true).as_u16();
    }

    // ── IoMap ─────────────────────────────────────────────────────────

    #[test]
    fn iomap_new_is_empty() {
        let m = IoMap::new(100);
        assert!(m.is_empty());
        assert_eq!(m.len(), 0);
        assert_eq!(m.timestamp_ms, 100);
    }

    #[test]
    fn iomap_insert_and_get() {
        let mut m = IoMap::new(0);
        m.insert("bumper_front", IoSignalValue::Bool(true));
        m.insert("encoder_count", IoSignalValue::I32(1_234));
        assert_eq!(m.len(), 2);
        assert_eq!(m.get("bumper_front"), Some(&IoSignalValue::Bool(true)),);
        assert_eq!(m.get("encoder_count"), Some(&IoSignalValue::I32(1_234)),);
        assert_eq!(m.get("nonexistent"), None);
    }

    #[test]
    fn iomap_insert_overwrites_existing() {
        let mut m = IoMap::new(0);
        m.insert("lamp", IoSignalValue::Bool(false));
        m.insert("lamp", IoSignalValue::Bool(true));
        assert_eq!(m.len(), 1);
        assert_eq!(m.get("lamp"), Some(&IoSignalValue::Bool(true)));
    }

    #[test]
    fn iomap_validate_ok_for_well_formed() {
        let mut m = IoMap::new(0);
        m.insert("sig_a", IoSignalValue::Bool(true));
        assert_eq!(m.validate(), Ok(()));
    }

    #[test]
    fn iomap_validate_rejects_empty_key() {
        let mut m = IoMap::new(0);
        m.insert("", IoSignalValue::Bool(true));
        assert_eq!(m.validate(), Err(ValidationError::IoMapEmptySignalKey));
    }

    #[test]
    fn iomap_default_is_empty() {
        let m = IoMap::default();
        assert!(m.is_empty());
        assert_eq!(m.timestamp_ms, 0);
    }

    // ── IoMapCapability ───────────────────────────────────────────────

    #[test]
    fn iomap_capability_empty_and_all() {
        assert!(!IoMapCapability::empty().contains(IoMapCapability::DIGITAL_IN));
        assert!(IoMapCapability::all().contains(IoMapCapability::ATOMIC_BLOCK_READ));
        assert_eq!(
            IoMapCapability::all().bits().count_ones(),
            5,
            "5 declared flags",
        );
    }

    #[test]
    fn iomap_capability_bitwise_ops() {
        let in_only = IoMapCapability::DIGITAL_IN | IoMapCapability::ANALOG_IN;
        assert!(in_only.contains(IoMapCapability::DIGITAL_IN));
        assert!(!in_only.contains(IoMapCapability::DIGITAL_OUT));
        assert!(in_only.intersects(IoMapCapability::ANALOG_IN));
    }

    #[test]
    fn iomap_capability_not_masks_to_declared_bits() {
        let none = !IoMapCapability::all();
        assert_eq!(none.bits(), 0);
        let without_out = !(IoMapCapability::DIGITAL_OUT | IoMapCapability::ANALOG_OUT);
        let expected = IoMapCapability::DIGITAL_IN
            | IoMapCapability::ANALOG_IN
            | IoMapCapability::ATOMIC_BLOCK_READ;
        assert_eq!(without_out, expected);
    }

    #[test]
    fn iomap_capability_subtraction() {
        let all = IoMapCapability::all();
        let read_only = all - IoMapCapability::DIGITAL_OUT - IoMapCapability::ANALOG_OUT;
        assert!(read_only.contains(IoMapCapability::DIGITAL_IN));
        assert!(!read_only.contains(IoMapCapability::DIGITAL_OUT));
    }

    #[test]
    fn iomap_capability_no_overlap_in_bits() {
        let flags = [
            IoMapCapability::DIGITAL_IN,
            IoMapCapability::DIGITAL_OUT,
            IoMapCapability::ANALOG_IN,
            IoMapCapability::ANALOG_OUT,
            IoMapCapability::ATOMIC_BLOCK_READ,
        ];
        for (i, &a) in flags.iter().enumerate() {
            assert_eq!(a.bits().count_ones(), 1, "flag {i} is not a single bit");
            for &b in &flags[i + 1..] {
                assert_eq!((a & b).bits(), 0, "flags overlap");
            }
        }
    }

    // ── StubIoMap ─────────────────────────────────────────────────────

    #[test]
    fn stub_initial_state() {
        let caps = IoMapCapability::DIGITAL_IN | IoMapCapability::ANALOG_IN;
        let iomap = StubIoMap::new("softplc_main", caps, 100.0);
        assert_eq!(iomap.device_id(), "softplc_main");
        assert!((iomap.update_rate_hz() - 100.0).abs() < f64::EPSILON);
        assert!(iomap.latest_map().is_none());
        assert_eq!(iomap.health().status, SensorStatus::Ok);
    }

    #[test]
    fn stub_insert_signal_creates_map_lazily() {
        let mut iomap = StubIoMap::new("plc", IoMapCapability::DIGITAL_IN, 100.0);
        assert!(iomap.latest_map().is_none());
        iomap.insert_signal("bumper_front", IoSignalValue::Bool(false));
        assert!(iomap.latest_map().is_some());
        assert_eq!(
            iomap.latest_map().unwrap().get("bumper_front"),
            Some(&IoSignalValue::Bool(false)),
        );
    }

    #[test]
    fn stub_set_timestamp_refreshes_health() {
        let mut iomap = StubIoMap::new("plc", IoMapCapability::DIGITAL_IN, 100.0);
        iomap.insert_signal("sig", IoSignalValue::Bool(true));
        iomap.set_timestamp(5_000);
        assert_eq!(iomap.latest_map().unwrap().timestamp_ms, 5_000);
        assert_eq!(iomap.health().last_update_ms, 5_000);
    }

    #[test]
    fn stub_try_set_map_accepts_well_formed() {
        let mut iomap = StubIoMap::new("plc", IoMapCapability::DIGITAL_IN, 100.0);
        let mut m = IoMap::new(1_000);
        m.insert("sig", IoSignalValue::Bool(true));
        assert!(iomap.try_set_map(m).is_ok());
        assert_eq!(iomap.health().last_update_ms, 1_000);
    }

    #[test]
    fn stub_try_set_map_rejects_empty_key() {
        let mut iomap = StubIoMap::new("plc", IoMapCapability::DIGITAL_IN, 100.0);
        let mut bad = IoMap::new(1_000);
        bad.insert("", IoSignalValue::Bool(true));
        assert!(iomap.try_set_map(bad).is_err());
        assert!(iomap.latest_map().is_none());
    }

    #[test]
    fn stub_try_set_map_rejects_timestamp_regression() {
        let mut iomap = StubIoMap::new("plc", IoMapCapability::DIGITAL_IN, 100.0);
        iomap.try_set_map(IoMap::new(1_000)).unwrap();
        assert_eq!(
            iomap.try_set_map(IoMap::new(500)),
            Err(ValidationError::TimestampRegression {
                published_ms: 1_000,
                incoming_ms: 500
            })
        );
        assert_eq!(iomap.latest_map().unwrap().timestamp_ms, 1_000);
        assert_eq!(iomap.health().last_update_ms, 1_000);
        // Equal timestamps are non-decreasing.
        assert!(iomap.try_set_map(IoMap::new(1_000)).is_ok());
    }

    #[test]
    #[should_panic(expected = "timestamp regression")]
    fn stub_set_timestamp_panics_on_regression_in_debug() {
        let mut iomap = StubIoMap::new("plc", IoMapCapability::DIGITAL_IN, 100.0);
        iomap.insert_signal("sig", IoSignalValue::Bool(true));
        iomap.set_timestamp(1_000);
        iomap.set_timestamp(500);
    }

    #[test]
    fn stub_clear_drops_map() {
        let mut iomap = StubIoMap::new("plc", IoMapCapability::DIGITAL_IN, 100.0);
        iomap.insert_signal("sig", IoSignalValue::Bool(true));
        iomap.clear();
        assert!(iomap.latest_map().is_none());
    }

    #[test]
    fn stub_health_override() {
        let mut iomap = StubIoMap::new("plc", IoMapCapability::DIGITAL_IN, 100.0);
        let err = SensorHealth {
            status: SensorStatus::Error,
            last_update_ms: 0,
            error_count: 4,
        };
        iomap.set_health(err);
        assert_eq!(iomap.health().status, SensorStatus::Error);
        assert_eq!(iomap.health().error_count, 4);
    }

    #[test]
    #[should_panic(expected = "failed validation")]
    fn stub_set_map_panics_on_invalid_in_debug() {
        let mut iomap = StubIoMap::new("plc", IoMapCapability::DIGITAL_IN, 100.0);
        let mut bad = IoMap::new(0);
        bad.insert("", IoSignalValue::Bool(true));
        iomap.set_map(bad);
    }

    #[test]
    fn iomap_port_trait_object_safe() {
        let caps = IoMapCapability::DIGITAL_IN | IoMapCapability::ANALOG_IN;
        let iomap: Box<dyn IoMapPort> = Box::new(StubIoMap::new("dyn", caps, 100.0));
        assert_eq!(iomap.device_id(), "dyn");
        assert!(iomap.capabilities().contains(IoMapCapability::DIGITAL_IN));
    }
}
