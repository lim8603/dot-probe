//! BMS / Contactor protection-flag to [`AlarmGrade`] mapping, the
//! bank-level interlock rules that gate motion on battery / contactor
//! state, and the codes of a protective-stop device's fields.
//!
//! These functions are pure — they take a [`BatteryStatus`] /
//! [`ContactorBankStatus`] reference and return the alarm grade (or
//! interlock violation) those inputs imply. They are consumed by the
//! [`SafetyMonitor`](crate::safety::SafetyMonitor) which combines their
//! outputs with E-Stop / critical-fault state.

use probe_device::bms::{BmsProtectionFlags, ChargeState};
use probe_device::contactor::ContactorProtectionFlags;

use crate::alarm::{ActiveAlarms, AlarmCode, WARNING_FIELDS, codes};
use crate::snapshot::{BatteryStatus, ContactorBankStatus, ProtectiveFieldStatus};
use crate::types::AlarmGrade;

/// BMS fault flags and the alarm each raises. Informational state flags
/// (`*_FET_OFF`, `BALANCING_ACTIVE`, `PRE_CHARGE_ACTIVE`) raise nothing.
const BMS_FLAG_ALARMS: [(BmsProtectionFlags, AlarmCode); 21] = [
    (
        BmsProtectionFlags::THERMAL_RUNAWAY,
        codes::BMS_THERMAL_RUNAWAY,
    ),
    (
        BmsProtectionFlags::INTERNAL_FAULT,
        codes::BMS_INTERNAL_FAULT,
    ),
    (
        BmsProtectionFlags::SHORT_CIRCUIT_DISCHARGE,
        codes::BMS_SHORT_CIRCUIT_DISCHARGE,
    ),
    (
        BmsProtectionFlags::CELL_OVERVOLTAGE,
        codes::BMS_CELL_OVERVOLTAGE,
    ),
    (
        BmsProtectionFlags::CELL_UNDERVOLTAGE,
        codes::BMS_CELL_UNDERVOLTAGE,
    ),
    (
        BmsProtectionFlags::CELL_OVERTEMP_CHARGE,
        codes::BMS_CELL_OVERTEMP_CHARGE,
    ),
    (
        BmsProtectionFlags::CELL_OVERTEMP_DISCHARGE,
        codes::BMS_CELL_OVERTEMP_DISCHARGE,
    ),
    (
        BmsProtectionFlags::CELL_UNDERTEMP_CHARGE,
        codes::BMS_CELL_UNDERTEMP_CHARGE,
    ),
    (
        BmsProtectionFlags::CELL_UNDERTEMP_DISCHARGE,
        codes::BMS_CELL_UNDERTEMP_DISCHARGE,
    ),
    (
        BmsProtectionFlags::DISCHARGE_OVERCURRENT,
        codes::BMS_DISCHARGE_OVERCURRENT,
    ),
    (
        BmsProtectionFlags::PACK_OVERVOLTAGE,
        codes::BMS_PACK_OVERVOLTAGE,
    ),
    (
        BmsProtectionFlags::PACK_UNDERVOLTAGE,
        codes::BMS_PACK_UNDERVOLTAGE,
    ),
    (
        BmsProtectionFlags::CELL_OV_WARNING,
        codes::BMS_CELL_OV_WARNING,
    ),
    (
        BmsProtectionFlags::CELL_UV_WARNING,
        codes::BMS_CELL_UV_WARNING,
    ),
    (
        BmsProtectionFlags::CHARGE_OVERCURRENT,
        codes::BMS_CHARGE_OVERCURRENT,
    ),
    (
        BmsProtectionFlags::CELL_IMBALANCE,
        codes::BMS_CELL_IMBALANCE,
    ),
    (
        BmsProtectionFlags::CHARGE_OVERCURRENT_WARNING,
        codes::BMS_CHARGE_OVERCURRENT_WARNING,
    ),
    (
        BmsProtectionFlags::CELL_IMBALANCE_WARNING,
        codes::BMS_CELL_IMBALANCE_WARNING,
    ),
    (
        BmsProtectionFlags::COMMUNICATION_LOST,
        codes::BMS_COMMUNICATION_LOST,
    ),
    (
        BmsProtectionFlags::CALIBRATION_INVALID,
        codes::BMS_CALIBRATION_INVALID,
    ),
    (BmsProtectionFlags::SENSOR_FAULT, codes::BMS_SENSOR_FAULT),
];

