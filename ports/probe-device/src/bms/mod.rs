//! BMS (Battery Management System) Port — Layer 1 trait + types + stub.
//!
//! # Quick start
//!
//! ```ignore
//! use probe_device::bms::{BmsPort, BmsCapability, StubBms};
//!
//! let caps = BmsCapability::SOC_REPORTING | BmsCapability::CELL_VOLTAGE;
//! let mut bms = StubBms::new("bms_main", caps, 12, 10.0);
//! let frame = StubBms::idle_frame(caps, 12, 3.7, 0);
//! bms.try_set_telemetry(frame).unwrap();
//!
//! let t = bms.latest_telemetry().unwrap();
//! assert_eq!(t.cell_voltages_v.len(), 12);
//! ```

pub mod port;
pub mod stub;
pub mod types;

pub use port::BmsPort;
pub use stub::StubBms;
pub use types::{
    BmsCapability, BmsProtectionFlags, BmsTelemetry, ChargeState, TEMPERATURE_MAX_C,
    TEMPERATURE_MIN_C,
};

// ── Tests ─────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_info::DeviceInfo;
    use crate::error::ValidationError;
    use crate::types::{SensorHealth, SensorStatus};

    // ── Helpers ───────────────────────────────────────────────────────

    fn full_caps() -> BmsCapability {
        BmsCapability::CELL_VOLTAGE
            | BmsCapability::CELL_TEMPERATURE
            | BmsCapability::PACK_TEMPERATURE
            | BmsCapability::SOC_REPORTING
            | BmsCapability::SOH_REPORTING
    }

    fn well_formed_frame() -> BmsTelemetry {
        StubBms::idle_frame(full_caps(), 12, 3.7, 1_000)
    }

    // ── ChargeState ───────────────────────────────────────────────────

    #[test]
    fn charge_state_active_classification() {
        assert!(!ChargeState::Idle.is_active());
        assert!(!ChargeState::Fault.is_active());
        for s in [
            ChargeState::Charging,
            ChargeState::Discharging,
            ChargeState::Balancing,
            ChargeState::PreCharging,
        ] {
            assert!(s.is_active(), "{s:?} should be active");
        }
    }

    #[test]
    fn charge_state_fault_classification() {
        assert!(ChargeState::Fault.is_fault());
        for s in [
            ChargeState::Idle,
            ChargeState::Charging,
            ChargeState::Discharging,
            ChargeState::Balancing,
            ChargeState::PreCharging,
        ] {
            assert!(!s.is_fault());
        }
    }

    #[test]
    fn charge_state_motion_permission() {
        assert!(ChargeState::Idle.allows_motion());
        assert!(ChargeState::Discharging.allows_motion());
        for s in [
            ChargeState::Charging,
            ChargeState::Balancing,
            ChargeState::PreCharging,
            ChargeState::Fault,
        ] {
            assert!(!s.allows_motion(), "{s:?} should NOT allow motion");
        }
    }

    #[test]
    fn charge_state_self_transition_always_allowed() {
        for s in [
            ChargeState::Idle,
            ChargeState::Charging,
            ChargeState::Discharging,
            ChargeState::Balancing,
            ChargeState::PreCharging,
            ChargeState::Fault,
        ] {
            assert!(s.can_transition_to(s), "{s:?} self-transition rejected");
        }
    }

    #[test]
    fn charge_state_any_state_can_trip_to_fault() {
        for s in [
            ChargeState::Idle,
            ChargeState::Charging,
            ChargeState::Discharging,
            ChargeState::Balancing,
            ChargeState::PreCharging,
        ] {
            assert!(
                s.can_transition_to(ChargeState::Fault),
                "{s:?} → Fault must be allowed",
            );
        }
    }

    #[test]
    fn charge_state_recovery_from_fault_via_idle_only() {
        assert!(ChargeState::Fault.can_transition_to(ChargeState::Idle));
        assert!(!ChargeState::Fault.can_transition_to(ChargeState::Charging));
        assert!(!ChargeState::Fault.can_transition_to(ChargeState::Discharging));
        assert!(!ChargeState::Fault.can_transition_to(ChargeState::Balancing));
        assert!(!ChargeState::Fault.can_transition_to(ChargeState::PreCharging));
    }

    #[test]
    fn charge_state_idle_branches() {
        assert!(ChargeState::Idle.can_transition_to(ChargeState::Charging));
        assert!(ChargeState::Idle.can_transition_to(ChargeState::Discharging));
        assert!(ChargeState::Idle.can_transition_to(ChargeState::PreCharging));
        // Idle cannot jump straight to Balancing — must pass through Charging.
        assert!(!ChargeState::Idle.can_transition_to(ChargeState::Balancing));
    }

    #[test]
    fn charge_state_charging_to_balancing_or_idle() {
        assert!(ChargeState::Charging.can_transition_to(ChargeState::Balancing));
        assert!(ChargeState::Charging.can_transition_to(ChargeState::Idle));
        assert!(!ChargeState::Charging.can_transition_to(ChargeState::Discharging));
    }

    #[test]
    fn charge_state_balancing_returns_to_idle_only() {
        assert!(ChargeState::Balancing.can_transition_to(ChargeState::Idle));
        assert!(!ChargeState::Balancing.can_transition_to(ChargeState::Charging));
        assert!(!ChargeState::Balancing.can_transition_to(ChargeState::Discharging));
    }

    // ── BmsCapability ─────────────────────────────────────────────────

    #[test]
    fn capability_empty_and_all() {
        assert_eq!(BmsCapability::empty().bits(), 0);
        // 12 declared capabilities.
        assert_eq!(BmsCapability::all().bits(), (1 << 12) - 1);
        assert_eq!(BmsCapability::all().bits().count_ones(), 12);
    }

    #[test]
    fn capability_bitwise_ops() {
        let cv = BmsCapability::CELL_VOLTAGE;
        let ct = BmsCapability::CELL_TEMPERATURE;
        let combo = cv | ct;
        assert!(combo.contains(cv));
        assert!(combo.contains(ct));
        assert!(combo.intersects(cv));
        assert!(!combo.contains(BmsCapability::SOC_REPORTING));
    }

    #[test]
    fn capability_not_masks_to_declared_bits_only() {
        let none = !BmsCapability::all();
        assert_eq!(none.bits(), 0);
        let without_cv = !BmsCapability::CELL_VOLTAGE;
        // Only the 11 remaining declared capabilities remain set.
        assert_eq!(
            without_cv.bits(),
            BmsCapability::all().bits() & !BmsCapability::CELL_VOLTAGE.bits(),
        );
    }

    #[test]
    fn capability_subtraction() {
        let all = BmsCapability::all();
        let without_soc = all - BmsCapability::SOC_REPORTING;
        assert!(without_soc.contains(BmsCapability::CELL_VOLTAGE));
        assert!(!without_soc.contains(BmsCapability::SOC_REPORTING));
    }

    #[test]
    fn capability_and_intersection() {
        let a = BmsCapability::CELL_VOLTAGE | BmsCapability::SOC_REPORTING;
        let b = BmsCapability::SOC_REPORTING | BmsCapability::SOH_REPORTING;
        assert_eq!(a & b, BmsCapability::SOC_REPORTING);
    }

    #[test]
    fn capability_no_overlap_in_bits() {
        let flags = [
            BmsCapability::CELL_VOLTAGE,
            BmsCapability::CELL_TEMPERATURE,
            BmsCapability::PACK_TEMPERATURE,
            BmsCapability::SOC_REPORTING,
            BmsCapability::SOH_REPORTING,
            BmsCapability::CYCLE_COUNT,
            BmsCapability::BALANCING,
            BmsCapability::PRE_CHARGE,
            BmsCapability::CHARGE_PROTECTION,
            BmsCapability::DISCHARGE_PROTECTION,
            BmsCapability::CONTACTOR_CONTROL,
            BmsCapability::CURRENT_LIMIT_REPORTING,
        ];
        // Every flag must be a single bit and disjoint from the others.
        for (i, &a) in flags.iter().enumerate() {
            assert_eq!(a.bits().count_ones(), 1, "flag {i} is not a single bit");
            for &b in &flags[i + 1..] {
                assert_eq!(
                    (a & b).bits(),
                    0,
                    "flags overlap: {:?} ∩ {:?}",
                    a.bits(),
                    b.bits(),
                );
            }
        }
    }

    // ── BmsProtectionFlags ────────────────────────────────────────────

    #[test]
    fn protection_flag_count() {
        // 25 flags total; ALL_BITS occupies the lowest 25 bits.
        assert_eq!(BmsProtectionFlags::all().bits(), (1 << 25) - 1);
        assert_eq!(BmsProtectionFlags::all().bits().count_ones(), 25);
    }

    #[test]
    fn protection_groups_are_disjoint_and_cover_flags() {
        let groups = [
            BmsProtectionFlags::GROUP_CELL_VOLTAGE,
            BmsProtectionFlags::GROUP_PACK_VOLTAGE,
            BmsProtectionFlags::GROUP_CURRENT,
            BmsProtectionFlags::GROUP_TEMPERATURE,
            BmsProtectionFlags::GROUP_STATE,
            BmsProtectionFlags::GROUP_DIAGNOSTIC,
        ];
        // Disjoint pairwise.
        for (i, &a) in groups.iter().enumerate() {
            for &b in &groups[i + 1..] {
                assert_eq!((a & b).bits(), 0, "groups overlap");
            }
        }
        // Union of all groups equals ALL declared bits.
        let union = groups
            .iter()
            .fold(BmsProtectionFlags::empty(), |acc, g| acc | *g);
        assert_eq!(union, BmsProtectionFlags::all());
    }

    #[test]
    fn protection_all_faults_excludes_state_group() {
        let faults = BmsProtectionFlags::ALL_FAULTS;
        assert_eq!(
            (faults & BmsProtectionFlags::GROUP_STATE).bits(),
            0,
            "ALL_FAULTS must exclude state flags",
        );
        // ALL_FAULTS = all − state group.
        assert_eq!(
            faults,
            BmsProtectionFlags::all() - BmsProtectionFlags::GROUP_STATE,
        );
    }

    #[test]
    fn protection_state_flags_not_classified_as_faults() {
        for state in [
            BmsProtectionFlags::CHARGE_FET_OFF,
            BmsProtectionFlags::DISCHARGE_FET_OFF,
            BmsProtectionFlags::BALANCING_ACTIVE,
            BmsProtectionFlags::PRE_CHARGE_ACTIVE,
        ] {
            assert!(
                !state.has_any_fault(),
                "state flag {:?} flagged as fault",
                state.bits()
            );
        }
    }

    #[test]
    fn protection_group_classification_helpers() {
        assert!(BmsProtectionFlags::CELL_OVERVOLTAGE.has_cell_voltage_fault());
        assert!(BmsProtectionFlags::PACK_UNDERVOLTAGE.has_pack_voltage_fault());
        assert!(BmsProtectionFlags::CHARGE_OVERCURRENT.has_current_fault());
        assert!(BmsProtectionFlags::CELL_OVERTEMP_DISCHARGE.has_temperature_fault());
        assert!(BmsProtectionFlags::THERMAL_RUNAWAY.has_diagnostic_fault());

        // Cross-group negatives.
        assert!(!BmsProtectionFlags::CELL_OVERVOLTAGE.has_temperature_fault());
        assert!(!BmsProtectionFlags::THERMAL_RUNAWAY.has_current_fault());
    }

    #[test]
    fn protection_bitwise_ops() {
        let a = BmsProtectionFlags::CELL_OVERVOLTAGE | BmsProtectionFlags::CELL_UNDERVOLTAGE;
        let b = BmsProtectionFlags::CELL_UNDERVOLTAGE;
        assert_eq!(a - b, BmsProtectionFlags::CELL_OVERVOLTAGE);
        assert_eq!(a & b, b);
        assert!(a.contains(b));
        assert!(a.intersects(b));
    }

    #[test]
    fn protection_not_masks_to_declared_bits() {
        let none = !BmsProtectionFlags::all();
        assert_eq!(none.bits(), 0);
    }

    #[test]
    fn protection_has_any_fault_with_only_state() {
        let only_state = BmsProtectionFlags::BALANCING_ACTIVE | BmsProtectionFlags::CHARGE_FET_OFF;
        assert!(!only_state.has_any_fault());
    }

    #[test]
    fn protection_has_any_fault_with_one_real_fault() {
        let mixed = BmsProtectionFlags::BALANCING_ACTIVE | BmsProtectionFlags::CELL_OVERVOLTAGE;
        assert!(mixed.has_any_fault());
    }

    // ── BmsTelemetry::validate ────────────────────────────────────────

    #[test]
    fn validate_ok_for_well_formed_frame() {
        assert_eq!(well_formed_frame().validate(), Ok(()));
    }

    #[test]
    fn validate_rejects_soc_above_one() {
        let mut t = well_formed_frame();
        t.soc_reported = 1.5;
        assert!(matches!(
            t.validate(),
            Err(ValidationError::BmsValueOutOfRange {
                field: "soc_reported",
                ..
            })
        ));
    }

    #[test]
    fn validate_rejects_negative_soc() {
        let mut t = well_formed_frame();
        t.soc_reported = -0.01;
        assert!(matches!(
            t.validate(),
            Err(ValidationError::BmsValueOutOfRange {
                field: "soc_reported",
                ..
            })
        ));
    }

    #[test]
    fn validate_rejects_nan_soc() {
        let mut t = well_formed_frame();
        t.soc_reported = f32::NAN;
        assert!(matches!(
            t.validate(),
            Err(ValidationError::BmsValueOutOfRange {
                field: "soc_reported",
                ..
            })
        ));
    }

    #[test]
    fn validate_accepts_optional_estimate_when_in_range() {
        let mut t = well_formed_frame();
        t.soc_estimated = Some(0.85);
        assert_eq!(t.validate(), Ok(()));
    }

    #[test]
    fn validate_rejects_estimate_out_of_range() {
        let mut t = well_formed_frame();
        t.soc_estimated = Some(1.2);
        assert!(matches!(
            t.validate(),
            Err(ValidationError::BmsValueOutOfRange {
                field: "soc_estimated",
                ..
            })
        ));
    }

    #[test]
    fn validate_rejects_negative_pack_voltage() {
        let mut t = well_formed_frame();
        t.pack_voltage_v = -0.1;
        assert!(matches!(
            t.validate(),
            Err(ValidationError::BmsValueOutOfRange {
                field: "pack_voltage_v",
                ..
            })
        ));
    }

    #[test]
    fn validate_rejects_nan_pack_current() {
        let mut t = well_formed_frame();
        t.pack_current_a = f32::NAN;
        assert!(matches!(
            t.validate(),
            Err(ValidationError::NonFiniteMetadata {
                field: "pack_current_a",
                ..
            })
        ));
    }

    #[test]
    fn validate_accepts_negative_pack_current_for_charging() {
        let mut t = well_formed_frame();
        t.pack_current_a = -10.0;
        assert_eq!(t.validate(), Ok(()));
    }

    #[test]
    fn validate_rejects_temperature_above_plausible_max() {
        let mut t = well_formed_frame();
        t.cell_temperatures_c[0] = 150.0;
        assert!(matches!(
            t.validate(),
            Err(ValidationError::BmsValueOutOfRange {
                field: "cell_temperatures_c[i]",
                ..
            })
        ));
    }

    #[test]
    fn validate_rejects_temperature_below_plausible_min() {
        let mut t = well_formed_frame();
        t.cell_temperatures_c[0] = -75.0;
        assert!(matches!(
            t.validate(),
            Err(ValidationError::BmsValueOutOfRange {
                field: "cell_temperatures_c[i]",
                ..
            })
        ));
    }

    #[test]
    fn validate_rejects_pack_temperature_out_of_range() {
        let mut t = well_formed_frame();
        t.pack_temperature_c = Some(200.0);
        assert!(matches!(
            t.validate(),
            Err(ValidationError::BmsValueOutOfRange {
                field: "pack_temperature_c",
                ..
            })
        ));
    }

    #[test]
    fn validate_rejects_cell_voltage_above_plausible_cap() {
        let mut t = well_formed_frame();
        t.cell_voltages_v[0] = 12.0;
        assert!(matches!(
            t.validate(),
            Err(ValidationError::BmsValueOutOfRange {
                field: "cell_voltages_v[i]",
                ..
            })
        ));
    }

    #[test]
    fn validate_rejects_negative_cell_voltage() {
        let mut t = well_formed_frame();
        t.cell_voltages_v[0] = -0.1;
        assert!(matches!(
            t.validate(),
            Err(ValidationError::BmsValueOutOfRange {
                field: "cell_voltages_v[i]",
                ..
            })
        ));
    }

    #[test]
    fn validate_rejects_inverted_min_max_derived() {
        let mut t = well_formed_frame();
        // Force inversion of the driver-supplied min/max while keeping
        // cell vector well-formed; validate() must catch the inconsistency.
        t.min_cell_voltage_v = 4.0;
        t.max_cell_voltage_v = 3.0;
        t.avg_cell_voltage_v = 3.5;
        assert!(matches!(
            t.validate(),
            Err(ValidationError::BmsDerivedVoltageInconsistent { .. })
        ));
    }

    #[test]
    fn validate_rejects_avg_outside_min_max() {
        let mut t = well_formed_frame();
        t.min_cell_voltage_v = 3.6;
        t.max_cell_voltage_v = 3.7;
        t.avg_cell_voltage_v = 3.9;
        assert!(matches!(
            t.validate(),
            Err(ValidationError::BmsDerivedVoltageInconsistent { .. })
        ));
    }

    #[test]
    fn validate_rejects_min_disagreeing_with_observed() {
        let mut t = well_formed_frame();
        // Cell vector is uniform 3.7 V, but driver lies about min/max.
        t.min_cell_voltage_v = 3.0;
        t.max_cell_voltage_v = 3.7;
        t.avg_cell_voltage_v = 3.5;
        assert!(matches!(
            t.validate(),
            Err(ValidationError::BmsDerivedVoltageInconsistent { .. })
        ));
    }

    #[test]
    fn validate_allows_empty_cell_vectors_when_no_capability() {
        let caps = BmsCapability::SOC_REPORTING;
        let mut t = StubBms::idle_frame(caps, 0, 0.0, 0);
        // Empty cell vectors → derived consistency check is skipped.
        t.pack_voltage_v = 48.0;
        assert_eq!(t.validate(), Ok(()));
    }

    // ── validate_for_capabilities ─────────────────────────────────────

    #[test]
    fn capability_check_passes_for_well_formed() {
        let t = well_formed_frame();
        assert_eq!(t.validate_for_capabilities(full_caps(), 12), Ok(()));
    }

    #[test]
    fn capability_check_detects_cell_voltage_count_mismatch() {
        let mut t = well_formed_frame();
        t.cell_voltages_v.pop();
        assert_eq!(
            t.validate_for_capabilities(full_caps(), 12),
            Err(ValidationError::BmsCellCountMismatch {
                capability: "CELL_VOLTAGE",
                expected: 12,
                actual: 11,
            })
        );
    }

    #[test]
    fn capability_check_detects_cell_temperature_count_mismatch() {
        let mut t = well_formed_frame();
        t.cell_temperatures_c.push(25.0);
        assert_eq!(
            t.validate_for_capabilities(full_caps(), 12),
            Err(ValidationError::BmsCellCountMismatch {
                capability: "CELL_TEMPERATURE",
                expected: 12,
                actual: 13,
            })
        );
    }

    #[test]
    fn capability_check_detects_missing_pack_temperature() {
        let mut t = well_formed_frame();
        t.pack_temperature_c = None;
        assert_eq!(
            t.validate_for_capabilities(full_caps(), 12),
            Err(ValidationError::BmsMissingCapabilityField {
                capability: "PACK_TEMPERATURE",
                field: "pack_temperature_c",
            })
        );
    }

    #[test]
    fn capability_check_ignores_undeclared_extras() {
        // Declare only SOC; vector lengths/extras must not be checked.
        let caps = BmsCapability::SOC_REPORTING;
        let t = well_formed_frame();
        assert_eq!(t.validate_for_capabilities(caps, 0), Ok(()));
    }

    // ── StubBms ───────────────────────────────────────────────────────

    #[test]
    fn stub_initial_state() {
        let bms = StubBms::new("bms_main", full_caps(), 12, 10.0);
        assert_eq!(bms.device_id(), "bms_main");
        assert_eq!(bms.capabilities(), full_caps());
        assert_eq!(bms.cell_count(), 12);
        assert!((bms.update_rate_hz() - 10.0).abs() < f64::EPSILON);
        assert!(bms.latest_telemetry().is_none());
        assert_eq!(bms.health().status, SensorStatus::Ok);
    }

    #[test]
    fn stub_try_set_telemetry_accepts_well_formed() {
        let mut bms = StubBms::new("bms", full_caps(), 12, 10.0);
        let frame = well_formed_frame();
        assert!(bms.try_set_telemetry(frame).is_ok());
        assert!(bms.latest_telemetry().is_some());
        assert_eq!(bms.health().last_update_ms, 1_000);
    }

    #[test]
    fn stub_try_set_telemetry_rejects_invalid() {
        let mut bms = StubBms::new("bms", full_caps(), 12, 10.0);
        let mut bad = well_formed_frame();
        bad.soc_reported = 2.0;
        assert!(bms.try_set_telemetry(bad).is_err());
        // Frame must NOT have been stored on rejection.
        assert!(bms.latest_telemetry().is_none());
    }

    #[test]
    fn stub_try_set_telemetry_rejects_capability_mismatch() {
        let mut bms = StubBms::new("bms", full_caps(), 12, 10.0);
        let mut bad = well_formed_frame();
        bad.cell_voltages_v.truncate(10);
        bad.min_cell_voltage_v = 3.7;
        bad.max_cell_voltage_v = 3.7;
        bad.avg_cell_voltage_v = 3.7;
        assert!(matches!(
            bms.try_set_telemetry(bad),
            Err(ValidationError::BmsCellCountMismatch { .. })
        ));
    }

    #[test]
    fn stub_try_set_telemetry_rejects_timestamp_regression() {
        let mut bms = StubBms::new("bms", full_caps(), 12, 10.0);
        bms.try_set_telemetry(well_formed_frame()).unwrap();
        let older = StubBms::idle_frame(full_caps(), 12, 3.7, 500);
        assert_eq!(
            bms.try_set_telemetry(older),
            Err(ValidationError::TimestampRegression {
                published_ms: 1_000,
                incoming_ms: 500
            })
        );
        assert_eq!(bms.latest_telemetry().unwrap().timestamp_ms, 1_000);
        assert_eq!(bms.health().last_update_ms, 1_000);
        // Equal timestamps are non-decreasing.
        assert!(bms.try_set_telemetry(well_formed_frame()).is_ok());
    }

    #[test]
    fn stub_clear_drops_telemetry() {
        let mut bms = StubBms::new("bms", full_caps(), 12, 10.0);
        bms.try_set_telemetry(well_formed_frame()).unwrap();
        bms.clear();
        assert!(bms.latest_telemetry().is_none());
    }

    #[test]
    fn stub_health_override() {
        let mut bms = StubBms::new("bms", full_caps(), 12, 10.0);
        let err_health = SensorHealth {
            status: SensorStatus::Error,
            last_update_ms: 0,
            error_count: 7,
        };
        bms.set_health(err_health);
        assert_eq!(bms.health().status, SensorStatus::Error);
        assert_eq!(bms.health().error_count, 7);
    }

    #[test]
    #[should_panic(expected = "structural validation")]
    fn stub_set_telemetry_panics_on_invalid_in_debug() {
        let mut bms = StubBms::new("bms", full_caps(), 12, 10.0);
        let mut bad = well_formed_frame();
        bad.soh = -1.0;
        bms.set_telemetry(bad);
    }

    #[test]
    fn stub_idle_frame_passes_validation() {
        let frame = StubBms::idle_frame(full_caps(), 12, 3.7, 0);
        assert_eq!(frame.validate(), Ok(()));
        assert_eq!(frame.validate_for_capabilities(full_caps(), 12), Ok(()));
        assert_eq!(frame.charge_state, ChargeState::Idle);
        assert_eq!(frame.protection_flags, BmsProtectionFlags::empty());
    }

    #[test]
    fn stub_idle_frame_skips_cells_when_capability_absent() {
        let caps = BmsCapability::SOC_REPORTING;
        let frame = StubBms::idle_frame(caps, 12, 3.7, 0);
        assert!(frame.cell_voltages_v.is_empty());
        assert!(frame.cell_temperatures_c.is_empty());
        assert!(frame.pack_temperature_c.is_none());
        assert_eq!(frame.validate(), Ok(()));
    }

    // ── Trait object safety ───────────────────────────────────────────

    #[test]
    fn bms_port_trait_object_safe() {
        let bms: Box<dyn BmsPort> = Box::new(StubBms::new("dyn", full_caps(), 12, 10.0));
        assert_eq!(bms.device_id(), "dyn");
        assert_eq!(bms.cell_count(), 12);
    }

    #[test]
    fn temperature_constants_are_finite() {
        // Ordering is checked at compile time via const _: () = assert!(...)
        // in types.rs; finiteness is the only runtime-meaningful check left.
        assert!(TEMPERATURE_MIN_C.is_finite());
        assert!(TEMPERATURE_MAX_C.is_finite());
    }

    // ── Current limit (DCL/CCL) ──────────────────────────────────────

    #[test]
    fn current_limit_fields_default_none_without_capability() {
        // Capability not declared → idle_frame leaves both as None.
        let frame = StubBms::idle_frame(BmsCapability::SOC_REPORTING, 12, 3.7, 0);
        assert!(frame.discharge_current_limit_a.is_none());
        assert!(frame.charge_current_limit_a.is_none());
        assert_eq!(frame.validate(), Ok(()));
    }

    #[test]
    fn current_limit_fields_populated_with_capability() {
        let caps = BmsCapability::SOC_REPORTING | BmsCapability::CURRENT_LIMIT_REPORTING;
        let frame = StubBms::idle_frame(caps, 12, 3.7, 0);
        assert!(frame.discharge_current_limit_a.is_some());
        assert!(frame.charge_current_limit_a.is_some());
        assert_eq!(frame.validate(), Ok(()));
        assert_eq!(frame.validate_for_capabilities(caps, 12), Ok(()));
    }

    #[test]
    fn validate_rejects_negative_discharge_current_limit() {
        let mut frame = StubBms::idle_frame(BmsCapability::SOC_REPORTING, 12, 3.7, 0);
        frame.discharge_current_limit_a = Some(-1.0);
        assert!(matches!(
            frame.validate(),
            Err(ValidationError::BmsValueOutOfRange { field, .. }) if field == "discharge_current_limit_a"
        ));
    }

    #[test]
    fn validate_rejects_nan_charge_current_limit() {
        let mut frame = StubBms::idle_frame(BmsCapability::SOC_REPORTING, 12, 3.7, 0);
        frame.charge_current_limit_a = Some(f32::NAN);
        assert!(matches!(
            frame.validate(),
            Err(ValidationError::BmsValueOutOfRange { field, .. }) if field == "charge_current_limit_a"
        ));
    }

    #[test]
    fn capability_gated_current_limit_requires_dcl() {
        let caps = BmsCapability::SOC_REPORTING | BmsCapability::CURRENT_LIMIT_REPORTING;
        let mut frame = StubBms::idle_frame(caps, 12, 3.7, 0);
        frame.discharge_current_limit_a = None;
        assert!(matches!(
            frame.validate_for_capabilities(caps, 12),
            Err(ValidationError::BmsMissingCapabilityField {
                capability: "CURRENT_LIMIT_REPORTING",
                field: "discharge_current_limit_a",
            })
        ));
    }

    #[test]
    fn capability_gated_current_limit_requires_ccl() {
        let caps = BmsCapability::SOC_REPORTING | BmsCapability::CURRENT_LIMIT_REPORTING;
        let mut frame = StubBms::idle_frame(caps, 12, 3.7, 0);
        frame.charge_current_limit_a = None;
        assert!(matches!(
            frame.validate_for_capabilities(caps, 12),
            Err(ValidationError::BmsMissingCapabilityField {
                capability: "CURRENT_LIMIT_REPORTING",
                field: "charge_current_limit_a",
            })
        ));
    }

    #[test]
    fn current_limit_fields_undeclared_capability_tolerates_none() {
        // No CURRENT_LIMIT_REPORTING capability declared → None values
        // are valid and validate_for_capabilities does not complain.
        let caps = BmsCapability::SOC_REPORTING;
        let frame = StubBms::idle_frame(caps, 12, 3.7, 0);
        assert_eq!(frame.validate_for_capabilities(caps, 12), Ok(()));
    }

    #[test]
    fn current_limit_zero_is_permitted() {
        // Zero = "cannot deliver any current" — a valid state (e.g. pack
        // at emergency low SoC). Not an error.
        let mut frame = StubBms::idle_frame(BmsCapability::SOC_REPORTING, 12, 3.7, 0);
        frame.discharge_current_limit_a = Some(0.0);
        frame.charge_current_limit_a = Some(0.0);
        assert_eq!(frame.validate(), Ok(()));
    }
}
