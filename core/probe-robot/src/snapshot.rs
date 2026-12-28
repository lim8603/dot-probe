//! Safety-oriented projections of device telemetry.
//!
//! [`BatteryStatus`] and [`ContactorBankStatus`] are lean views consumed by
//! the safety thread, power envelope, and charge-progress monitor. They
//! expose only the fields those monitors actually need, avoiding a hard
//! dependency on the full [`BmsTelemetry`] / [`ContactorTelemetry`] struct
//! shape from [`probe_device`].
//!
//! Conversion from raw telemetry is explicit ([`BatteryStatus::from_frame`] /
//! `From<&ContactorTelemetry>`), and happens once per safety tick — the
//! safety thread does not walk the full telemetry frame itself.

use probe_device::bms::{BmsCapability, BmsProtectionFlags, BmsTelemetry, ChargeState};
use probe_device::contactor::{
    ContactorId, ContactorProtectionFlags, ContactorState, ContactorTelemetry,
};
use probe_device::protective_stop::{ProtectiveStopPort, SafetyZone, SelfTest};

/// Lean battery status for safety / power envelope consumers.
///
/// Derived from a [`BmsTelemetry`] frame. Carries the preferred `SoC`
/// (estimator-corrected when available), the worst-case cell temperature
/// (for derate decisions), and the protection / charge-state flags.
///
/// [`from_frame`](Self::from_frame) says how a frame's temperatures, present or
/// not, become `max_cell_temp_c`. Consumers that need the original raw frame should
/// hold a reference to the [`BmsTelemetry`] separately.
///
/// # Pack topology (single-pack, aggregated view)
///
/// Today every field is a single scalar — the baseline assumption is a
/// single battery pack. Multi-pack topologies (e.g. humanoid hot-swap
/// with two parallel packs) are expected to be surfaced via the
/// [`BmsPort`](probe_device::bms::BmsPort) implementation, which
/// aggregates per-pack telemetry into one [`BmsTelemetry`] frame before
/// the conversion runs. This keeps the safety / envelope path
/// pack-count agnostic. Multi-pack / hot-swap support will decide the
/// aggregation rules (min `SoC`, summed `DCL`, worst-case temperature,
/// swap-transient handling, …) and may introduce a `PackStatus` sub-struct that this
/// type wraps. The current consumers should not assume pack count = 1,
/// only that the fields describe whatever the adapter layer calls
/// "the battery".
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BatteryStatus {
    /// Timestamp of the underlying telemetry frame (ms, monotonic).
    pub timestamp_ms: u64,
    /// Preferred State of Charge in `[0.0, 1.0]` — estimator-corrected
    /// when `soc_estimated` was `Some`, otherwise `soc_reported`.
    pub preferred_soc: f32,
    /// Pack terminal voltage (V). Non-negative.
    pub pack_voltage_v: f32,
    /// Instantaneous pack current (A). Positive = discharging, negative =
    /// charging (matches [`BmsTelemetry::pack_current_a`] convention).
    pub pack_current_a: f32,
    /// Worst-case battery temperature (°C): the hottest of the cells and the pack.
    /// NaN when a declared source is empty or reads NaN, room temperature when the
    /// BMS declares and sends none. See [`from_frame`](Self::from_frame).
    pub max_cell_temp_c: f32,
    /// Active BMS protection / state flags.
    pub protection_flags: BmsProtectionFlags,
    /// Current charge-state machine position.
    pub charge_state: ChargeState,
    /// BMS-reported discharge current limit (A, magnitude). Safety uses
    /// this in preference to the fallback derate table.
    pub discharge_current_limit_a: Option<f32>,
    /// BMS-reported charge current limit (A, magnitude).
    pub charge_current_limit_a: Option<f32>,
}