/// Contactor bank fault flags and the alarm each raises.
const CONTACTOR_FLAG_ALARMS: [(ContactorProtectionFlags, AlarmCode); 12] = [
    (
        ContactorProtectionFlags::WELD_DETECTED,
        codes::CONTACTOR_WELD_DETECTED,
    ),
    (
        ContactorProtectionFlags::AUX_FEEDBACK_MISMATCH,
        codes::CONTACTOR_AUX_FEEDBACK_MISMATCH,
    ),
    (
        ContactorProtectionFlags::PRECHARGE_TIMEOUT,
        codes::CONTACTOR_PRECHARGE_TIMEOUT,
    ),
    (
        ContactorProtectionFlags::PRECHARGE_VOLTAGE_LOW,
        codes::CONTACTOR_PRECHARGE_VOLTAGE_LOW,
    ),
    (
        ContactorProtectionFlags::COMMAND_TIMEOUT,
        codes::CONTACTOR_COMMAND_TIMEOUT,
    ),
    (
        ContactorProtectionFlags::CONTROLLER_FIRMWARE_FAULT,
        codes::CONTACTOR_CONTROLLER_FIRMWARE_FAULT,
    ),
    (
        ContactorProtectionFlags::COIL_OPEN_CIRCUIT,
        codes::CONTACTOR_COIL_OPEN_CIRCUIT,
    ),
    (
        ContactorProtectionFlags::COIL_OVER_TEMPERATURE,
        codes::CONTACTOR_COIL_OVER_TEMPERATURE,
    ),
    (
        ContactorProtectionFlags::COIL_OVERCURRENT,
        codes::CONTACTOR_COIL_OVERCURRENT,
    ),
    (
        ContactorProtectionFlags::CONTROLLER_COMM_LOSS,
        codes::CONTACTOR_CONTROLLER_COMM_LOSS,
    ),
    (
        ContactorProtectionFlags::CONTROLLER_SUPPLY_LOW,
        codes::CONTACTOR_CONTROLLER_SUPPLY_LOW,
    ),
    (
        ContactorProtectionFlags::CONTROLLER_SUPPLY_HIGH,
        codes::CONTACTOR_CONTROLLER_SUPPLY_HIGH,
    ),
];

/// Raises the alarm of every BMS fault flag set in `flags`.
pub fn raise_bms_alarms(flags: BmsProtectionFlags, out: &mut ActiveAlarms) {
    for (flag, code) in BMS_FLAG_ALARMS {
        if flags.contains(flag) {
            out.raise(code);
        }
    }
}

/// Raises the alarm of every contactor fault flag set on `bank`, the weld alarm when
/// any contactor reports welded before the bank flag latches, and the open-main alarm
/// when the bank reports a main contactor that does not conduct.
pub fn raise_contactor_alarms(bank: &ContactorBankStatus, out: &mut ActiveAlarms) {
    for (flag, code) in CONTACTOR_FLAG_ALARMS {
        if bank.protection_flags.contains(flag) {
            out.raise(code);
        }
    }
    if bank.any_welded() {
        out.raise(codes::CONTACTOR_WELD_DETECTED);
    }
    if bank.main_state.is_some_and(|s| !s.is_conducting()) {
        out.raise(codes::CONTACTOR_MAIN_OPEN);
    }
}

/// Raises the codes of a protective-stop device's report: its wired E-Stop input, its
/// protective fields, its speed-monitoring trip and each breached warning field. A field past the catalog's last
/// warning code raises that last code.
pub fn raise_field_alarms(status: &ProtectiveFieldStatus, out: &mut ActiveAlarms) {
    for (code, on) in [
        (codes::INTERLOCK_ESTOP_INPUT, status.estop),
        (codes::SAFETY_FIELD_HW_PROTECTIVE, status.hw_protective),
        (codes::SAFETY_FIELD_SW_PROTECTIVE, status.sw_protective),
        (codes::SAFETY_SPEED_MONITOR_TRIP, status.speed_trip),
    ] {
        if on {
            out.raise(code);
        }
    }
    let last = WARNING_FIELDS.len() - 1;
    for field in 0..16 {
        if status.warnings & (1 << field) != 0 {
            out.raise(WARNING_FIELDS[field.min(last)]);
        }
    }
}

