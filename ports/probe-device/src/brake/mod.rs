//! Brake (mechanical holding / parking brake) Port — Layer 1 trait +
//! types + stub.
//!
//! # Module boundary
//!
//! The port is a meaning-based brake abstraction: it controls brake
//! engagement, reports state, and hides the spring-engaged
//! (power-to-release) vs power-engaged (power-to-engage) wiring
//! distinction from consumers. Safety wiring (E-Stop → `BrakeState::Engaged`,
//! Emergency `AlarmGrade` → parking latch) is upstream, in the runtime's
//! `BrakeBinding`.

pub mod port;
pub mod stub;
pub mod types;

pub use port::{BrakeCommandError, BrakePort};
pub use stub::{StubBrake, StubBrakeNone, StubInjectionError};
pub use types::{
    BrakeCapability, BrakeId, BrakeMounting, BrakePowerLogic, BrakeProtectionFlags, BrakeSnapshot,
    BrakeState, BrakeTelemetry, COIL_CURRENT_MAX_MA, COIL_TEMPERATURE_MAX_C,
    COIL_TEMPERATURE_MIN_C, RequestableBrakeState, TransitionResult,
};

// ── Tests ─────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_info::DeviceInfo;
    use crate::error::ValidationError;
    use crate::types::{SensorHealth, SensorStatus};

    // ── Helpers ───────────────────────────────────────────────────────

    fn full_caps() -> BrakeCapability {
        BrakeCapability::COIL_CURRENT
            | BrakeCapability::COIL_TEMPERATURE
            | BrakeCapability::RELEASE_SWITCH_FEEDBACK
            | BrakeCapability::POWER_LOGIC_REPORTING
            | BrakeCapability::REMOTE_RESET
    }

    fn full_supported_ids() -> [BrakeId; 3] {
        [
            BrakeId::DriveAxleFront,
            BrakeId::DriveAxleRear,
            BrakeId::Parking,
        ]
    }

    fn full_snapshot(id: BrakeId, state: BrakeState) -> BrakeSnapshot {
        BrakeSnapshot {
            id,
            state,
            coil_current_ma: Some(120.0),
            coil_temperature_c: Some(35.0),
            release_switch_feedback: Some(false),
            power_logic: Some(BrakePowerLogic::SpringEngaged),
            last_transition_result: Some(TransitionResult::Completed),
        }
    }

    fn well_formed_frame() -> BrakeTelemetry {
        BrakeTelemetry {
            timestamp_ms: 1_000,
            snapshots: vec![
                full_snapshot(BrakeId::DriveAxleFront, BrakeState::Engaged),
                full_snapshot(BrakeId::DriveAxleRear, BrakeState::Engaged),
                full_snapshot(BrakeId::Parking, BrakeState::Engaged),
            ],
            protection_flags: BrakeProtectionFlags::empty(),
        }
    }

    fn make_full_stub() -> StubBrake {
        StubBrake::new(
            "brake_main",
            full_caps(),
            full_supported_ids().to_vec(),
            20.0,
        )
    }

    // ── BrakeId ───────────────────────────────────────────────────────

    #[test]
    fn brake_id_standard_classification() {
        assert!(BrakeId::DriveAxleFront.is_standard());
        assert!(BrakeId::DriveAxleRear.is_standard());
        assert!(BrakeId::Parking.is_standard());
        assert!(!BrakeId::MotorIntegrated(0).is_standard());
        assert!(!BrakeId::MotorIntegrated(3).is_standard());
        assert!(!BrakeId::Custom(0).is_standard());
        assert!(!BrakeId::Custom(255).is_standard());
    }

    #[test]
    fn brake_id_display() {
        assert_eq!(format!("{}", BrakeId::DriveAxleFront), "DriveAxleFront");
        assert_eq!(format!("{}", BrakeId::DriveAxleRear), "DriveAxleRear");
        assert_eq!(format!("{}", BrakeId::Parking), "Parking");
        assert_eq!(
            format!("{}", BrakeId::MotorIntegrated(2)),
            "MotorIntegrated(2)",
        );
        assert_eq!(format!("{}", BrakeId::Custom(7)), "Custom(7)");
    }

    // ── BrakeState classification ─────────────────────────────────────

    #[test]
    fn state_is_holding_for_engaged_and_fault() {
        // Safe-default semantic — unknown / faulted brakes are treated as
        // still holding.
        assert!(BrakeState::Engaged.is_holding());
        assert!(BrakeState::Fault.is_holding());
        assert!(!BrakeState::Released.is_holding());
        assert!(!BrakeState::Transitioning.is_holding());
    }

    #[test]
    fn state_is_free_only_for_released() {
        assert!(BrakeState::Released.is_free());
        for s in [
            BrakeState::Engaged,
            BrakeState::Transitioning,
            BrakeState::Fault,
        ] {
            assert!(!s.is_free(), "{s:?} must NOT be free");
        }
    }

    #[test]
    fn state_transient_and_fault_helpers_are_disjoint() {
        assert!(BrakeState::Transitioning.is_transient());
        assert!(!BrakeState::Transitioning.is_fault());
        assert!(BrakeState::Fault.is_fault());
        assert!(!BrakeState::Fault.is_transient());
        for s in [BrakeState::Engaged, BrakeState::Released] {
            assert!(!s.is_transient());
            assert!(!s.is_fault());
        }
    }

    // ── RequestableBrakeState ─────────────────────────────────────────

    #[test]
    fn requestable_state_maps_and_display() {
        assert_eq!(
            RequestableBrakeState::Engaged.as_state(),
            BrakeState::Engaged,
        );
        assert_eq!(
            RequestableBrakeState::Released.as_state(),
            BrakeState::Released,
        );
        assert_eq!(format!("{}", RequestableBrakeState::Engaged), "Engaged");
        assert_eq!(format!("{}", RequestableBrakeState::Released), "Released");
    }

    // ── BrakeCapability ───────────────────────────────────────────────

    #[test]
    fn capability_empty_all_and_bitwise_ops() {
        assert_eq!(BrakeCapability::empty().bits(), 0);
        assert_eq!(BrakeCapability::all().bits(), (1 << 5) - 1);
        let a = BrakeCapability::COIL_CURRENT | BrakeCapability::RELEASE_SWITCH_FEEDBACK;
        let b = BrakeCapability::RELEASE_SWITCH_FEEDBACK | BrakeCapability::POWER_LOGIC_REPORTING;
        assert!(a.contains(BrakeCapability::COIL_CURRENT));
        assert!(!a.contains(BrakeCapability::POWER_LOGIC_REPORTING));
        assert_eq!(a & b, BrakeCapability::RELEASE_SWITCH_FEEDBACK);
        assert!(a.intersects(BrakeCapability::RELEASE_SWITCH_FEEDBACK));
        let without_rs = BrakeCapability::all() - BrakeCapability::RELEASE_SWITCH_FEEDBACK;
        assert!(!without_rs.contains(BrakeCapability::RELEASE_SWITCH_FEEDBACK));
        assert!(without_rs.contains(BrakeCapability::COIL_CURRENT));
        let none = !BrakeCapability::all();
        assert_eq!(none.bits(), 0);
    }

    #[test]
    fn capability_flags_are_single_bit_and_disjoint() {
        let flags = [
            BrakeCapability::COIL_CURRENT,
            BrakeCapability::COIL_TEMPERATURE,
            BrakeCapability::RELEASE_SWITCH_FEEDBACK,
            BrakeCapability::POWER_LOGIC_REPORTING,
            BrakeCapability::REMOTE_RESET,
        ];
        for (i, &a) in flags.iter().enumerate() {
            assert_eq!(a.bits().count_ones(), 1, "flag {i} is not a single bit");
            for &b in &flags[i + 1..] {
                assert_eq!((a & b).bits(), 0, "flags overlap");
            }
        }
    }

    // ── BrakeProtectionFlags ──────────────────────────────────────────

    #[test]
    fn protection_groups_are_disjoint_and_cover_flags() {
        let groups = [
            BrakeProtectionFlags::GROUP_COIL,
            BrakeProtectionFlags::GROUP_SEQUENCE,
            BrakeProtectionFlags::GROUP_SUPPLY,
        ];
        for (i, &a) in groups.iter().enumerate() {
            for &b in &groups[i + 1..] {
                assert_eq!((a & b).bits(), 0, "groups overlap");
            }
        }
        let union = groups
            .iter()
            .fold(BrakeProtectionFlags::empty(), |acc, g| acc | *g);
        assert_eq!(union, BrakeProtectionFlags::all());
        assert_eq!(
            BrakeProtectionFlags::ALL_FAULTS,
            BrakeProtectionFlags::all(),
        );
    }

    #[test]
    fn protection_group_classification_helpers() {
        assert!(BrakeProtectionFlags::COIL_OPEN_CIRCUIT.has_coil_fault());
        assert!(BrakeProtectionFlags::RELEASE_TIMEOUT.has_sequence_fault());
        assert!(BrakeProtectionFlags::ENGAGE_TIMEOUT.has_sequence_fault());
        assert!(BrakeProtectionFlags::SUPPLY_VOLTAGE_LOW.has_supply_fault());
        assert!(!BrakeProtectionFlags::COIL_OPEN_CIRCUIT.has_sequence_fault());
        assert!(!BrakeProtectionFlags::SUPPLY_VOLTAGE_LOW.has_coil_fault());
    }

    #[test]
    fn protection_has_any_fault_matches_bits_nonzero() {
        assert!(!BrakeProtectionFlags::empty().has_any_fault());
        assert!(BrakeProtectionFlags::COIL_OPEN_CIRCUIT.has_any_fault());
        assert!(BrakeProtectionFlags::RELEASE_TIMEOUT.has_any_fault());
    }

    // ── BrakeTelemetry::validate ──────────────────────────────────────

    #[test]
    fn validate_ok_for_well_formed_frame() {
        assert_eq!(well_formed_frame().validate(), Ok(()));
    }

    #[test]
    fn validate_allows_empty_snapshots() {
        let t = BrakeTelemetry {
            timestamp_ms: 0,
            snapshots: vec![],
            protection_flags: BrakeProtectionFlags::empty(),
        };
        assert_eq!(t.validate(), Ok(()));
    }

    #[test]
    fn validate_rejects_duplicate_ids() {
        let mut t = well_formed_frame();
        t.snapshots
            .push(full_snapshot(BrakeId::Parking, BrakeState::Engaged));
        assert!(matches!(
            t.validate(),
            Err(ValidationError::BrakeDuplicateId { .. })
        ));
    }

    #[test]
    fn validate_rejects_bad_coil_current() {
        for bad in [f32::NAN, -0.1, COIL_CURRENT_MAX_MA + 1.0] {
            let mut t = well_formed_frame();
            t.snapshots[0].coil_current_ma = Some(bad);
            assert!(matches!(
                t.validate(),
                Err(ValidationError::BrakeValueOutOfRange {
                    field: "coil_current_ma",
                    ..
                })
            ));
        }
    }

    #[test]
    fn validate_rejects_coil_temp_out_of_range() {
        for bad in [
            COIL_TEMPERATURE_MIN_C - 1.0,
            COIL_TEMPERATURE_MAX_C + 1.0,
            f32::INFINITY,
        ] {
            let mut t = well_formed_frame();
            t.snapshots[0].coil_temperature_c = Some(bad);
            assert!(matches!(
                t.validate(),
                Err(ValidationError::BrakeValueOutOfRange {
                    field: "coil_temperature_c",
                    ..
                })
            ));
        }
    }

    // ── validate_for_capabilities ─────────────────────────────────────

    #[test]
    fn capability_check_passes_for_well_formed() {
        let t = well_formed_frame();
        assert_eq!(
            t.validate_for_capabilities(full_caps(), &full_supported_ids()),
            Ok(()),
        );
    }

    #[test]
    fn capability_check_detects_missing_id() {
        let mut t = well_formed_frame();
        t.snapshots.retain(|s| s.id != BrakeId::Parking);
        assert!(matches!(
            t.validate_for_capabilities(full_caps(), &full_supported_ids()),
            Err(ValidationError::BrakeSnapshotMissingId { .. })
        ));
    }

    #[test]
    fn capability_check_detects_missing_optional_fields() {
        // coil_current
        let mut t = well_formed_frame();
        t.snapshots[0].coil_current_ma = None;
        assert!(matches!(
            t.validate_for_capabilities(full_caps(), &full_supported_ids()),
            Err(ValidationError::BrakeCapabilityFieldMissing {
                capability: "COIL_CURRENT",
                ..
            })
        ));

        // coil_temperature
        let mut t = well_formed_frame();
        t.snapshots[1].coil_temperature_c = None;
        assert!(matches!(
            t.validate_for_capabilities(full_caps(), &full_supported_ids()),
            Err(ValidationError::BrakeCapabilityFieldMissing {
                capability: "COIL_TEMPERATURE",
                ..
            })
        ));

        // release_switch_feedback
        let mut t = well_formed_frame();
        t.snapshots[2].release_switch_feedback = None;
        assert!(matches!(
            t.validate_for_capabilities(full_caps(), &full_supported_ids()),
            Err(ValidationError::BrakeCapabilityFieldMissing {
                capability: "RELEASE_SWITCH_FEEDBACK",
                ..
            })
        ));

        // power_logic
        let mut t = well_formed_frame();
        t.snapshots[0].power_logic = None;
        assert!(matches!(
            t.validate_for_capabilities(full_caps(), &full_supported_ids()),
            Err(ValidationError::BrakeCapabilityFieldMissing {
                capability: "POWER_LOGIC_REPORTING",
                ..
            })
        ));
    }

    #[test]
    fn capability_check_ignores_undeclared_extras() {
        // Declare no capabilities; optional fields being present MUST NOT fail.
        let caps = BrakeCapability::empty();
        let supported = [BrakeId::DriveAxleFront];
        let t = BrakeTelemetry {
            timestamp_ms: 0,
            snapshots: vec![full_snapshot(BrakeId::DriveAxleFront, BrakeState::Engaged)],
            protection_flags: BrakeProtectionFlags::empty(),
        };
        assert_eq!(t.validate_for_capabilities(caps, &supported), Ok(()));
    }

    #[test]
    fn plausibility_constants_are_finite() {
        assert!(COIL_TEMPERATURE_MIN_C.is_finite());
        assert!(COIL_TEMPERATURE_MAX_C.is_finite());
        assert!(COIL_CURRENT_MAX_MA.is_finite());
    }

    // ── StubBrake — lifecycle ─────────────────────────────────────────

    #[test]
    fn stub_initial_state() {
        let stub = make_full_stub();
        assert_eq!(stub.device_id(), "brake_main");
        assert_eq!(stub.capabilities(), full_caps());
        assert_eq!(stub.supported_ids().len(), 3);
        assert!((stub.update_rate_hz() - 20.0).abs() < f64::EPSILON);
        assert!(stub.latest_telemetry().is_none());
        assert_eq!(stub.health().status, SensorStatus::Ok);
    }

    #[test]
    fn stub_try_set_telemetry_accepts_well_formed() {
        let mut stub = make_full_stub();
        assert!(stub.try_set_telemetry(well_formed_frame()).is_ok());
        assert!(stub.latest_telemetry().is_some());
        assert_eq!(stub.health().last_update_ms, 1_000);
    }

    #[test]
    fn stub_try_set_telemetry_rejects_invalid() {
        // Structural violation
        let mut stub = make_full_stub();
        let mut bad = well_formed_frame();
        bad.snapshots[0].coil_current_ma = Some(f32::NAN);
        assert!(matches!(
            stub.try_set_telemetry(bad),
            Err(ValidationError::BrakeValueOutOfRange { .. })
        ));
        assert!(stub.latest_telemetry().is_none());

        // Capability-contract violation
        let mut stub = make_full_stub();
        let mut bad = well_formed_frame();
        bad.snapshots[0].power_logic = None;
        assert!(matches!(
            stub.try_set_telemetry(bad),
            Err(ValidationError::BrakeCapabilityFieldMissing {
                capability: "POWER_LOGIC_REPORTING",
                ..
            })
        ));
    }

    #[test]
    fn stub_try_set_telemetry_rejects_timestamp_regression() {
        let mut stub = make_full_stub();
        stub.try_set_telemetry(well_formed_frame()).unwrap();
        let mut older = well_formed_frame();
        older.timestamp_ms = 500;
        assert_eq!(
            stub.try_set_telemetry(older),
            Err(ValidationError::TimestampRegression {
                published_ms: 1_000,
                incoming_ms: 500
            })
        );
        assert_eq!(stub.latest_telemetry().unwrap().timestamp_ms, 1_000);
        assert_eq!(stub.health().last_update_ms, 1_000);
        // Equal timestamps are non-decreasing.
        assert!(stub.try_set_telemetry(well_formed_frame()).is_ok());
    }

    #[test]
    #[should_panic(expected = "structural validation")]
    fn stub_set_telemetry_panics_on_invalid_in_debug() {
        let mut stub = make_full_stub();
        let mut bad = well_formed_frame();
        bad.snapshots[0].coil_temperature_c = Some(f32::NAN);
        stub.set_telemetry(bad);
    }

    #[test]
    fn stub_set_health_and_clear() {
        let mut stub = make_full_stub();
        stub.try_set_telemetry(well_formed_frame()).unwrap();
        stub.set_desired_state(BrakeId::Parking, RequestableBrakeState::Released)
            .unwrap();
        let err_health = SensorHealth {
            status: SensorStatus::Error,
            last_update_ms: 0,
            error_count: 5,
        };
        stub.set_health(err_health);
        assert_eq!(stub.health().status, SensorStatus::Error);
        assert_eq!(stub.health().error_count, 5);

        stub.clear();
        assert!(stub.latest_telemetry().is_none());
        assert!(stub.desired_state(BrakeId::Parking).is_none());
    }

    // ── StubBrake — idle_frame factory ────────────────────────────────

    #[test]
    fn stub_idle_frame_populates_by_capability() {
        // Default = Engaged with no faults
        let ids = full_supported_ids();
        let frame = StubBrake::idle_frame(full_caps(), &ids, 0);
        assert_eq!(frame.validate(), Ok(()));
        assert_eq!(frame.validate_for_capabilities(full_caps(), &ids), Ok(()));
        assert_eq!(frame.protection_flags, BrakeProtectionFlags::empty());
        for s in &frame.snapshots {
            assert_eq!(s.state, BrakeState::Engaged);
            assert_eq!(s.power_logic, Some(BrakePowerLogic::SpringEngaged));
        }

        // Minimal caps leaves optionals as None
        let caps = BrakeCapability::empty();
        let ids = [BrakeId::Parking];
        let frame = StubBrake::idle_frame(caps, &ids, 0);
        assert_eq!(frame.validate(), Ok(()));
        assert_eq!(frame.validate_for_capabilities(caps, &ids), Ok(()));
        assert!(frame.snapshots[0].coil_current_ma.is_none());
        assert!(frame.snapshots[0].power_logic.is_none());

        // Partial caps populates declared fields only
        let caps = BrakeCapability::COIL_TEMPERATURE | BrakeCapability::POWER_LOGIC_REPORTING;
        let ids = [BrakeId::Parking];
        let frame = StubBrake::idle_frame(caps, &ids, 0);
        assert!(frame.snapshots[0].coil_temperature_c.is_some());
        assert!(frame.snapshots[0].coil_current_ma.is_none());
        assert!(frame.snapshots[0].power_logic.is_some());
        assert!(frame.snapshots[0].release_switch_feedback.is_none());
    }

    // ── StubBrake — force_state / inject_fault ────────────────────────

    #[test]
    fn stub_force_state_and_inject_fault() {
        let mut stub = make_full_stub();
        stub.try_set_telemetry(well_formed_frame()).unwrap();
        stub.force_state(BrakeId::Parking, BrakeState::Released)
            .unwrap();
        stub.inject_fault(
            BrakeProtectionFlags::RELEASE_TIMEOUT | BrakeProtectionFlags::SUPPLY_VOLTAGE_LOW,
        )
        .unwrap();
        let t = stub.latest_telemetry().unwrap();
        let parking = t
            .snapshots
            .iter()
            .find(|s| s.id == BrakeId::Parking)
            .expect("parking snapshot present");
        assert_eq!(parking.state, BrakeState::Released);
        assert!(
            t.protection_flags
                .contains(BrakeProtectionFlags::RELEASE_TIMEOUT),
        );
        assert!(
            t.protection_flags
                .contains(BrakeProtectionFlags::SUPPLY_VOLTAGE_LOW),
        );

        // Unsupported id rejected
        let mut stub = StubBrake::new(
            "solo",
            BrakeCapability::empty(),
            vec![BrakeId::Parking],
            10.0,
        );
        let frame = StubBrake::idle_frame(BrakeCapability::empty(), &[BrakeId::Parking], 0);
        stub.try_set_telemetry(frame).unwrap();
        assert_eq!(
            stub.force_state(BrakeId::DriveAxleFront, BrakeState::Released),
            Err(StubInjectionError::UnsupportedId),
        );

        // No telemetry → injection errors
        let mut empty_stub = make_full_stub();
        assert_eq!(
            empty_stub.inject_fault(BrakeProtectionFlags::RELEASE_TIMEOUT),
            Err(StubInjectionError::NoTelemetryCached),
        );
    }

    // ── StubBrake — command API ───────────────────────────────────────

    #[test]
    fn stub_set_desired_state_records_and_idempotent() {
        let mut stub = make_full_stub();
        assert!(stub.desired_state(BrakeId::Parking).is_none());
        for _ in 0..5 {
            stub.set_desired_state(BrakeId::Parking, RequestableBrakeState::Released)
                .unwrap();
        }
        assert_eq!(
            stub.desired_state(BrakeId::Parking),
            Some(RequestableBrakeState::Released),
        );
    }

    #[test]
    fn stub_set_desired_state_rejects_unknown_id() {
        let mut stub = StubBrake::new("solo", full_caps(), vec![BrakeId::Parking], 10.0);
        assert!(matches!(
            stub.set_desired_state(BrakeId::DriveAxleFront, RequestableBrakeState::Engaged),
            Err(BrakeCommandError::UnknownId { .. }),
        ));
        assert!(stub.desired_state(BrakeId::DriveAxleFront).is_none());
    }

    #[test]
    fn stub_reset_bank_respects_capability() {
        // Without REMOTE_RESET capability
        let caps = full_caps() - BrakeCapability::REMOTE_RESET;
        let mut stub = StubBrake::new("brake", caps, full_supported_ids().to_vec(), 10.0);
        assert!(matches!(
            stub.reset_bank(),
            Err(BrakeCommandError::CapabilityMissing {
                capability: "REMOTE_RESET",
            }),
        ));

        // With REMOTE_RESET capability → clears desired map
        let mut stub = make_full_stub();
        stub.set_desired_state(BrakeId::Parking, RequestableBrakeState::Released)
            .unwrap();
        stub.set_desired_state(BrakeId::DriveAxleFront, RequestableBrakeState::Released)
            .unwrap();
        stub.reset_bank().unwrap();
        assert!(stub.desired_state(BrakeId::Parking).is_none());
        assert!(stub.desired_state(BrakeId::DriveAxleFront).is_none());
    }

    // ── StubBrakeNone ─────────────────────────────────────────────────

    #[test]
    fn stub_brake_none_has_empty_supported_ids_and_rejects_commands() {
        let mut stub = StubBrakeNone::new("no_brakes");
        assert_eq!(stub.device_id(), "no_brakes");
        assert_eq!(stub.supported_ids().len(), 0);
        assert_eq!(stub.capabilities(), BrakeCapability::empty());
        assert!(stub.latest_telemetry().is_none());
        assert_eq!(stub.health().status, SensorStatus::Ok);
        assert!(matches!(
            stub.set_desired_state(BrakeId::Parking, RequestableBrakeState::Engaged),
            Err(BrakeCommandError::UnknownId { .. }),
        ));
        assert!(stub.desired_state(BrakeId::Parking).is_none());
        // Default reset_bank impl also returns CapabilityMissing
        assert!(matches!(
            stub.reset_bank(),
            Err(BrakeCommandError::CapabilityMissing {
                capability: "REMOTE_RESET",
            }),
        ));
    }

    // ── Trait object safety ───────────────────────────────────────────

    #[test]
    fn brake_port_is_object_safe_and_dispatches() {
        let stub = make_full_stub();
        let mut port: Box<dyn BrakePort> = Box::new(stub);
        assert_eq!(port.device_id(), "brake_main");
        assert_eq!(port.supported_ids().len(), 3);
        assert!((port.update_rate_hz() - 20.0).abs() < f64::EPSILON);
        port.set_desired_state(BrakeId::Parking, RequestableBrakeState::Released)
            .unwrap();
        assert_eq!(
            port.desired_state(BrakeId::Parking),
            Some(RequestableBrakeState::Released),
        );

        // StubBrakeNone also satisfies the trait
        let none_port: Box<dyn BrakePort> = Box::new(StubBrakeNone::new("none"));
        assert_eq!(none_port.supported_ids().len(), 0);
    }

    // ── BrakeCommandError display ─────────────────────────────────────

    #[test]
    fn command_error_display_includes_context() {
        let e = BrakeCommandError::UnknownId {
            id: "MotorIntegrated(3)".to_string(),
        };
        assert!(format!("{e}").contains("MotorIntegrated(3)"));

        let e = BrakeCommandError::InvalidTargetState {
            id: "Parking".to_string(),
            state: BrakeState::Fault,
        };
        assert!(format!("{e}").contains("Parking"));
        assert!(format!("{e}").contains("Fault"));

        let e = BrakeCommandError::CapabilityMissing {
            capability: "REMOTE_RESET",
        };
        assert!(format!("{e}").contains("REMOTE_RESET"));

        let e = BrakeCommandError::PortUnavailable {
            reason: "driver reconnecting".to_string(),
        };
        assert!(format!("{e}").contains("driver reconnecting"));
    }
}