impl BatteryStatus {
    /// Neutral placeholder — full `SoC`, room temperature, no faults. Used
    /// as the "no BMS wired up" baseline so safety defaults to permissive
    /// (motion allowed) until real telemetry arrives.
    pub const UNKNOWN: Self = Self {
        timestamp_ms: 0,
        preferred_soc: 1.0,
        pack_voltage_v: 0.0,
        pack_current_a: 0.0,
        max_cell_temp_c: ROOM_TEMPERATURE_C,
        protection_flags: BmsProtectionFlags::empty(),
        charge_state: ChargeState::Idle,
        discharge_current_limit_a: None,
        charge_current_limit_a: None,
    };
}

impl BatteryStatus {
    /// Projects a frame from a BMS that declared `capabilities`.
    ///
    /// The temperature is the hottest of the cells and the pack. A source the BMS
    /// declared but left empty, or any reading that is NaN, makes it NaN, which the
    /// safety loop raises as `BATTERY_TEMP_INVALID`: a BMS that said it measures its
    /// temperature and does not has a sensor fault, whichever way its driver shows
    /// it. A BMS that declared no temperature has none to watch; it reads as room
    /// temperature unless it sends one anyway. See ADR-005.
    #[must_use]
    pub fn from_frame(t: &BmsTelemetry, capabilities: BmsCapability) -> Self {
        let preferred_soc = t.soc_estimated.unwrap_or(t.soc_reported);
        let cells = hottest(t.cell_temperatures_c.iter().copied());
        let pack = t.pack_temperature_c;
        let missing = (capabilities.contains(BmsCapability::CELL_TEMPERATURE) && cells.is_none())
            || (capabilities.contains(BmsCapability::PACK_TEMPERATURE) && pack.is_none());
        let max_cell_temp_c = if missing {
            f32::NAN
        } else {
            hottest(cells.into_iter().chain(pack)).unwrap_or(ROOM_TEMPERATURE_C)
        };
        Self {
            timestamp_ms: t.timestamp_ms,
            preferred_soc,
            pack_voltage_v: t.pack_voltage_v,
            pack_current_a: t.pack_current_a,
            max_cell_temp_c,
            protection_flags: t.protection_flags,
            charge_state: t.charge_state,
            discharge_current_limit_a: t.discharge_current_limit_a,
            charge_current_limit_a: t.charge_current_limit_a,
        }
    }
}

/// What a battery with no temperature to watch reads as, in °C: inside every band.
pub(crate) const ROOM_TEMPERATURE_C: f32 = 25.0;

/// The highest of `temps`, NaN when any is: `f32::max` alone would pass over a NaN
/// reading.
fn hottest(temps: impl Iterator<Item = f32>) -> Option<f32> {
    temps.reduce(|a, b| {
        if a.is_nan() || b.is_nan() {
            f32::NAN
        } else {
            a.max(b)
        }
    })
}

/// Lean bank-level contactor status for safety consumers.
///
/// Derived from a [`ContactorTelemetry`] frame. Aggregates per-contactor
/// states by well-known [`ContactorId`] (Main, Charge, Precharge) and
/// surfaces whether any aux-feedback mismatch exists across the bank.
/// Full per-contactor detail remains accessible on the raw telemetry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContactorBankStatus {
    /// Timestamp of the underlying telemetry frame (ms, monotonic).
    pub timestamp_ms: u64,
    /// Main contactor state, if the bank supports it.
    pub main_state: Option<ContactorState>,
    /// Charge contactor state, if the bank supports it.
    pub charge_state: Option<ContactorState>,
    /// Whether the charge contactor's auxiliary contact agrees with
    /// [`Self::charge_state`]: `None` when the bank reports no auxiliary contact for
    /// it. Not debounced, as [`Self::any_aux_mismatch`] is not: the check after a
    /// charge waits for it to agree on the contactor open.
    pub charge_aux_matches: Option<bool>,
    /// Precharge contactor state, if the bank supports it.
    pub precharge_state: Option<ContactorState>,
    /// `true` when at least one snapshot reports
    /// `ContactorSnapshot::aux_feedback_matches` as `Some(false)`. Detail, not a
    /// fault: the snapshots are not debounced and a moving contact disagrees for a
    /// moment. The alarm comes from the bank's debounced `AUX_FEEDBACK_MISMATCH`
    /// flag in [`Self::protection_flags`].
    pub any_aux_mismatch: bool,
    /// Bank-level protection flags.
    pub protection_flags: ContactorProtectionFlags,
    /// E-Stop input asserted. `false` when the capability is not declared
    /// (i.e. the bank does not route an E-Stop line) — consumers should
    /// pair this with the `EMERGENCY_STOP_INPUT` capability to decide
    /// whether absence of assertion is authoritative.
    pub estop_asserted: bool,
}