/// Raises the alarm of every violated interlock rule, not only the first.
pub fn raise_interlock_alarms(
    battery: &BatteryStatus,
    bank: &ContactorBankStatus,
    out: &mut ActiveAlarms,
) {
    if bank.charge_conducting() {
        out.raise(codes::INTERLOCK_CHARGE_CONTACTOR_CONDUCTING);
    }
    if bank.estop_asserted {
        out.raise(codes::INTERLOCK_ESTOP_INPUT);
    }
    if battery_state_blocks_motion(battery) {
        out.raise(codes::INTERLOCK_BATTERY_STATE);
    }
}

fn battery_state_blocks_motion(battery: &BatteryStatus) -> bool {
    matches!(
        battery.charge_state,
        ChargeState::PreCharging | ChargeState::Balancing | ChargeState::Fault,
    )
}

// ── BMS flag → AlarmGrade ─────────────────────────────────────────────

/// Map the active BMS protection flags to the worst-case alarm grade
/// they imply. Informational state flags (`*_FET_OFF`,
/// `BALANCING_ACTIVE`, `PRE_CHARGE_ACTIVE`) are ignored.
///
/// Returns `None` when no fault flags are set.
#[must_use]
pub fn bms_protection_to_grade(flags: BmsProtectionFlags) -> Option<AlarmGrade> {
    let mut active = ActiveAlarms::NONE;
    raise_bms_alarms(flags, &mut active);
    active.worst_by_catalog()
}

// ── Contactor flag → AlarmGrade ───────────────────────────────────────

/// Map the active contactor bank protection flags to their worst-case
/// alarm grade.
///
/// `AUX_FEEDBACK_MISMATCH` / `WELD_DETECTED` are escalated from the flag
/// map when the per-contactor state indicates welded — see
/// [`contactor_state_to_grade`] for that path. This function operates on
/// flag bits alone.
///
/// Returns `None` when no flags are set.
#[must_use]
pub fn contactor_protection_to_grade(flags: ContactorProtectionFlags) -> Option<AlarmGrade> {
    let mut active = ActiveAlarms::NONE;
    for (flag, code) in CONTACTOR_FLAG_ALARMS {
        if flags.contains(flag) {
            active.raise(code);
        }
    }
    active.worst_by_catalog()
}

/// Escalate contactor state to an alarm grade — a welded contactor is
/// always `Critical` regardless of whether the bank-level
/// `WELD_DETECTED` flag has been latched yet.
#[must_use]
pub fn contactor_state_to_grade(bank: &ContactorBankStatus) -> Option<AlarmGrade> {
    if bank.any_welded() {
        Some(AlarmGrade::Critical)
    } else {
        None
    }
}

// ── Interlocks ────────────────────────────────────────────────────────

/// A violated interlock rule that forces motion to zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InterlockViolation {
    /// The charge contactor is conducting. Motion must remain at zero
    /// until the charge cable is electrically separated
    /// (`Charge` → `Open`).
    ChargeContactorConducting,
    /// The bank reported an E-Stop input assertion.
    EmergencyStopInput,
    /// Battery is in a charge-state transient (`PreCharging` /
    /// `Balancing` / `Fault`) that does not permit motion.
    ///
    /// [`ChargeState::Charging`] is intentionally *not* listed: some
    /// BMS adapters flip to `Charging` whenever `pack_current < 0`,
    /// which includes regenerative braking. Electrical coupling to an
    /// external charger is instead judged exclusively by
    /// [`InterlockViolation::ChargeContactorConducting`], so regen
    /// may continue while the charge contactor stays open.
    BatteryStateBlocksMotion,
}

impl InterlockViolation {
    /// Alarm grade a violation should raise. All current rules map to
    /// `Emergency` — a lower grade would allow residual motion and defeat
    /// the interlock.
    #[must_use]
    pub const fn grade(self) -> AlarmGrade {
        AlarmGrade::Emergency
    }
}

