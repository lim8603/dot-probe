//! Contactor (power-relay bank) Port — Layer 1 trait + types + stub.
//!
//! # Module boundary
//!
//! The port is a faithful relay-driver abstraction: it controls contacts,
//! reports state, and nothing else. Interlock policy (`SoC` gating, charge
//! hand-off) belongs upstream in safety code, not in this port.

pub mod port;
pub mod stub;
pub mod types;

pub use port::{ContactorCommandError, ContactorPort};
pub use stub::{StubContactorBank, StubInjectionError};
pub use types::{
    COIL_CURRENT_MAX_MA, COIL_TEMPERATURE_MAX_C, COIL_TEMPERATURE_MIN_C,
    CONTROLLER_SUPPLY_VOLTAGE_MAX_V, CONTROLLER_SUPPLY_VOLTAGE_MIN_V, ContactorCapability,
    ContactorId, ContactorProtectionFlags, ContactorSnapshot, ContactorState, ContactorTelemetry,
    RequestableState, TransitionResult,
};

// ── Tests ─────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_info::DeviceInfo;
    use crate::error::ValidationError;
    use crate::types::{SensorHealth, SensorStatus};

    // ── Helpers ───────────────────────────────────────────────────────

    fn all_states() -> [ContactorState; 6] {
        [
            ContactorState::Open,
            ContactorState::PreCharging,
            ContactorState::Closed,
            ContactorState::Opening,
            ContactorState::Welded,
            ContactorState::Fault,
        ]
    }

    /// Operating states — non-terminal states that freely trip to
    /// Welded / Fault. Excludes `Fault` itself (which is a trap state
    /// w.r.t. weld detection) and `Welded` (terminal).
    fn operating_states() -> [ContactorState; 4] {
        [
            ContactorState::Open,
            ContactorState::PreCharging,
            ContactorState::Closed,
            ContactorState::Opening,
        ]
    }

    fn full_caps() -> ContactorCapability {
        ContactorCapability::PRECHARGE
            | ContactorCapability::WELD_DETECTION
            | ContactorCapability::AUX_FEEDBACK
            | ContactorCapability::COIL_CURRENT_MONITOR
            | ContactorCapability::COIL_TEMPERATURE
            | ContactorCapability::CYCLE_COUNTING
            | ContactorCapability::CONTROLLER_TEMPERATURE
            | ContactorCapability::SUPPLY_VOLTAGE_MONITOR
            | ContactorCapability::CHARGE_SEPARATION_INTERLOCK
            | ContactorCapability::EMERGENCY_STOP_INPUT
            | ContactorCapability::REMOTE_RESET
    }

    fn full_snapshot(id: ContactorId, state: ContactorState) -> ContactorSnapshot {
        ContactorSnapshot {
            id,
            state,
            coil_current_ma: Some(120.0),
            coil_temperature_c: Some(35.0),
            aux_feedback_matches: Some(true),
            cycle_count: Some(1_234),
            last_transition_result: Some(TransitionResult::Completed),
        }
    }

    fn well_formed_frame() -> ContactorTelemetry {
        ContactorTelemetry {
            timestamp_ms: 1_000,
            snapshots: vec![
                full_snapshot(ContactorId::Main, ContactorState::Closed),
                full_snapshot(ContactorId::Charge, ContactorState::Open),
                full_snapshot(ContactorId::Precharge, ContactorState::Open),
            ],
            protection_flags: ContactorProtectionFlags::empty(),
            controller_temperature_c: Some(40.0),
            controller_supply_voltage_v: Some(24.0),
            estop_asserted: Some(false),
        }
    }

    fn full_supported_ids() -> [ContactorId; 3] {
        [
            ContactorId::Main,
            ContactorId::Charge,
            ContactorId::Precharge,
        ]
    }

    // ── ContactorId ───────────────────────────────────────────────────

    #[test]
    fn contactor_id_standard_classification() {
        assert!(ContactorId::Main.is_standard());
        assert!(ContactorId::Charge.is_standard());
        assert!(ContactorId::Precharge.is_standard());
        assert!(!ContactorId::Custom(0).is_standard());
        assert!(!ContactorId::Custom(255).is_standard());
    }

    #[test]
    fn contactor_id_display() {
        assert_eq!(format!("{}", ContactorId::Main), "Main");
        assert_eq!(format!("{}", ContactorId::Charge), "Charge");
        assert_eq!(format!("{}", ContactorId::Precharge), "Precharge");
        assert_eq!(format!("{}", ContactorId::Custom(7)), "Custom(7)");
    }

    // ── ContactorState classification ─────────────────────────────────

    #[test]
    fn state_conducting_is_closed_or_welded() {
        assert!(ContactorState::Closed.is_conducting());
        assert!(ContactorState::Welded.is_conducting());
        for s in [
            ContactorState::Open,
            ContactorState::PreCharging,
            ContactorState::Opening,
            ContactorState::Fault,
        ] {
            assert!(!s.is_conducting(), "{s:?} should NOT be conducting");
        }
    }

    #[test]
    fn state_controllably_closed_is_closed_only() {
        assert!(ContactorState::Closed.is_controllably_closed());
        for s in [
            ContactorState::Open,
            ContactorState::PreCharging,
            ContactorState::Opening,
            ContactorState::Welded,
            ContactorState::Fault,
        ] {
            assert!(
                !s.is_controllably_closed(),
                "{s:?} must NOT be classified as controllably closed",
            );
        }
    }

    #[test]
    fn state_conducting_and_controllably_closed_disagree_on_welded() {
        // Critical safety semantic: Welded conducts but is NOT controllable.
        assert!(ContactorState::Welded.is_conducting());
        assert!(!ContactorState::Welded.is_controllably_closed());
    }

    #[test]
    fn state_open_path_is_open_only() {
        assert!(ContactorState::Open.is_open_path());
        for s in [
            ContactorState::PreCharging,
            ContactorState::Closed,
            ContactorState::Opening,
            ContactorState::Welded,
            ContactorState::Fault,
        ] {
            assert!(!s.is_open_path());
        }
    }

    #[test]
    fn state_transient_classification() {
        assert!(ContactorState::PreCharging.is_transient());
        assert!(ContactorState::Opening.is_transient());
        for s in [
            ContactorState::Open,
            ContactorState::Closed,
            ContactorState::Welded,
            ContactorState::Fault,
        ] {
            assert!(!s.is_transient());
        }
    }

    #[test]
    fn state_terminal_fault_is_welded_only() {
        assert!(ContactorState::Welded.is_terminal_fault());
        for s in [
            ContactorState::Open,
            ContactorState::PreCharging,
            ContactorState::Closed,
            ContactorState::Opening,
            ContactorState::Fault,
        ] {
            assert!(!s.is_terminal_fault());
        }
    }

    // ── State machine ─────────────────────────────────────────────────

    #[test]
    fn state_self_transition_always_allowed() {
        for s in all_states() {
            assert!(s.allows_transition_to(s), "{s:?} self-transition rejected");
        }
    }

    #[test]
    fn state_operating_can_trip_to_welded_or_fault() {
        // Operating states (Open / PreCharging / Closed / Opening) may
        // trip to Welded or Fault at any time.
        for s in operating_states() {
            assert!(
                s.allows_transition_to(ContactorState::Welded),
                "{s:?} → Welded must be allowed",
            );
            assert!(
                s.allows_transition_to(ContactorState::Fault),
                "{s:?} → Fault must be allowed",
            );
        }
    }

    #[test]
    fn state_fault_cannot_trip_to_welded() {
        // Fault is a trap state w.r.t. weld detection — a welded contact
        // must be identified during operation (before entering Fault).
        // Otherwise driver re-init is the only recovery.
        assert!(!ContactorState::Fault.allows_transition_to(ContactorState::Welded));
    }

    #[test]
    fn state_welded_is_terminal() {
        for next in all_states() {
            let allowed = ContactorState::Welded.allows_transition_to(next);
            if matches!(next, ContactorState::Welded) {
                assert!(allowed, "Welded self-transition must hold");
            } else {
                assert!(!allowed, "Welded → {next:?} must be rejected");
            }
        }
    }

    #[test]
    fn state_fault_recovers_via_open_only() {
        assert!(ContactorState::Fault.allows_transition_to(ContactorState::Open));
        for next in [
            ContactorState::PreCharging,
            ContactorState::Closed,
            ContactorState::Opening,
            ContactorState::Welded,
        ] {
            assert!(
                !ContactorState::Fault.allows_transition_to(next),
                "Fault → {next:?} must be rejected",
            );
        }
    }

    #[test]
    fn state_closed_opens_only_through_opening() {
        assert!(ContactorState::Closed.allows_transition_to(ContactorState::Opening));
        assert!(!ContactorState::Closed.allows_transition_to(ContactorState::Open));
    }

    #[test]
    fn state_open_closes_through_precharge_or_directly() {
        assert!(ContactorState::Open.allows_transition_to(ContactorState::PreCharging));
        assert!(ContactorState::Open.allows_transition_to(ContactorState::Closed));
    }

    #[test]
    fn state_precharging_resolves_to_closed_open_or_fault() {
        assert!(ContactorState::PreCharging.allows_transition_to(ContactorState::Closed));
        assert!(ContactorState::PreCharging.allows_transition_to(ContactorState::Open));
        assert!(ContactorState::PreCharging.allows_transition_to(ContactorState::Fault));
        assert!(!ContactorState::PreCharging.allows_transition_to(ContactorState::Opening));
    }

    #[test]
    fn state_opening_resolves_to_open_or_faults() {
        assert!(ContactorState::Opening.allows_transition_to(ContactorState::Open));
        assert!(!ContactorState::Opening.allows_transition_to(ContactorState::Closed));
        assert!(!ContactorState::Opening.allows_transition_to(ContactorState::PreCharging));
    }

    // ── RequestableState ──────────────────────────────────────────────

    #[test]
    fn requestable_state_maps_to_canonical() {
        assert_eq!(RequestableState::Open.as_state(), ContactorState::Open);
        assert_eq!(RequestableState::Closed.as_state(), ContactorState::Closed);
    }

    #[test]
    fn requestable_state_display() {
        assert_eq!(format!("{}", RequestableState::Open), "Open");
        assert_eq!(format!("{}", RequestableState::Closed), "Closed");
    }

    // ── ContactorCapability ───────────────────────────────────────────

    #[test]
    fn capability_empty_and_all() {
        assert_eq!(ContactorCapability::empty().bits(), 0);
        assert_eq!(ContactorCapability::all().bits(), (1 << 11) - 1);
    }

    #[test]
    fn capability_bitwise_ops() {
        let pc = ContactorCapability::PRECHARGE;
        let wd = ContactorCapability::WELD_DETECTION;
        let combo = pc | wd;
        assert!(combo.contains(pc));
        assert!(combo.contains(wd));
        assert!(combo.intersects(pc));
        assert!(!combo.contains(ContactorCapability::AUX_FEEDBACK));
    }

    #[test]
    fn capability_not_masks_to_declared_bits_only() {
        let none = !ContactorCapability::all();
        assert_eq!(none.bits(), 0);
        let without_pc = !ContactorCapability::PRECHARGE;
        assert_eq!(
            without_pc.bits(),
            ContactorCapability::all().bits() & !ContactorCapability::PRECHARGE.bits(),
        );
    }

    #[test]
    fn capability_subtraction() {
        let all = ContactorCapability::all();
        let without_weld = all - ContactorCapability::WELD_DETECTION;
        assert!(without_weld.contains(ContactorCapability::PRECHARGE));
        assert!(!without_weld.contains(ContactorCapability::WELD_DETECTION));
    }

    #[test]
    fn capability_and_intersection() {
        let a = ContactorCapability::PRECHARGE | ContactorCapability::AUX_FEEDBACK;
        let b = ContactorCapability::AUX_FEEDBACK | ContactorCapability::CYCLE_COUNTING;
        assert_eq!(a & b, ContactorCapability::AUX_FEEDBACK);
    }

    #[test]
    fn capability_no_overlap_in_bits() {
        let flags = [
            ContactorCapability::PRECHARGE,
            ContactorCapability::WELD_DETECTION,
            ContactorCapability::AUX_FEEDBACK,
            ContactorCapability::COIL_CURRENT_MONITOR,
            ContactorCapability::COIL_TEMPERATURE,
            ContactorCapability::CYCLE_COUNTING,
            ContactorCapability::CONTROLLER_TEMPERATURE,
            ContactorCapability::SUPPLY_VOLTAGE_MONITOR,
            ContactorCapability::CHARGE_SEPARATION_INTERLOCK,
            ContactorCapability::EMERGENCY_STOP_INPUT,
            ContactorCapability::REMOTE_RESET,
        ];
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

    // ── ContactorProtectionFlags ──────────────────────────────────────

    #[test]
    fn protection_flag_count() {
        assert_eq!(ContactorProtectionFlags::all().bits(), (1 << 12) - 1);
        assert_eq!(ContactorProtectionFlags::all().bits().count_ones(), 12,);
    }

    #[test]
    fn protection_groups_are_disjoint_and_cover_flags() {
        let groups = [
            ContactorProtectionFlags::GROUP_COIL,
            ContactorProtectionFlags::GROUP_AUX,
            ContactorProtectionFlags::GROUP_SEQUENCE,
            ContactorProtectionFlags::GROUP_CONTROLLER,
        ];
        for (i, &a) in groups.iter().enumerate() {
            for &b in &groups[i + 1..] {
                assert_eq!((a & b).bits(), 0, "groups overlap");
            }
        }
        let union = groups
            .iter()
            .fold(ContactorProtectionFlags::empty(), |acc, g| acc | *g);
        assert_eq!(union, ContactorProtectionFlags::all());
    }

    #[test]
    fn protection_all_faults_equals_all_bits() {
        assert_eq!(
            ContactorProtectionFlags::ALL_FAULTS,
            ContactorProtectionFlags::all(),
        );
    }

    #[test]
    fn protection_group_classification_helpers() {
        assert!(ContactorProtectionFlags::COIL_OPEN_CIRCUIT.has_coil_fault());
        assert!(ContactorProtectionFlags::WELD_DETECTED.has_aux_fault());
        assert!(ContactorProtectionFlags::PRECHARGE_TIMEOUT.has_sequence_fault());
        assert!(ContactorProtectionFlags::CONTROLLER_COMM_LOSS.has_controller_fault());

        assert!(!ContactorProtectionFlags::COIL_OPEN_CIRCUIT.has_aux_fault());
        assert!(!ContactorProtectionFlags::CONTROLLER_COMM_LOSS.has_coil_fault());
    }

    #[test]
    fn protection_bitwise_ops() {
        let a = ContactorProtectionFlags::COIL_OPEN_CIRCUIT
            | ContactorProtectionFlags::COIL_OVER_TEMPERATURE;
        let b = ContactorProtectionFlags::COIL_OVER_TEMPERATURE;
        assert_eq!(a - b, ContactorProtectionFlags::COIL_OPEN_CIRCUIT);
        assert_eq!(a & b, b);
        assert!(a.contains(b));
        assert!(a.intersects(b));
    }

    #[test]
    fn protection_not_masks_to_declared_bits() {
        let none = !ContactorProtectionFlags::all();
        assert_eq!(none.bits(), 0);
    }

    #[test]
    fn protection_has_any_fault_matches_bits_nonzero() {
        assert!(!ContactorProtectionFlags::empty().has_any_fault());
        assert!(ContactorProtectionFlags::COIL_OPEN_CIRCUIT.has_any_fault());
        assert!(ContactorProtectionFlags::WELD_DETECTED.has_any_fault());
    }

    // ── ContactorTelemetry::validate ──────────────────────────────────

    #[test]
    fn validate_ok_for_well_formed_frame() {
        assert_eq!(well_formed_frame().validate(), Ok(()));
    }

    #[test]
    fn validate_allows_empty_snapshots() {
        let t = ContactorTelemetry {
            timestamp_ms: 0,
            snapshots: vec![],
            protection_flags: ContactorProtectionFlags::empty(),
            controller_temperature_c: None,
            controller_supply_voltage_v: None,
            estop_asserted: None,
        };
        assert_eq!(t.validate(), Ok(()));
    }

    #[test]
    fn validate_rejects_duplicate_ids() {
        let mut t = well_formed_frame();
        t.snapshots
            .push(full_snapshot(ContactorId::Main, ContactorState::Open));
        assert!(matches!(
            t.validate(),
            Err(ValidationError::ContactorDuplicateId { .. })
        ));
    }

    #[test]
    fn validate_rejects_nan_coil_current() {
        let mut t = well_formed_frame();
        t.snapshots[0].coil_current_ma = Some(f32::NAN);
        assert!(matches!(
            t.validate(),
            Err(ValidationError::ContactorValueOutOfRange {
                field: "coil_current_ma",
                ..
            })
        ));
    }

    #[test]
    fn validate_rejects_negative_coil_current() {
        let mut t = well_formed_frame();
        t.snapshots[0].coil_current_ma = Some(-0.1);
        assert!(matches!(
            t.validate(),
            Err(ValidationError::ContactorValueOutOfRange {
                field: "coil_current_ma",
                ..
            })
        ));
    }

    #[test]
    fn validate_rejects_coil_current_above_cap() {
        let mut t = well_formed_frame();
        t.snapshots[0].coil_current_ma = Some(COIL_CURRENT_MAX_MA + 1.0);
        assert!(matches!(
            t.validate(),
            Err(ValidationError::ContactorValueOutOfRange {
                field: "coil_current_ma",
                ..
            })
        ));
    }

    #[test]
    fn validate_rejects_coil_temp_below_min() {
        let mut t = well_formed_frame();
        t.snapshots[0].coil_temperature_c = Some(COIL_TEMPERATURE_MIN_C - 1.0);
        assert!(matches!(
            t.validate(),
            Err(ValidationError::ContactorValueOutOfRange {
                field: "coil_temperature_c",
                ..
            })
        ));
    }

    #[test]
    fn validate_rejects_coil_temp_above_max() {
        let mut t = well_formed_frame();
        t.snapshots[0].coil_temperature_c = Some(COIL_TEMPERATURE_MAX_C + 1.0);
        assert!(matches!(
            t.validate(),
            Err(ValidationError::ContactorValueOutOfRange {
                field: "coil_temperature_c",
                ..
            })
        ));
    }

    #[test]
    fn validate_rejects_controller_temp_out_of_range() {
        let mut t = well_formed_frame();
        t.controller_temperature_c = Some(200.0);
        assert!(matches!(
            t.validate(),
            Err(ValidationError::ContactorValueOutOfRange {
                field: "controller_temperature_c",
                ..
            })
        ));
    }

    #[test]
    fn validate_rejects_supply_voltage_below_min() {
        let mut t = well_formed_frame();
        t.controller_supply_voltage_v = Some(CONTROLLER_SUPPLY_VOLTAGE_MIN_V - 0.1);
        assert!(matches!(
            t.validate(),
            Err(ValidationError::ContactorValueOutOfRange {
                field: "controller_supply_voltage_v",
                ..
            })
        ));
    }

    #[test]
    fn validate_rejects_supply_voltage_above_max() {
        let mut t = well_formed_frame();
        t.controller_supply_voltage_v = Some(CONTROLLER_SUPPLY_VOLTAGE_MAX_V + 0.1);
        assert!(matches!(
            t.validate(),
            Err(ValidationError::ContactorValueOutOfRange {
                field: "controller_supply_voltage_v",
                ..
            })
        ));
    }

    #[test]
    fn validate_rejects_nan_supply_voltage() {
        let mut t = well_formed_frame();
        t.controller_supply_voltage_v = Some(f32::NAN);
        assert!(matches!(
            t.validate(),
            Err(ValidationError::ContactorValueOutOfRange {
                field: "controller_supply_voltage_v",
                ..
            })
        ));
    }

    #[test]
    fn validate_accepts_none_optionals() {
        let mut t = well_formed_frame();
        for s in &mut t.snapshots {
            s.coil_current_ma = None;
            s.coil_temperature_c = None;
            s.aux_feedback_matches = None;
            s.cycle_count = None;
            s.last_transition_result = None;
        }
        t.controller_temperature_c = None;
        t.controller_supply_voltage_v = None;
        t.estop_asserted = None;
        assert_eq!(t.validate(), Ok(()));
    }

    // ── validate_for_capabilities ─────────────────────────────────────

    #[test]
    fn capability_check_passes_for_well_formed() {
        let t = well_formed_frame();
        assert_eq!(
            t.validate_for_capabilities(full_caps(), &full_supported_ids()),
            Ok(())
        );
    }

    #[test]
    fn capability_check_detects_missing_id() {
        let mut t = well_formed_frame();
        t.snapshots.retain(|s| s.id != ContactorId::Charge);
        assert!(matches!(
            t.validate_for_capabilities(full_caps(), &full_supported_ids()),
            Err(ValidationError::ContactorSnapshotMissingId { .. })
        ));
    }

    #[test]
    fn capability_check_precharge_requires_precharge_id_in_supported() {
        let t = well_formed_frame();
        // Declare PRECHARGE but omit it from supported_ids — the
        // capability contract is violated even though the snapshot exists.
        let without_precharge = [ContactorId::Main, ContactorId::Charge];
        assert!(matches!(
            t.validate_for_capabilities(ContactorCapability::PRECHARGE, &without_precharge,),
            Err(ValidationError::ContactorCapabilityFieldMissing {
                capability: "PRECHARGE",
                ..
            })
        ));
    }

    #[test]
    fn capability_check_detects_missing_coil_current() {
        let mut t = well_formed_frame();
        t.snapshots[0].coil_current_ma = None;
        assert!(matches!(
            t.validate_for_capabilities(full_caps(), &full_supported_ids()),
            Err(ValidationError::ContactorCapabilityFieldMissing {
                capability: "COIL_CURRENT_MONITOR",
                ..
            })
        ));
    }

    #[test]
    fn capability_check_detects_missing_coil_temperature() {
        let mut t = well_formed_frame();
        t.snapshots[1].coil_temperature_c = None;
        assert!(matches!(
            t.validate_for_capabilities(full_caps(), &full_supported_ids()),
            Err(ValidationError::ContactorCapabilityFieldMissing {
                capability: "COIL_TEMPERATURE",
                ..
            })
        ));
    }

    #[test]
    fn capability_check_detects_missing_aux_feedback() {
        let mut t = well_formed_frame();
        t.snapshots[2].aux_feedback_matches = None;
        assert!(matches!(
            t.validate_for_capabilities(full_caps(), &full_supported_ids()),
            Err(ValidationError::ContactorCapabilityFieldMissing {
                capability: "AUX_FEEDBACK",
                ..
            })
        ));
    }

    #[test]
    fn capability_check_detects_missing_cycle_count() {
        let mut t = well_formed_frame();
        t.snapshots[0].cycle_count = None;
        assert!(matches!(
            t.validate_for_capabilities(full_caps(), &full_supported_ids()),
            Err(ValidationError::ContactorCapabilityFieldMissing {
                capability: "CYCLE_COUNTING",
                ..
            })
        ));
    }

    #[test]
    fn capability_check_detects_missing_controller_temperature() {
        let mut t = well_formed_frame();
        t.controller_temperature_c = None;
        assert!(matches!(
            t.validate_for_capabilities(full_caps(), &full_supported_ids()),
            Err(ValidationError::ContactorCapabilityFieldMissing {
                capability: "CONTROLLER_TEMPERATURE",
                ..
            })
        ));
    }

    #[test]
    fn capability_check_detects_missing_supply_voltage() {
        let mut t = well_formed_frame();
        t.controller_supply_voltage_v = None;
        assert!(matches!(
            t.validate_for_capabilities(full_caps(), &full_supported_ids()),
            Err(ValidationError::ContactorCapabilityFieldMissing {
                capability: "SUPPLY_VOLTAGE_MONITOR",
                ..
            })
        ));
    }

    #[test]
    fn capability_check_detects_missing_estop() {
        let mut t = well_formed_frame();
        t.estop_asserted = None;
        assert!(matches!(
            t.validate_for_capabilities(full_caps(), &full_supported_ids()),
            Err(ValidationError::ContactorCapabilityFieldMissing {
                capability: "EMERGENCY_STOP_INPUT",
                ..
            })
        ));
    }

    #[test]
    fn capability_check_interlock_and_reset_are_declaration_only() {
        // CHARGE_SEPARATION_INTERLOCK and REMOTE_RESET add no field
        // presence requirement — declaring them on a frame with no extra
        // fields MUST still pass.
        let t = well_formed_frame();
        let caps =
            ContactorCapability::CHARGE_SEPARATION_INTERLOCK | ContactorCapability::REMOTE_RESET;
        assert_eq!(
            t.validate_for_capabilities(caps, &full_supported_ids()),
            Ok(()),
        );
    }

    #[test]
    fn capability_check_ignores_undeclared_extras() {
        // Declare no capabilities; optional fields being present MUST NOT fail.
        let caps = ContactorCapability::empty();
        let supported = [ContactorId::Main, ContactorId::Charge];
        let t = ContactorTelemetry {
            timestamp_ms: 0,
            snapshots: vec![
                full_snapshot(ContactorId::Main, ContactorState::Open),
                full_snapshot(ContactorId::Charge, ContactorState::Open),
            ],
            protection_flags: ContactorProtectionFlags::empty(),
            controller_temperature_c: None,
            controller_supply_voltage_v: None,
            estop_asserted: None,
        };
        assert_eq!(t.validate_for_capabilities(caps, &supported), Ok(()));
    }

    // ── Plausibility constants ────────────────────────────────────────

    #[test]
    fn plausibility_constants_are_finite() {
        // Ordering (MIN < MAX, MAX_MA > 0, MIN_V > 0) is checked at
        // compile time via const _: () = assert!(...) in types.rs;
        // finiteness is the only runtime-meaningful check left.
        assert!(COIL_TEMPERATURE_MIN_C.is_finite());
        assert!(COIL_TEMPERATURE_MAX_C.is_finite());
        assert!(COIL_CURRENT_MAX_MA.is_finite());
        assert!(CONTROLLER_SUPPLY_VOLTAGE_MIN_V.is_finite());
        assert!(CONTROLLER_SUPPLY_VOLTAGE_MAX_V.is_finite());
    }

    // ── StubContactorBank — constructor and lifecycle ─────────────────

    fn make_full_stub() -> StubContactorBank {
        StubContactorBank::new(
            "bank_main",
            full_caps(),
            full_supported_ids().to_vec(),
            10.0,
        )
    }

    #[test]
    fn stub_initial_state() {
        let stub = make_full_stub();
        assert_eq!(stub.device_id(), "bank_main");
        assert_eq!(stub.capabilities(), full_caps());
        assert_eq!(stub.supported_ids().len(), 3);
        assert!((stub.update_rate_hz() - 10.0).abs() < f64::EPSILON);
        assert!(stub.latest_telemetry().is_none());
        assert_eq!(stub.health().status, SensorStatus::Ok);
    }

    // ── try_set_telemetry / set_telemetry ─────────────────────────────

    #[test]
    fn stub_try_set_telemetry_accepts_well_formed() {
        let mut stub = make_full_stub();
        assert!(stub.try_set_telemetry(well_formed_frame()).is_ok());
        assert!(stub.latest_telemetry().is_some());
        assert_eq!(stub.health().last_update_ms, 1_000);
    }

    #[test]
    fn stub_try_set_telemetry_rejects_structural_invalid() {
        let mut stub = make_full_stub();
        let mut bad = well_formed_frame();
        bad.snapshots[0].coil_current_ma = Some(f32::NAN);
        assert!(matches!(
            stub.try_set_telemetry(bad),
            Err(ValidationError::ContactorValueOutOfRange { .. })
        ));
        // Frame must NOT have been stored on rejection.
        assert!(stub.latest_telemetry().is_none());
    }

    #[test]
    fn stub_try_set_telemetry_rejects_capability_contract_violation() {
        let mut stub = make_full_stub();
        let mut bad = well_formed_frame();
        bad.controller_temperature_c = None;
        assert!(matches!(
            stub.try_set_telemetry(bad),
            Err(ValidationError::ContactorCapabilityFieldMissing {
                capability: "CONTROLLER_TEMPERATURE",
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

    // ── set_health / clear ────────────────────────────────────────────

    #[test]
    fn stub_set_health_overrides_default() {
        let mut stub = make_full_stub();
        let err_health = SensorHealth {
            status: SensorStatus::Error,
            last_update_ms: 0,
            error_count: 3,
        };
        stub.set_health(err_health);
        assert_eq!(stub.health().status, SensorStatus::Error);
        assert_eq!(stub.health().error_count, 3);
    }

    #[test]
    fn stub_clear_drops_telemetry_and_desired_state() {
        let mut stub = make_full_stub();
        stub.try_set_telemetry(well_formed_frame()).unwrap();
        stub.set_desired_state(ContactorId::Main, RequestableState::Closed)
            .unwrap();
        assert!(stub.latest_telemetry().is_some());
        assert!(stub.desired_state(ContactorId::Main).is_some());
        stub.clear();
        assert!(stub.latest_telemetry().is_none());
        assert!(stub.desired_state(ContactorId::Main).is_none());
    }

    // ── idle_frame factory ────────────────────────────────────────────

    #[test]
    fn stub_idle_frame_passes_all_validation() {
        let ids = full_supported_ids();
        let frame = StubContactorBank::idle_frame(full_caps(), &ids, 0);
        assert_eq!(frame.validate(), Ok(()));
        assert_eq!(frame.validate_for_capabilities(full_caps(), &ids), Ok(()));
        assert_eq!(frame.protection_flags, ContactorProtectionFlags::empty());
        assert_eq!(frame.snapshots.len(), 3);
        for s in &frame.snapshots {
            assert_eq!(s.state, ContactorState::Open);
            assert_eq!(s.last_transition_result, None);
        }
    }

    #[test]
    fn stub_idle_frame_skips_optionals_when_capability_absent() {
        let caps = ContactorCapability::empty();
        let ids = [ContactorId::Main];
        let frame = StubContactorBank::idle_frame(caps, &ids, 0);
        assert!(frame.controller_temperature_c.is_none());
        assert!(frame.controller_supply_voltage_v.is_none());
        assert!(frame.estop_asserted.is_none());
        for s in &frame.snapshots {
            assert!(s.coil_current_ma.is_none());
            assert!(s.coil_temperature_c.is_none());
            assert!(s.aux_feedback_matches.is_none());
            assert!(s.cycle_count.is_none());
        }
        assert_eq!(frame.validate(), Ok(()));
        assert_eq!(frame.validate_for_capabilities(caps, &ids), Ok(()));
    }

    #[test]
    fn stub_idle_frame_populates_optionals_per_capability() {
        let caps = ContactorCapability::COIL_TEMPERATURE
            | ContactorCapability::CONTROLLER_TEMPERATURE
            | ContactorCapability::SUPPLY_VOLTAGE_MONITOR;
        let ids = [ContactorId::Main];
        let frame = StubContactorBank::idle_frame(caps, &ids, 0);
        assert!(frame.snapshots[0].coil_temperature_c.is_some());
        assert!(frame.snapshots[0].coil_current_ma.is_none()); // not declared
        assert!(frame.controller_temperature_c.is_some());
        assert!(frame.controller_supply_voltage_v.is_some());
        assert!(frame.estop_asserted.is_none()); // not declared
    }

    // ── inject_weld ───────────────────────────────────────────────────

    #[test]
    fn stub_inject_weld_sets_state_and_flag() {
        let mut stub = make_full_stub();
        stub.try_set_telemetry(well_formed_frame()).unwrap();
        stub.inject_weld(ContactorId::Main).unwrap();
        let t = stub.latest_telemetry().unwrap();
        let main = t
            .snapshots
            .iter()
            .find(|s| s.id == ContactorId::Main)
            .expect("Main snapshot present");
        assert_eq!(main.state, ContactorState::Welded);
        assert_eq!(
            main.last_transition_result,
            Some(TransitionResult::Rejected)
        );
        assert!(
            t.protection_flags
                .contains(ContactorProtectionFlags::WELD_DETECTED)
        );
    }

    #[test]
    fn stub_inject_weld_without_telemetry_errors() {
        let mut stub = make_full_stub();
        assert_eq!(
            stub.inject_weld(ContactorId::Main),
            Err(StubInjectionError::NoTelemetryCached),
        );
    }

    #[test]
    fn stub_inject_weld_unsupported_id_errors() {
        // Stub has only Main in supported_ids, but we inject telemetry
        // for Main and try to weld Charge — which is not present.
        let caps = ContactorCapability::empty();
        let mut stub = StubContactorBank::new("bank", caps, vec![ContactorId::Main], 10.0);
        let frame = StubContactorBank::idle_frame(caps, &[ContactorId::Main], 0);
        stub.try_set_telemetry(frame).unwrap();
        assert_eq!(
            stub.inject_weld(ContactorId::Charge),
            Err(StubInjectionError::UnsupportedId),
        );
    }

    // ── inject_fault ──────────────────────────────────────────────────

    #[test]
    fn stub_inject_fault_ors_into_existing_flags() {
        let mut stub = make_full_stub();
        stub.try_set_telemetry(well_formed_frame()).unwrap();
        stub.inject_fault(ContactorProtectionFlags::PRECHARGE_TIMEOUT)
            .unwrap();
        stub.inject_fault(ContactorProtectionFlags::CONTROLLER_COMM_LOSS)
            .unwrap();
        let t = stub.latest_telemetry().unwrap();
        assert!(
            t.protection_flags
                .contains(ContactorProtectionFlags::PRECHARGE_TIMEOUT)
        );
        assert!(
            t.protection_flags
                .contains(ContactorProtectionFlags::CONTROLLER_COMM_LOSS)
        );
    }

    #[test]
    fn stub_inject_fault_without_telemetry_errors() {
        let mut stub = make_full_stub();
        assert_eq!(
            stub.inject_fault(ContactorProtectionFlags::COIL_OVERCURRENT),
            Err(StubInjectionError::NoTelemetryCached),
        );
    }

    // ── ContactorPort command API ─────────────────────────────────────

    #[test]
    fn stub_set_desired_state_records_and_reads_back() {
        let mut stub = make_full_stub();
        assert!(stub.desired_state(ContactorId::Main).is_none());
        stub.set_desired_state(ContactorId::Main, RequestableState::Closed)
            .unwrap();
        assert_eq!(
            stub.desired_state(ContactorId::Main),
            Some(RequestableState::Closed),
        );
    }

    #[test]
    fn stub_set_desired_state_is_idempotent() {
        let mut stub = make_full_stub();
        for _ in 0..5 {
            stub.set_desired_state(ContactorId::Main, RequestableState::Closed)
                .unwrap();
        }
        assert_eq!(
            stub.desired_state(ContactorId::Main),
            Some(RequestableState::Closed),
        );
    }

    #[test]
    fn stub_set_desired_state_rejects_unknown_id() {
        let mut stub = StubContactorBank::new("bank", full_caps(), vec![ContactorId::Main], 10.0);
        assert!(matches!(
            stub.set_desired_state(ContactorId::Charge, RequestableState::Closed),
            Err(ContactorCommandError::UnknownId { .. })
        ));
    }

    #[test]
    fn stub_desired_state_unknown_id_returns_none() {
        let stub = StubContactorBank::new("bank", full_caps(), vec![ContactorId::Main], 10.0);
        assert!(stub.desired_state(ContactorId::Charge).is_none());
    }

    // ── reset_bank ────────────────────────────────────────────────────

    #[test]
    fn stub_reset_bank_errors_when_capability_missing() {
        let caps = full_caps() - ContactorCapability::REMOTE_RESET;
        let mut stub = StubContactorBank::new("bank", caps, full_supported_ids().to_vec(), 10.0);
        assert!(matches!(
            stub.reset_bank(),
            Err(ContactorCommandError::CapabilityMissing {
                capability: "REMOTE_RESET",
            })
        ));
    }

    #[test]
    fn stub_reset_bank_clears_desired_when_capability_declared() {
        let mut stub = make_full_stub();
        stub.set_desired_state(ContactorId::Main, RequestableState::Closed)
            .unwrap();
        stub.set_desired_state(ContactorId::Charge, RequestableState::Open)
            .unwrap();
        assert!(stub.desired_state(ContactorId::Main).is_some());
        stub.reset_bank().unwrap();
        assert!(stub.desired_state(ContactorId::Main).is_none());
        assert!(stub.desired_state(ContactorId::Charge).is_none());
    }

    // ── Trait object safety ───────────────────────────────────────────

    #[test]
    fn contactor_port_is_object_safe() {
        let stub = make_full_stub();
        let port: Box<dyn ContactorPort> = Box::new(stub);
        assert_eq!(port.device_id(), "bank_main");
        assert_eq!(port.supported_ids().len(), 3);
        assert!((port.update_rate_hz() - 10.0).abs() < f64::EPSILON);
        assert!(port.latest_telemetry().is_none());
    }

    #[test]
    fn dyn_port_dispatches_command_to_underlying_stub() {
        let stub = make_full_stub();
        let mut port: Box<dyn ContactorPort> = Box::new(stub);
        port.set_desired_state(ContactorId::Main, RequestableState::Closed)
            .unwrap();
        assert_eq!(
            port.desired_state(ContactorId::Main),
            Some(RequestableState::Closed),
        );
    }

    #[test]
    fn dyn_port_reset_bank_default_impl_without_override() {
        // Construct a minimal hand-rolled port that relies on the default
        // `reset_bank` impl — this proves the default returns
        // `CapabilityMissing` even when the implementor forgets to
        // override.
        struct MinimalPort {
            name: String,
        }
        impl DeviceInfo for MinimalPort {
            fn device_id(&self) -> &str {
                &self.name
            }
            fn update_rate_hz(&self) -> f64 {
                1.0
            }
            fn health(&self) -> SensorHealth {
                SensorHealth::ok(0)
            }
        }
        impl ContactorPort for MinimalPort {
            fn capabilities(&self) -> ContactorCapability {
                ContactorCapability::empty()
            }
            fn supported_ids(&self) -> &[ContactorId] {
                &[]
            }
            fn latest_telemetry(&self) -> Option<&ContactorTelemetry> {
                None
            }
            fn set_desired_state(
                &mut self,
                _id: ContactorId,
                _state: RequestableState,
            ) -> Result<(), ContactorCommandError> {
                Ok(())
            }
            fn desired_state(&self, _id: ContactorId) -> Option<RequestableState> {
                None
            }
        }

        let mut port: Box<dyn ContactorPort> = Box::new(MinimalPort {
            name: "min".to_string(),
        });
        assert!(matches!(
            port.reset_bank(),
            Err(ContactorCommandError::CapabilityMissing {
                capability: "REMOTE_RESET",
            })
        ));
    }

    // ── ContactorCommandError display ─────────────────────────────────

    #[test]
    fn command_error_display_includes_context() {
        let e = ContactorCommandError::UnknownId {
            id: "Custom(9)".to_string(),
        };
        assert!(format!("{e}").contains("Custom(9)"));

        let e = ContactorCommandError::InvalidTargetState {
            id: "Main".to_string(),
            state: ContactorState::Welded,
        };
        assert!(format!("{e}").contains("Main"));
        assert!(format!("{e}").contains("Welded"));

        let e = ContactorCommandError::CapabilityMissing {
            capability: "REMOTE_RESET",
        };
        assert!(format!("{e}").contains("REMOTE_RESET"));
    }
}