impl ContactorBankStatus {
    /// Neutral placeholder — no contactors wired up, no faults. Motion
    /// is allowed because `charge_state` is `None` (not conducting).
    pub const UNKNOWN: Self = Self {
        timestamp_ms: 0,
        main_state: None,
        charge_state: None,
        charge_aux_matches: None,
        precharge_state: None,
        any_aux_mismatch: false,
        protection_flags: ContactorProtectionFlags::empty(),
        estop_asserted: false,
    };

    /// `true` when the Main contactor is in `Closed` state (driver
    /// retains open-on-command authority).
    #[must_use]
    pub fn main_controllably_closed(&self) -> bool {
        matches!(self.main_state, Some(s) if s.is_controllably_closed())
    }

    /// `true` when the Main contactor is physically conducting — either
    /// [`ContactorState::Closed`] or [`ContactorState::Welded`].
    #[must_use]
    pub fn main_conducting(&self) -> bool {
        matches!(self.main_state, Some(s) if s.is_conducting())
    }

    /// `true` when the Charge contactor is physically conducting. This is
    /// the predicate safety-interlock uses to block motion while the
    /// charger is electrically coupled.
    #[must_use]
    pub fn charge_conducting(&self) -> bool {
        matches!(self.charge_state, Some(s) if s.is_conducting())
    }

    /// `true` when any tracked contactor is in the
    /// [`ContactorState::Welded`] terminal state.
    #[must_use]
    pub fn any_welded(&self) -> bool {
        [self.main_state, self.charge_state, self.precharge_state]
            .iter()
            .any(|s| matches!(s, Some(ContactorState::Welded)))
    }
}

impl From<&ContactorTelemetry> for ContactorBankStatus {
    fn from(t: &ContactorTelemetry) -> Self {
        let mut main_state = None;
        let mut charge_state = None;
        let mut charge_aux_matches = None;
        let mut precharge_state = None;
        let mut any_aux_mismatch = false;
        for snap in &t.snapshots {
            match snap.id {
                ContactorId::Main => main_state = Some(snap.state),
                ContactorId::Charge => {
                    charge_state = Some(snap.state);
                    charge_aux_matches = snap.aux_feedback_matches;
                }
                ContactorId::Precharge => precharge_state = Some(snap.state),
                ContactorId::Custom(_) => {}
            }
            if snap.aux_feedback_matches == Some(false) {
                any_aux_mismatch = true;
            }
        }
        Self {
            timestamp_ms: t.timestamp_ms,
            main_state,
            charge_state,
            charge_aux_matches,
            precharge_state,
            any_aux_mismatch,
            protection_flags: t.protection_flags,
            estop_asserted: t.estop_asserted.unwrap_or(false),
        }
    }
}

/// What a protective-stop device (a safety scanner, or the safety controller in front
/// of several) last reported: its wired E-Stop input, the breached fields, the field
/// set it confirmed and its self test. Copied on the device thread after every read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each flag is a separate signal the device reports, not states of one machine"
)]
pub struct ProtectiveFieldStatus {
    pub estop: bool,
    pub hw_protective: bool,
    pub sw_protective: bool,
    /// Bit `i` for warning field `i + 1`, the nearest first.
    pub warnings: u16,
    pub active_set: Option<u8>,
    /// The device's speed monitoring cut the drive.
    pub speed_trip: bool,
    pub self_test: SelfTest,
}