/// Pure function that evaluates the three bank-level interlock rules
/// against the current [`BatteryStatus`] / [`ContactorBankStatus`].
///
/// Priority order (first violated rule wins):
///
/// 1. [`InterlockViolation::ChargeContactorConducting`] — electrical
///    hazard; an externally coupled charger must stop motion
///    regardless of the reported BMS state.
/// 2. [`InterlockViolation::EmergencyStopInput`] — upstream wired
///    E-Stop assertion on the contactor bank.
/// 3. [`InterlockViolation::BatteryStateBlocksMotion`] — battery-side
///    transient states (`PreCharging` / `Balancing` / `Fault`).
///    [`ChargeState::Charging`] alone does not block motion — see the
///    variant doc for the regen-braking rationale.
///
/// Returns `None` when no rule is violated.
#[must_use]
pub fn check_interlocks(
    battery: &BatteryStatus,
    bank: &ContactorBankStatus,
) -> Option<InterlockViolation> {
    if bank.charge_conducting() {
        return Some(InterlockViolation::ChargeContactorConducting);
    }
    if bank.estop_asserted {
        return Some(InterlockViolation::EmergencyStopInput);
    }
    if battery_state_blocks_motion(battery) {
        return Some(InterlockViolation::BatteryStateBlocksMotion);
    }
    None
}