impl ProtectiveFieldStatus {
    /// Nothing reported yet. Not a safe reading: until the device's first frame its
    /// silence pauses the robot, and an unconfirmed field set allows no motion.
    pub const UNKNOWN: Self = Self {
        estop: false,
        hw_protective: false,
        sw_protective: false,
        warnings: 0,
        active_set: None,
        speed_trip: false,
        self_test: SelfTest::NotReported,
    };

    /// Reads `port` as it stands after its last read.
    #[must_use]
    pub fn read<P: ProtectiveStopPort + ?Sized>(port: &P) -> Self {
        Self {
            estop: port.emergency_stop_active(),
            hw_protective: port.is_zone_violated(SafetyZone::HardwareProtective),
            sw_protective: port.is_zone_violated(SafetyZone::SoftwareProtective),
            warnings: port.warning_fields_violated(),
            active_set: port.active_field_set(),
            speed_trip: port.speed_monitor_tripped(),
            self_test: port.self_test(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_device::bms::{BmsCapability, StubBms};
    use probe_device::contactor::{
        ContactorId, ContactorSnapshot, ContactorState, ContactorTelemetry, TransitionResult,
    };

    fn bms_caps_with_soc() -> BmsCapability {
        BmsCapability::SOC_REPORTING | BmsCapability::CELL_VOLTAGE | BmsCapability::CELL_TEMPERATURE
    }

    fn contactor_frame(main: ContactorState, charge: ContactorState) -> ContactorTelemetry {
        ContactorTelemetry {
            timestamp_ms: 500,
            snapshots: vec![
                ContactorSnapshot {
                    id: ContactorId::Main,
                    state: main,
                    coil_current_ma: None,
                    coil_temperature_c: None,
                    aux_feedback_matches: None,
                    cycle_count: None,
                    last_transition_result: Some(TransitionResult::Completed),
                },
                ContactorSnapshot {
                    id: ContactorId::Charge,
                    state: charge,
                    coil_current_ma: None,
                    coil_temperature_c: None,
                    aux_feedback_matches: None,
                    cycle_count: None,
                    last_transition_result: Some(TransitionResult::Completed),
                },
            ],
            protection_flags: ContactorProtectionFlags::empty(),
            controller_temperature_c: None,
            controller_supply_voltage_v: None,
            estop_asserted: None,
        }
    }

    // ── BatteryStatus ─────────────────────────────────────────────────

    #[test]
    fn battery_status_prefers_estimated_soc_when_present() {
        let mut frame = StubBms::idle_frame(bms_caps_with_soc(), 12, 3.7, 0);
        frame.soc_reported = 0.6;
        frame.soc_estimated = Some(0.58);
        let s = BatteryStatus::from_frame(&frame, bms_caps_with_soc());
        assert!((s.preferred_soc - 0.58).abs() < 1e-6);
    }

    #[test]
    fn battery_status_falls_back_to_reported_soc() {
        let mut frame = StubBms::idle_frame(bms_caps_with_soc(), 12, 3.7, 0);
        frame.soc_reported = 0.6;
        frame.soc_estimated = None;
        let s = BatteryStatus::from_frame(&frame, bms_caps_with_soc());
        assert!((s.preferred_soc - 0.6).abs() < 1e-6);
    }

    #[test]
    fn battery_status_max_cell_temp_from_vector() {
        let mut frame = StubBms::idle_frame(bms_caps_with_soc(), 3, 3.7, 0);
        frame.cell_temperatures_c = vec![25.0, 42.0, 31.0];
        let s = BatteryStatus::from_frame(&frame, bms_caps_with_soc());
        assert!((s.max_cell_temp_c - 42.0).abs() < 1e-6);
    }

    #[test]
    fn battery_status_takes_the_pack_temp_when_only_the_pack_is_declared() {
        let caps = BmsCapability::SOC_REPORTING | BmsCapability::PACK_TEMPERATURE;
        let mut frame = StubBms::idle_frame(caps, 12, 3.7, 0);
        frame.pack_temperature_c = Some(37.5);
        let s = BatteryStatus::from_frame(&frame, caps);
        assert!((s.max_cell_temp_c - 37.5).abs() < 1e-6);
    }

    #[test]
    fn battery_status_takes_the_hotter_of_the_cells_and_the_pack() {
        let caps = bms_caps_with_soc() | BmsCapability::PACK_TEMPERATURE;
        let mut frame = StubBms::idle_frame(caps, 3, 3.7, 0);
        frame.cell_temperatures_c = vec![30.0, 31.0, 29.0];
        frame.pack_temperature_c = Some(41.0);
        let s = BatteryStatus::from_frame(&frame, caps);
        assert!((s.max_cell_temp_c - 41.0).abs() < 1e-6);
    }

    #[test]
    fn a_declared_temperature_left_empty_reads_as_a_sensor_fault() {
        let cells = bms_caps_with_soc();
        let mut frame = StubBms::idle_frame(cells, 3, 3.7, 0);
        frame.cell_temperatures_c.clear();
        frame.pack_temperature_c = Some(30.0);
        assert!(
            BatteryStatus::from_frame(&frame, cells)
                .max_cell_temp_c
                .is_nan(),
            "cells declared, the pack's reading does not stand in for them"
        );

        let pack = BmsCapability::SOC_REPORTING | BmsCapability::PACK_TEMPERATURE;
        let mut frame = StubBms::idle_frame(pack, 12, 3.7, 0);
        frame.pack_temperature_c = None;
        assert!(
            BatteryStatus::from_frame(&frame, pack)
                .max_cell_temp_c
                .is_nan()
        );
    }

    #[test]
    fn one_cell_reading_nan_among_good_ones_reads_as_a_sensor_fault() {
        let mut frame = StubBms::idle_frame(bms_caps_with_soc(), 3, 3.7, 0);
        frame.cell_temperatures_c = vec![25.0, f32::NAN, 31.0];
        let s = BatteryStatus::from_frame(&frame, bms_caps_with_soc());
        assert!(s.max_cell_temp_c.is_nan());
    }

    #[test]
    fn a_bms_that_declares_no_temperature_reads_as_room_temperature_or_what_it_sends() {
        let caps = BmsCapability::SOC_REPORTING;
        let mut frame = StubBms::idle_frame(caps, 12, 3.7, 0);
        let s = BatteryStatus::from_frame(&frame, caps);
        assert!((s.max_cell_temp_c - 25.0).abs() < 1e-6);
        frame.pack_temperature_c = Some(33.0);
        let s = BatteryStatus::from_frame(&frame, caps);
        assert!((s.max_cell_temp_c - 33.0).abs() < 1e-6);
    }

    #[test]
    fn battery_status_propagates_current_limits() {
        let caps = bms_caps_with_soc() | BmsCapability::CURRENT_LIMIT_REPORTING;
        let mut frame = StubBms::idle_frame(caps, 12, 3.7, 0);
        frame.discharge_current_limit_a = Some(30.0);
        frame.charge_current_limit_a = Some(10.0);
        let s = BatteryStatus::from_frame(&frame, caps);
        assert_eq!(s.discharge_current_limit_a, Some(30.0));
        assert_eq!(s.charge_current_limit_a, Some(10.0));
    }

    #[test]
    fn battery_status_unknown_baseline_is_permissive() {
        let s = BatteryStatus::UNKNOWN;
        assert!((s.preferred_soc - 1.0).abs() < 1e-6);
        assert_eq!(s.charge_state, ChargeState::Idle);
        assert_eq!(s.protection_flags, BmsProtectionFlags::empty());
    }

    // ── ContactorBankStatus ───────────────────────────────────────────

    #[test]
    fn bank_status_categorises_by_contactor_id() {
        let frame = contactor_frame(ContactorState::Closed, ContactorState::Open);
        let s = ContactorBankStatus::from(&frame);
        assert_eq!(s.main_state, Some(ContactorState::Closed));
        assert_eq!(s.charge_state, Some(ContactorState::Open));
        assert_eq!(s.precharge_state, None);
    }

    #[test]
    fn bank_status_main_controllably_closed_excludes_welded() {
        let a = ContactorBankStatus::from(&contactor_frame(
            ContactorState::Closed,
            ContactorState::Open,
        ));
        let b = ContactorBankStatus::from(&contactor_frame(
            ContactorState::Welded,
            ContactorState::Open,
        ));
        assert!(a.main_controllably_closed());
        assert!(!b.main_controllably_closed());
        // Both still "conducting".
        assert!(a.main_conducting());
        assert!(b.main_conducting());
    }

    #[test]
    fn bank_status_charge_conducting_detects_welded() {
        let s = ContactorBankStatus::from(&contactor_frame(
            ContactorState::Open,
            ContactorState::Welded,
        ));
        assert!(s.charge_conducting());
        assert!(s.any_welded());
    }

    #[test]
    fn bank_status_aggregates_aux_mismatch() {
        let mut frame = contactor_frame(ContactorState::Open, ContactorState::Open);
        frame.snapshots[0].aux_feedback_matches = Some(false);
        frame.snapshots[1].aux_feedback_matches = Some(true);
        let s = ContactorBankStatus::from(&frame);
        assert!(s.any_aux_mismatch);
    }

    #[test]
    fn bank_status_keeps_the_charge_contactors_aux_contact() {
        let mut frame = contactor_frame(ContactorState::Open, ContactorState::Open);
        assert_eq!(ContactorBankStatus::from(&frame).charge_aux_matches, None);
        frame.snapshots[0].aux_feedback_matches = Some(true);
        frame.snapshots[1].aux_feedback_matches = Some(false);
        let s = ContactorBankStatus::from(&frame);
        assert_eq!(
            s.charge_aux_matches,
            Some(false),
            "the charge contactor's own"
        );
    }

    #[test]
    fn bank_status_respects_estop_flag() {
        let mut frame = contactor_frame(ContactorState::Open, ContactorState::Open);
        frame.estop_asserted = Some(true);
        let s = ContactorBankStatus::from(&frame);
        assert!(s.estop_asserted);
    }

    #[test]
    fn bank_status_estop_defaults_false_when_none() {
        let frame = contactor_frame(ContactorState::Open, ContactorState::Open);
        let s = ContactorBankStatus::from(&frame);
        assert!(!s.estop_asserted);
    }

    #[test]
    fn bank_status_custom_ids_are_ignored_for_standard_slots() {
        let mut frame = contactor_frame(ContactorState::Closed, ContactorState::Open);
        frame.snapshots.push(ContactorSnapshot {
            id: ContactorId::Custom(7),
            state: ContactorState::Welded,
            coil_current_ma: None,
            coil_temperature_c: None,
            aux_feedback_matches: None,
            cycle_count: None,
            last_transition_result: None,
        });
        let s = ContactorBankStatus::from(&frame);
        // A custom contactor does not populate the standard slots…
        assert_eq!(s.main_state, Some(ContactorState::Closed));
        assert_eq!(s.charge_state, Some(ContactorState::Open));
        // …and `any_welded` inspects only those slots, so its weld is not
        // reported.
        assert!(!s.any_welded());
    }

    #[test]
    fn bank_status_unknown_baseline_blocks_nothing() {
        let s = ContactorBankStatus::UNKNOWN;
        assert!(!s.main_conducting());
        assert!(!s.charge_conducting());
        assert!(!s.any_welded());
        assert!(!s.estop_asserted);
    }
}