/// Whether the active charge-contactor interlock is an **expected charging
/// session** rather than a fault.
///
/// True when the charge contactor is conducting *and* the BMS reports an active
/// charging session ([`ChargeState::Charging`]) — i.e. the robot is parked and
/// plugged in, charging normally. A conducting charge contactor *without* an
/// active charging session (welded contact, unexpected coupling, BMS idle /
/// discharging) returns `false` — that is a genuine electrical hazard.
///
/// # This is presentation metadata only — motion stays gated
///
/// The [`ChargeContactorConducting`](InterlockViolation::ChargeContactorConducting)
/// interlock still forces motion to zero through the unchanged `Emergency`
/// alarm grade (`SafetySpeedLimit::for_grade(Emergency)` = full stop): a robot
/// must never drive while electrically coupled to a charger. This flag does
/// **not** lower the safety grade or relax the interlock. It lets the fleet /
/// control UI render a normally-charging robot as "Charging" instead of a red
/// `Emergency` *fault* alarm.
#[must_use]
pub fn is_expected_charging_interlock(battery: &BatteryStatus, bank: &ContactorBankStatus) -> bool {
    bank.charge_conducting() && battery.charge_state == ChargeState::Charging
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_device::contactor::ContactorState;

    // ── BMS flag mapping ──────────────────────────────────────────────

    #[test]
    fn bms_no_flags_returns_none() {
        assert_eq!(bms_protection_to_grade(BmsProtectionFlags::empty()), None);
    }

    #[test]
    fn bms_thermal_runaway_is_critical() {
        assert_eq!(
            bms_protection_to_grade(BmsProtectionFlags::THERMAL_RUNAWAY),
            Some(AlarmGrade::Critical),
        );
    }

    #[test]
    fn bms_internal_fault_is_critical() {
        assert_eq!(
            bms_protection_to_grade(BmsProtectionFlags::INTERNAL_FAULT),
            Some(AlarmGrade::Critical),
        );
    }

    #[test]
    fn bms_cell_overvoltage_is_emergency() {
        assert_eq!(
            bms_protection_to_grade(BmsProtectionFlags::CELL_OVERVOLTAGE),
            Some(AlarmGrade::Emergency),
        );
    }

    #[test]
    fn bms_cell_undervoltage_is_emergency() {
        assert_eq!(
            bms_protection_to_grade(BmsProtectionFlags::CELL_UNDERVOLTAGE),
            Some(AlarmGrade::Emergency),
        );
    }

    #[test]
    fn bms_cell_overtemp_discharge_is_emergency() {
        assert_eq!(
            bms_protection_to_grade(BmsProtectionFlags::CELL_OVERTEMP_DISCHARGE),
            Some(AlarmGrade::Emergency),
        );
    }

    #[test]
    fn a_protective_stop_report_raises_its_field_codes() {
        let mut out = ActiveAlarms::NONE;
        raise_field_alarms(&ProtectiveFieldStatus::UNKNOWN, &mut out);
        assert!(out.is_empty());

        let status = ProtectiveFieldStatus {
            estop: true,
            hw_protective: true,
            sw_protective: true,
            warnings: 0b1_0010,
            active_set: Some(3),
            speed_trip: true,
            ..ProtectiveFieldStatus::UNKNOWN
        };
        raise_field_alarms(&status, &mut out);
        let raised: Vec<_> = out.iter().collect();
        assert_eq!(
            raised,
            [
                codes::INTERLOCK_ESTOP_INPUT,
                codes::SAFETY_FIELD_HW_PROTECTIVE,
                codes::SAFETY_FIELD_SW_PROTECTIVE,
                codes::SAFETY_FIELD_WARNING_2,
                codes::SAFETY_FIELD_WARNING_4,
                codes::SAFETY_SPEED_MONITOR_TRIP,
            ],
            "field 5 is past the catalog and raises the last warning code"
        );
    }

    #[test]
    fn bms_early_warnings_slow_the_robot() {
        for warning in [
            BmsProtectionFlags::CELL_OV_WARNING,
            BmsProtectionFlags::CELL_UV_WARNING,
            BmsProtectionFlags::CHARGE_OVERCURRENT_WARNING,
            BmsProtectionFlags::CELL_IMBALANCE_WARNING,
        ] {
            assert_eq!(
                bms_protection_to_grade(warning),
                Some(AlarmGrade::Warning),
                "{warning:?}"
            );
        }
    }

    #[test]
    fn bms_trips_wait_for_a_person() {
        for trip in [
            BmsProtectionFlags::CHARGE_OVERCURRENT,
            BmsProtectionFlags::CELL_IMBALANCE,
        ] {
            assert_eq!(
                bms_protection_to_grade(trip),
                Some(AlarmGrade::Emergency),
                "{trip:?}"
            );
        }
    }

    #[test]
    fn bms_communication_lost_is_danger() {
        assert_eq!(
            bms_protection_to_grade(BmsProtectionFlags::COMMUNICATION_LOST),
            Some(AlarmGrade::Danger),
        );
    }

    #[test]
    fn bms_calibration_invalid_is_warning() {
        assert_eq!(
            bms_protection_to_grade(BmsProtectionFlags::CALIBRATION_INVALID),
            Some(AlarmGrade::Warning),
        );
    }

    #[test]
    fn bms_state_flags_not_classified_as_faults() {
        let state_only = BmsProtectionFlags::CHARGE_FET_OFF
            | BmsProtectionFlags::BALANCING_ACTIVE
            | BmsProtectionFlags::PRE_CHARGE_ACTIVE;
        assert_eq!(bms_protection_to_grade(state_only), None);
    }

    #[test]
    fn bms_worst_wins_when_multiple_flags_set() {
        let mixed = BmsProtectionFlags::THERMAL_RUNAWAY
            | BmsProtectionFlags::CELL_OV_WARNING
            | BmsProtectionFlags::CALIBRATION_INVALID;
        // Critical dominates Danger and Warning.
        assert_eq!(bms_protection_to_grade(mixed), Some(AlarmGrade::Critical));
    }

    // ── Contactor flag mapping ────────────────────────────────────────

    #[test]
    fn contactor_no_flags_returns_none() {
        assert_eq!(
            contactor_protection_to_grade(ContactorProtectionFlags::empty()),
            None,
        );
    }

    #[test]
    fn contactor_weld_detected_is_critical() {
        assert_eq!(
            contactor_protection_to_grade(ContactorProtectionFlags::WELD_DETECTED),
            Some(AlarmGrade::Critical),
        );
    }

    #[test]
    fn contactor_aux_mismatch_is_emergency() {
        assert_eq!(
            contactor_protection_to_grade(ContactorProtectionFlags::AUX_FEEDBACK_MISMATCH),
            Some(AlarmGrade::Emergency),
        );
    }

    #[test]
    fn contactor_coil_fault_is_danger() {
        assert_eq!(
            contactor_protection_to_grade(ContactorProtectionFlags::COIL_OVER_TEMPERATURE),
            Some(AlarmGrade::Danger),
        );
    }

    #[test]
    fn contactor_controller_supply_out_of_range_is_danger() {
        assert_eq!(
            contactor_protection_to_grade(ContactorProtectionFlags::CONTROLLER_SUPPLY_LOW),
            Some(AlarmGrade::Danger),
        );
        assert_eq!(
            contactor_protection_to_grade(ContactorProtectionFlags::CONTROLLER_SUPPLY_HIGH),
            Some(AlarmGrade::Danger),
        );
    }

    #[test]
    fn contactor_precharge_timeout_is_emergency() {
        assert_eq!(
            contactor_protection_to_grade(ContactorProtectionFlags::PRECHARGE_TIMEOUT),
            Some(AlarmGrade::Emergency),
        );
    }

    // ── Contactor state mapping ───────────────────────────────────────

    #[test]
    fn contactor_state_welded_is_critical_even_without_flag() {
        let bank = ContactorBankStatus {
            main_state: Some(ContactorState::Welded),
            ..ContactorBankStatus::UNKNOWN
        };
        assert_eq!(contactor_state_to_grade(&bank), Some(AlarmGrade::Critical));
    }

    #[test]
    fn contactor_state_no_welded_returns_none() {
        let bank = ContactorBankStatus {
            main_state: Some(ContactorState::Closed),
            charge_state: Some(ContactorState::Open),
            ..ContactorBankStatus::UNKNOWN
        };
        assert_eq!(contactor_state_to_grade(&bank), None);
    }

    #[test]
    fn a_main_contactor_that_does_not_conduct_raises_the_open_main_alarm() {
        let raised = |main_state| {
            let bank = ContactorBankStatus {
                main_state,
                ..ContactorBankStatus::UNKNOWN
            };
            let mut out = ActiveAlarms::NONE;
            raise_contactor_alarms(&bank, &mut out);
            out.contains(codes::CONTACTOR_MAIN_OPEN)
        };
        for open in [
            ContactorState::Open,
            ContactorState::PreCharging,
            ContactorState::Opening,
            ContactorState::Fault,
        ] {
            assert!(raised(Some(open)), "{open:?}");
        }
        // A welded main still powers the drive; the weld alarm speaks for it.
        for conducting in [ContactorState::Closed, ContactorState::Welded] {
            assert!(!raised(Some(conducting)), "{conducting:?}");
        }
        assert!(!raised(None), "a bank without a main contactor");
        assert_eq!(
            crate::alarm::CATALOG[codes::CONTACTOR_MAIN_OPEN.index()].grade,
            AlarmGrade::Danger,
            "the alarm does not latch: the cause of a cut does",
        );
    }

    // ── Interlocks ────────────────────────────────────────────────────

    fn battery_healthy() -> BatteryStatus {
        BatteryStatus {
            charge_state: ChargeState::Discharging,
            ..BatteryStatus::UNKNOWN
        }
    }

    #[test]
    fn interlock_no_violation_when_healthy() {
        let bank = ContactorBankStatus::UNKNOWN;
        assert_eq!(check_interlocks(&battery_healthy(), &bank), None);
    }

    #[test]
    fn interlock_charge_contactor_closed_violates() {
        let bank = ContactorBankStatus {
            charge_state: Some(ContactorState::Closed),
            ..ContactorBankStatus::UNKNOWN
        };
        assert_eq!(
            check_interlocks(&battery_healthy(), &bank),
            Some(InterlockViolation::ChargeContactorConducting),
        );
    }

    #[test]
    fn interlock_charge_contactor_welded_also_violates() {
        let bank = ContactorBankStatus {
            charge_state: Some(ContactorState::Welded),
            ..ContactorBankStatus::UNKNOWN
        };
        assert_eq!(
            check_interlocks(&battery_healthy(), &bank),
            Some(InterlockViolation::ChargeContactorConducting),
        );
    }

    #[test]
    fn interlock_estop_violates() {
        let bank = ContactorBankStatus {
            estop_asserted: true,
            ..ContactorBankStatus::UNKNOWN
        };
        assert_eq!(
            check_interlocks(&battery_healthy(), &bank),
            Some(InterlockViolation::EmergencyStopInput),
        );
    }

    #[test]
    fn interlock_battery_precharging_blocks_motion() {
        let battery = BatteryStatus {
            charge_state: ChargeState::PreCharging,
            ..BatteryStatus::UNKNOWN
        };
        let bank = ContactorBankStatus::UNKNOWN;
        assert_eq!(
            check_interlocks(&battery, &bank),
            Some(InterlockViolation::BatteryStateBlocksMotion),
        );
    }

    #[test]
    fn interlock_battery_balancing_blocks_motion() {
        let battery = BatteryStatus {
            charge_state: ChargeState::Balancing,
            ..BatteryStatus::UNKNOWN
        };
        let bank = ContactorBankStatus::UNKNOWN;
        assert_eq!(
            check_interlocks(&battery, &bank),
            Some(InterlockViolation::BatteryStateBlocksMotion),
        );
    }

    #[test]
    fn interlock_battery_fault_blocks_motion() {
        let battery = BatteryStatus {
            charge_state: ChargeState::Fault,
            ..BatteryStatus::UNKNOWN
        };
        let bank = ContactorBankStatus::UNKNOWN;
        assert_eq!(
            check_interlocks(&battery, &bank),
            Some(InterlockViolation::BatteryStateBlocksMotion),
        );
    }

    #[test]
    fn interlock_battery_charging_alone_does_not_block_motion() {
        // Regression guard: some BMS adapters flip to `Charging` during
        // regenerative braking (pack_current < 0) while the charge
        // contactor stays open. Interlock must allow motion in that
        // scenario — the contactor path remains the authoritative gate
        // for "externally coupled to a charger".
        let battery = BatteryStatus {
            charge_state: ChargeState::Charging,
            ..BatteryStatus::UNKNOWN
        };
        let bank = ContactorBankStatus::UNKNOWN;
        assert_eq!(check_interlocks(&battery, &bank), None);
    }

    #[test]
    fn interlock_charging_with_contactor_closed_is_electrical_hazard() {
        // The other half of the regen split: when the charge contactor
        // *is* closed, the hazard is real and must trip — via the
        // contactor rule, not the battery-state rule.
        let battery = BatteryStatus {
            charge_state: ChargeState::Charging,
            ..BatteryStatus::UNKNOWN
        };
        let bank = ContactorBankStatus {
            charge_state: Some(ContactorState::Closed),
            ..ContactorBankStatus::UNKNOWN
        };
        assert_eq!(
            check_interlocks(&battery, &bank),
            Some(InterlockViolation::ChargeContactorConducting),
        );
    }

    #[test]
    fn interlock_charge_wins_over_estop_and_battery() {
        // Priority check: charge-conducting is evaluated first.
        let battery = BatteryStatus {
            charge_state: ChargeState::Fault,
            ..BatteryStatus::UNKNOWN
        };
        let bank = ContactorBankStatus {
            charge_state: Some(ContactorState::Closed),
            estop_asserted: true,
            ..ContactorBankStatus::UNKNOWN
        };
        assert_eq!(
            check_interlocks(&battery, &bank),
            Some(InterlockViolation::ChargeContactorConducting),
        );
    }

    #[test]
    fn interlock_violation_grade_is_emergency() {
        for v in [
            InterlockViolation::ChargeContactorConducting,
            InterlockViolation::EmergencyStopInput,
            InterlockViolation::BatteryStateBlocksMotion,
        ] {
            assert_eq!(v.grade(), AlarmGrade::Emergency);
        }
    }

    // ── Expected charging interlock ─────────────────────────

    #[test]
    fn expected_charging_interlock_true_when_conducting_and_charging() {
        // Parked + plugged in + BMS charging = the normal charging session.
        let battery = BatteryStatus {
            charge_state: ChargeState::Charging,
            ..BatteryStatus::UNKNOWN
        };
        let bank = ContactorBankStatus {
            charge_state: Some(ContactorState::Closed),
            ..ContactorBankStatus::UNKNOWN
        };
        // The interlock still trips (motion stays gated) ...
        assert_eq!(
            check_interlocks(&battery, &bank),
            Some(InterlockViolation::ChargeContactorConducting),
        );
        // ... but it is flagged as an EXPECTED charging interlock.
        assert!(is_expected_charging_interlock(&battery, &bank));
    }

    #[test]
    fn expected_charging_interlock_false_when_conducting_but_not_charging() {
        // Conducting charge contactor without an active charging session
        // (welded contact / unexpected coupling) is a genuine hazard.
        let bank = ContactorBankStatus {
            charge_state: Some(ContactorState::Closed),
            ..ContactorBankStatus::UNKNOWN
        };
        for state in [
            ChargeState::Idle,
            ChargeState::Discharging,
            ChargeState::Fault,
        ] {
            let battery = BatteryStatus {
                charge_state: state,
                ..BatteryStatus::UNKNOWN
            };
            assert!(
                !is_expected_charging_interlock(&battery, &bank),
                "charge_state {state:?} with a closed contactor must NOT be expected",
            );
        }
    }

    #[test]
    fn expected_charging_interlock_false_when_contactor_open() {
        // Charging current can flow with the *charge* contactor open during
        // regen; without a conducting charge contactor there is no interlock
        // to explain, so the flag is false.
        let battery = BatteryStatus {
            charge_state: ChargeState::Charging,
            ..BatteryStatus::UNKNOWN
        };
        let bank = ContactorBankStatus {
            charge_state: Some(ContactorState::Open),
            ..ContactorBankStatus::UNKNOWN
        };
        assert!(!is_expected_charging_interlock(&battery, &bank));
    }
}
