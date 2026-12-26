//! High-level health / demand signals published from the robot to fleet.
//!
//! [`HealthDemand`] is the periodic structure safety publishes alongside
//! its [`AlarmGrade`](crate::types::AlarmGrade). It carries three orthogonal
//! concerns the fleet can act on independently:
//!
//! - [`ChargeDemand`] — "I need charging" requests; the fleet orchestrates the
//!   actual recall and charge task.
//! - [`ThermalDemand`] — battery thermal situation; fleet may dispatch the
//!   robot to an isolation zone on `Isolate`, alert operators on
//!   `Evacuate`.
//! - [`ServiceDemand`] — non-thermal service needs: protection trip,
//!   calibration loss, charger not progressing.
//!
//! The enums are ordered by severity (lowest variant = no demand, highest
//! variant = most urgent) so consumers may compare or take `max` to
//! aggregate across monitors.

use probe_device::bms::BmsProtectionFlags;
use serde::{Deserialize, Serialize};

use crate::battery_temperature::BatteryTemperatureLimits;
use crate::charge_progress::ChargeProgressFault;
use crate::snapshot::BatteryStatus;

/// Charging-related demand signal.
///
/// Ordered by urgency; `None` is the operational baseline, higher
/// variants request progressively faster fleet response.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Default,
)]
pub enum ChargeDemand {
    /// `SoC` healthy, no request.
    #[default]
    None,
    /// `SoC` entered the caution band — fleet may schedule a top-up when
    /// convenient.
    Caution,
    /// `SoC` entered the warning band — fleet should prefer a top-up over
    /// new missions.
    Warning,
    /// `SoC` entered the danger band — fleet must prioritise recall.
    Danger,
}

/// Thermal demand signal.
///
/// Ordered by urgency. `Isolate` / `Evacuate` are the critical cases
/// that warrant fleet-side dispatch to an isolation area (`Isolate`) or
/// human intervention (`Evacuate`). Both are paired with a robot-local
/// [`AlarmGrade`](crate::types::AlarmGrade) — the robot itself degrades
/// or stops even without fleet response.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Default,
)]
pub enum ThermalDemand {
    /// Cell temperature within the nominal operating band.
    #[default]
    None,
    /// Cell temperature entered the warm band (45–50 °C) — fleet should
    /// monitor but motion continues at reduced envelope.
    Monitor,
    /// Cell temperature crossed the hot or cold safety threshold — fleet
    /// should dispatch the robot to a designated isolation zone.
    Isolate,
    /// Thermal runaway suspected — operators must be alerted. The robot
    /// self-stops (Critical) regardless of fleet action.
    Evacuate,
}

/// Non-thermal service demand signal.
///
/// Ordered by urgency; the robot raises at most one concern per
/// category at a time (consumers that need to see multiple should
/// inspect the underlying protection flags).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Default,
)]
pub enum ServiceDemand {
    /// No service request.
    #[default]
    None,
    /// `SoC` counter, cell reference, or similar calibration data went
    /// stale — robot continues on degraded estimates until serviced.
    CalibrationInvalid,
    /// Charge session is not progressing (`SoC` stagnant or no current
    /// flow while Charging). Fleet should release this charger and
    /// re-dispatch.
    ChargerNotProgressing,
    /// A BMS or contactor protection trip was latched — the robot is
    /// operating on the fail-safe envelope (or stopped). Serviceability
    /// check required before returning to normal duty.
    ProtectionTripped,
}

/// Aggregate robot-to-fleet health demand.
///
/// Published periodically (1–5 Hz) alongside the raw telemetry stream.
/// Fleet consumers read the three orthogonal fields independently — a
/// robot may simultaneously request charging (`ChargeDemand::Warning`),
/// flag a thermal concern (`ThermalDemand::Monitor`), and surface no
/// service issue (`ServiceDemand::None`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub struct HealthDemand {
    /// Charging-related demand.
    pub charge: ChargeDemand,
    /// Thermal demand.
    pub thermal: ThermalDemand,
    /// Non-thermal service demand.
    pub service: ServiceDemand,
}

impl HealthDemand {
    /// Operational baseline — no demands on any axis.
    pub const NONE: Self = Self {
        charge: ChargeDemand::None,
        thermal: ThermalDemand::None,
        service: ServiceDemand::None,
    };

    /// `true` when any demand axis is non-`None`.
    #[must_use]
    pub const fn has_any_demand(&self) -> bool {
        !matches!(self.charge, ChargeDemand::None)
            || !matches!(self.thermal, ThermalDemand::None)
            || !matches!(self.service, ServiceDemand::None)
    }

    /// Pointwise max across two demand records — useful when merging
    /// outputs from multiple monitors.
    #[must_use]
    pub fn union(self, other: Self) -> Self {
        Self {
            charge: self.charge.max(other.charge),
            thermal: self.thermal.max(other.thermal),
            service: self.service.max(other.service),
        }
    }

    /// Assemble a fleet-facing demand record from the raw signals the
    /// safety thread already has on hand each tick.
    ///
    /// The three axes are computed independently:
    ///
    /// - `charge` — from the battery's preferred `SoC` compared against
    ///   [`SocThresholds`]. Callers typically pass the same thresholds
    ///   the [`SafetyMonitor`](crate::safety::SafetyMonitor) uses, so
    ///   demand transitions line up with local safety grade changes.
    /// - `thermal` — from the battery's worst-case cell temperature against
    ///   the limits its alarms are raised at, and the `THERMAL_RUNAWAY` flag.
    /// - `service` — from the battery's protection flags and the
    ///   charge-progress monitor's latest fault, in priority order.
    #[must_use]
    pub fn from_signals(
        battery: &BatteryStatus,
        progress_fault: Option<ChargeProgressFault>,
        soc_thresholds: SocThresholds,
        temperature: BatteryTemperatureLimits,
    ) -> Self {
        Self {
            charge: ChargeDemand::from_soc(battery.preferred_soc, soc_thresholds),
            thermal: ThermalDemand::from_battery(battery, temperature),
            service: ServiceDemand::from_signals(battery.protection_flags, progress_fault),
        }
    }
}

// ── SocThresholds ─────────────────────────────────────────────────────

/// `SoC` thresholds used by [`ChargeDemand::from_soc`] to derive
/// [`ChargeDemand`]. Typically these mirror the equivalent thresholds
/// on the [`SafetyMonitor`](crate::safety::SafetyMonitor) so that
/// fleet-visible demand transitions line up with local alarm grade
/// changes.
///
/// The thresholds follow the same ordering invariant as the safety
/// monitor — `danger < warning < caution` — but hysteresis is not
/// re-implemented here: charge demand is an orchestration signal that
/// tolerates a few ticks of flapping more than the motion-gating
/// grade does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SocThresholds {
    /// `SoC` at or below which [`ChargeDemand::Caution`] is requested.
    pub caution: f32,
    /// `SoC` at or below which [`ChargeDemand::Warning`] is requested.
    pub warning: f32,
    /// `SoC` at or below which [`ChargeDemand::Danger`] is requested.
    pub danger: f32,
}

impl Default for SocThresholds {
    /// Mirrors [`SafetyMonitor::new`](crate::safety::SafetyMonitor::new)
    /// defaults so fleet demand and local safety line up out of the box.
    fn default() -> Self {
        Self {
            caution: 0.20,
            warning: 0.15,
            danger: 0.08,
        }
    }
}

// ── ChargeDemand builder ──────────────────────────────────────────────

impl ChargeDemand {
    /// Classify a preferred `SoC` reading into a [`ChargeDemand`] band.
    ///
    /// Ordering: strictly descending by severity. `NaN` / infinite inputs
    /// collapse to [`ChargeDemand::Danger`] so a sensor fault surfaces
    /// as an urgent fleet signal.
    #[must_use]
    pub fn from_soc(soc: f32, thresholds: SocThresholds) -> Self {
        if !soc.is_finite() {
            return Self::Danger;
        }
        if soc <= thresholds.danger {
            Self::Danger
        } else if soc <= thresholds.warning {
            Self::Warning
        } else if soc <= thresholds.caution {
            Self::Caution
        } else {
            Self::None
        }
    }
}

// ── ThermalDemand builder ─────────────────────────────────────────────

impl ThermalDemand {
    /// Derive a thermal demand from the battery's worst-case cell
    /// temperature and the `THERMAL_RUNAWAY` protection flag: `Monitor`
    /// above the temperature to watch it from, `Isolate` above the
    /// warning and below the emergency on the cold side.
    ///
    /// `Evacuate` is produced when the runaway flag is set, regardless
    /// of temperature. Out-of-range or non-finite temperatures produce
    /// `Isolate` so an unknown-temperature pack is handled as cold /
    /// hot worst-case until fresh telemetry arrives.
    #[must_use]
    pub fn from_battery(battery: &BatteryStatus, limits: BatteryTemperatureLimits) -> Self {
        if battery
            .protection_flags
            .contains(BmsProtectionFlags::THERMAL_RUNAWAY)
        {
            return Self::Evacuate;
        }
        let temp = f64::from(battery.max_cell_temp_c);
        if !temp.is_finite() {
            return Self::Isolate;
        }
        if !(limits.low_c()..=limits.warning_c()).contains(&temp) {
            Self::Isolate
        } else if temp > limits.watch_c() {
            Self::Monitor
        } else {
            Self::None
        }
    }
}

// ── ServiceDemand builder ─────────────────────────────────────────────

impl ServiceDemand {
    /// Protection flags that indicate a latched trip requiring service
    /// before the pack can return to normal duty. Excludes
    /// `THERMAL_RUNAWAY` — that variant is reported as a [`ThermalDemand`]
    /// instead so the fleet can route the two concerns independently.
    ///
    /// Returns a fresh [`BmsProtectionFlags`] value on each call; the
    /// set is small enough that caching is unnecessary.
    fn protection_trip_mask() -> BmsProtectionFlags {
        BmsProtectionFlags::INTERNAL_FAULT
            | BmsProtectionFlags::SHORT_CIRCUIT_DISCHARGE
            | BmsProtectionFlags::CELL_OVERVOLTAGE
            | BmsProtectionFlags::CELL_UNDERVOLTAGE
            | BmsProtectionFlags::CELL_OVERTEMP_CHARGE
            | BmsProtectionFlags::CELL_OVERTEMP_DISCHARGE
            | BmsProtectionFlags::CELL_UNDERTEMP_CHARGE
            | BmsProtectionFlags::CELL_UNDERTEMP_DISCHARGE
            | BmsProtectionFlags::DISCHARGE_OVERCURRENT
            | BmsProtectionFlags::CHARGE_OVERCURRENT
            | BmsProtectionFlags::PACK_OVERVOLTAGE
            | BmsProtectionFlags::PACK_UNDERVOLTAGE
            | BmsProtectionFlags::SENSOR_FAULT
    }

    /// Protection flags that only degrade trust in estimates (not an
    /// immediate safety concern) — surfaced as
    /// [`ServiceDemand::CalibrationInvalid`] when no higher-severity
    /// service concern is active. A sensor fault is not one of them: it blinds
    /// the pack's protection and stops the robot as a trip does.
    fn calibration_mask() -> BmsProtectionFlags {
        BmsProtectionFlags::CALIBRATION_INVALID
    }

    /// Derive a service demand from `BMS` protection flags and the
    /// latest charge-progress fault, in priority order:
    ///
    /// 1. `ProtectionTripped` — any latched protection trip, or a sensor fault.
    /// 2. `ChargerNotProgressing` — the charge-progress monitor
    ///    produced a fault this tick; `CalibrationInvalid` when that fault is
    ///    the `SoC` running ahead of the charge, a reading not to be trusted
    ///    rather than a charger that does not work.
    /// 3. `CalibrationInvalid` — the calibration flag set.
    /// 4. `None` — no service request.
    #[must_use]
    pub fn from_signals(
        flags: BmsProtectionFlags,
        progress_fault: Option<ChargeProgressFault>,
    ) -> Self {
        if flags.intersects(Self::protection_trip_mask()) {
            return Self::ProtectionTripped;
        }
        match progress_fault {
            Some(ChargeProgressFault::SocAhead { .. }) => return Self::CalibrationInvalid,
            Some(_) => return Self::ChargerNotProgressing,
            None => {}
        }
        if flags.intersects(Self::calibration_mask()) {
            return Self::CalibrationInvalid;
        }
        Self::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_device::bms::{BmsProtectionFlags, ChargeState};

    fn battery_with_soc_and_temp(soc: f32, temp: f32) -> BatteryStatus {
        BatteryStatus {
            preferred_soc: soc,
            max_cell_temp_c: temp,
            charge_state: ChargeState::Discharging,
            ..BatteryStatus::UNKNOWN
        }
    }

    #[test]
    fn demand_default_is_all_none() {
        let d = HealthDemand::default();
        assert_eq!(d, HealthDemand::NONE);
        assert!(!d.has_any_demand());
    }

    #[test]
    fn has_any_demand_detects_each_axis() {
        let charge = HealthDemand {
            charge: ChargeDemand::Caution,
            ..HealthDemand::NONE
        };
        let thermal = HealthDemand {
            thermal: ThermalDemand::Monitor,
            ..HealthDemand::NONE
        };
        let service = HealthDemand {
            service: ServiceDemand::ProtectionTripped,
            ..HealthDemand::NONE
        };
        assert!(charge.has_any_demand());
        assert!(thermal.has_any_demand());
        assert!(service.has_any_demand());
    }

    #[test]
    fn severity_ordering_is_monotonic() {
        assert!(ChargeDemand::None < ChargeDemand::Caution);
        assert!(ChargeDemand::Caution < ChargeDemand::Warning);
        assert!(ChargeDemand::Warning < ChargeDemand::Danger);
        assert!(ThermalDemand::None < ThermalDemand::Monitor);
        assert!(ThermalDemand::Monitor < ThermalDemand::Isolate);
        assert!(ThermalDemand::Isolate < ThermalDemand::Evacuate);
        assert!(ServiceDemand::None < ServiceDemand::CalibrationInvalid);
        assert!(ServiceDemand::CalibrationInvalid < ServiceDemand::ChargerNotProgressing);
        assert!(ServiceDemand::ChargerNotProgressing < ServiceDemand::ProtectionTripped);
    }

    #[test]
    fn union_takes_pointwise_max() {
        let a = HealthDemand {
            charge: ChargeDemand::Caution,
            thermal: ThermalDemand::Monitor,
            service: ServiceDemand::None,
        };
        let b = HealthDemand {
            charge: ChargeDemand::Warning,
            thermal: ThermalDemand::None,
            service: ServiceDemand::ChargerNotProgressing,
        };
        let u = a.union(b);
        assert_eq!(u.charge, ChargeDemand::Warning);
        assert_eq!(u.thermal, ThermalDemand::Monitor);
        assert_eq!(u.service, ServiceDemand::ChargerNotProgressing);
    }

    #[test]
    fn serde_round_trips() {
        let d = HealthDemand {
            charge: ChargeDemand::Danger,
            thermal: ThermalDemand::Isolate,
            service: ServiceDemand::ProtectionTripped,
        };
        let json = serde_json::to_string(&d).unwrap();
        let parsed: HealthDemand = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, d);
    }

    // ── SocThresholds ─────────────────────────────────────────────────

    #[test]
    fn soc_thresholds_default_matches_safety_monitor_defaults() {
        // The intent is that a robot using both `SafetyMonitor::new()` and
        // `SocThresholds::default()` sees demand transitions line up with
        // safety grade transitions. If SafetyMonitor defaults change, this
        // test points at the mirror that also needs updating.
        let t = SocThresholds::default();
        assert!((t.caution - 0.20).abs() < 1e-6);
        assert!((t.warning - 0.15).abs() < 1e-6);
        assert!((t.danger - 0.08).abs() < 1e-6);
    }

    // ── ChargeDemand::from_soc ────────────────────────────────────────

    #[test]
    fn charge_demand_none_above_caution() {
        assert_eq!(
            ChargeDemand::from_soc(0.50, SocThresholds::default()),
            ChargeDemand::None,
        );
    }

    #[test]
    fn charge_demand_caution_at_threshold() {
        // `<=` semantics — exact threshold enters the Caution band.
        assert_eq!(
            ChargeDemand::from_soc(0.20, SocThresholds::default()),
            ChargeDemand::Caution,
        );
    }

    #[test]
    fn charge_demand_warning_at_threshold() {
        assert_eq!(
            ChargeDemand::from_soc(0.15, SocThresholds::default()),
            ChargeDemand::Warning,
        );
    }

    #[test]
    fn charge_demand_danger_at_threshold() {
        assert_eq!(
            ChargeDemand::from_soc(0.08, SocThresholds::default()),
            ChargeDemand::Danger,
        );
    }

    #[test]
    fn charge_demand_nan_soc_is_danger() {
        assert_eq!(
            ChargeDemand::from_soc(f32::NAN, SocThresholds::default()),
            ChargeDemand::Danger,
        );
        assert_eq!(
            ChargeDemand::from_soc(f32::INFINITY, SocThresholds::default()),
            ChargeDemand::Danger,
        );
    }

    #[test]
    fn charge_demand_respects_custom_thresholds() {
        let t = SocThresholds {
            caution: 0.40,
            warning: 0.25,
            danger: 0.10,
        };
        assert_eq!(ChargeDemand::from_soc(0.50, t), ChargeDemand::None);
        assert_eq!(ChargeDemand::from_soc(0.35, t), ChargeDemand::Caution);
        assert_eq!(ChargeDemand::from_soc(0.20, t), ChargeDemand::Warning);
        assert_eq!(ChargeDemand::from_soc(0.05, t), ChargeDemand::Danger);
    }

    // ── ThermalDemand::from_battery ───────────────────────────────────

    #[test]
    fn thermal_demand_none_in_operating_band() {
        let b = battery_with_soc_and_temp(0.8, 25.0);
        assert_eq!(
            ThermalDemand::from_battery(&b, BatteryTemperatureLimits::DEFAULT),
            ThermalDemand::None
        );
    }

    #[test]
    fn thermal_demand_monitor_above_45c() {
        let b = battery_with_soc_and_temp(0.8, 47.0);
        assert_eq!(
            ThermalDemand::from_battery(&b, BatteryTemperatureLimits::DEFAULT),
            ThermalDemand::Monitor
        );
    }

    #[test]
    fn thermal_demand_isolate_above_50c() {
        let b = battery_with_soc_and_temp(0.8, 55.0);
        assert_eq!(
            ThermalDemand::from_battery(&b, BatteryTemperatureLimits::DEFAULT),
            ThermalDemand::Isolate
        );
    }

    #[test]
    fn thermal_demand_isolate_below_minus_10c() {
        let b = battery_with_soc_and_temp(0.8, -15.0);
        assert_eq!(
            ThermalDemand::from_battery(&b, BatteryTemperatureLimits::DEFAULT),
            ThermalDemand::Isolate
        );
    }

    #[test]
    fn thermal_demand_runaway_flag_wins_over_temperature() {
        let mut b = battery_with_soc_and_temp(0.8, 25.0);
        b.protection_flags = BmsProtectionFlags::THERMAL_RUNAWAY;
        assert_eq!(
            ThermalDemand::from_battery(&b, BatteryTemperatureLimits::DEFAULT),
            ThermalDemand::Evacuate
        );
    }

    #[test]
    fn thermal_demand_nan_temp_is_isolate() {
        // Fail-safe: an unreadable thermistor surfaces as an orchestration
        // request to move the robot to isolation, so the fleet can react
        // even though the robot itself doesn't know why.
        let b = battery_with_soc_and_temp(0.8, f32::NAN);
        assert_eq!(
            ThermalDemand::from_battery(&b, BatteryTemperatureLimits::DEFAULT),
            ThermalDemand::Isolate
        );
    }

    // ── ServiceDemand::from_signals ───────────────────────────────────

    #[test]
    fn service_demand_none_when_clean() {
        assert_eq!(
            ServiceDemand::from_signals(BmsProtectionFlags::empty(), None),
            ServiceDemand::None,
        );
    }

    #[test]
    fn service_demand_calibration_only_when_no_trip_or_progress() {
        assert_eq!(
            ServiceDemand::from_signals(BmsProtectionFlags::CALIBRATION_INVALID, None),
            ServiceDemand::CalibrationInvalid,
        );
    }

    #[test]
    fn service_demand_takes_a_sensor_fault_for_a_trip() {
        assert_eq!(
            ServiceDemand::from_signals(BmsProtectionFlags::SENSOR_FAULT, None),
            ServiceDemand::ProtectionTripped,
        );
    }

    #[test]
    fn service_demand_progress_fault_wins_over_calibration() {
        let fault = ChargeProgressFault::SocStagnant {
            elapsed_ms: 300_000,
        };
        assert_eq!(
            ServiceDemand::from_signals(BmsProtectionFlags::CALIBRATION_INVALID, Some(fault)),
            ServiceDemand::ChargerNotProgressing,
        );
    }

    #[test]
    fn service_demand_protection_trip_wins_over_progress_and_calibration() {
        let fault = ChargeProgressFault::NoCurrentFlow { elapsed_ms: 30_000 };
        let flags = BmsProtectionFlags::CELL_OVERVOLTAGE | BmsProtectionFlags::CALIBRATION_INVALID;
        assert_eq!(
            ServiceDemand::from_signals(flags, Some(fault)),
            ServiceDemand::ProtectionTripped,
        );
    }

    #[test]
    fn service_demand_thermal_runaway_not_classified_as_protection_trip() {
        // THERMAL_RUNAWAY is a thermal concern, routed via ThermalDemand.
        // When it is the only flag set, the service axis stays clean.
        assert_eq!(
            ServiceDemand::from_signals(BmsProtectionFlags::THERMAL_RUNAWAY, None),
            ServiceDemand::None,
        );
    }

    // ── HealthDemand::from_signals (integration) ──────────────────────

    #[test]
    fn from_signals_low_soc_hot_pack_trip() {
        let mut b = battery_with_soc_and_temp(0.10, 48.0); // warning / monitor
        b.protection_flags = BmsProtectionFlags::CELL_OVERVOLTAGE;
        let d = HealthDemand::from_signals(
            &b,
            None,
            SocThresholds::default(),
            BatteryTemperatureLimits::DEFAULT,
        );
        assert_eq!(d.charge, ChargeDemand::Warning);
        assert_eq!(d.thermal, ThermalDemand::Monitor);
        assert_eq!(d.service, ServiceDemand::ProtectionTripped);
    }

    #[test]
    fn from_signals_charging_stagnation_during_hot_swap_zone() {
        let b = battery_with_soc_and_temp(0.60, 52.0); // no charge demand, isolate
        let fault = ChargeProgressFault::NoCurrentFlow { elapsed_ms: 30_000 };
        let d = HealthDemand::from_signals(
            &b,
            Some(fault),
            SocThresholds::default(),
            BatteryTemperatureLimits::DEFAULT,
        );
        assert_eq!(d.charge, ChargeDemand::None);
        assert_eq!(d.thermal, ThermalDemand::Isolate);
        assert_eq!(d.service, ServiceDemand::ChargerNotProgressing);
    }

    #[test]
    fn from_signals_healthy_produces_no_demand() {
        let b = battery_with_soc_and_temp(0.80, 25.0);
        let d = HealthDemand::from_signals(
            &b,
            None,
            SocThresholds::default(),
            BatteryTemperatureLimits::DEFAULT,
        );
        assert_eq!(d, HealthDemand::NONE);
        assert!(!d.has_any_demand());
    }

    #[test]
    fn from_signals_runaway_sets_evacuate_even_at_room_temp() {
        let mut b = battery_with_soc_and_temp(0.80, 25.0);
        b.protection_flags = BmsProtectionFlags::THERMAL_RUNAWAY;
        let d = HealthDemand::from_signals(
            &b,
            None,
            SocThresholds::default(),
            BatteryTemperatureLimits::DEFAULT,
        );
        assert_eq!(d.thermal, ThermalDemand::Evacuate);
    }

    // ── ChargeProgressFault::grade ────────────────────────────────────

    #[test]
    fn charge_progress_fault_grade_is_warning() {
        use crate::types::AlarmGrade;
        assert_eq!(
            ChargeProgressFault::SocStagnant { elapsed_ms: 1 }.grade(),
            AlarmGrade::Warning,
        );
        assert_eq!(
            ChargeProgressFault::NoCurrentFlow { elapsed_ms: 1 }.grade(),
            AlarmGrade::Warning,
        );
        assert_eq!(
            ChargeProgressFault::SocAhead {
                gained: 0.05,
                explained: 0.0
            }
            .grade(),
            AlarmGrade::Warning,
        );
    }

    #[test]
    fn a_soc_ahead_of_the_charge_asks_for_its_calibration_not_the_charger() {
        let ahead = Some(ChargeProgressFault::SocAhead {
            gained: 0.05,
            explained: 0.01,
        });
        assert_eq!(
            ServiceDemand::from_signals(BmsProtectionFlags::empty(), ahead),
            ServiceDemand::CalibrationInvalid
        );
        assert_eq!(
            ServiceDemand::from_signals(
                BmsProtectionFlags::empty(),
                Some(ChargeProgressFault::NoCurrentFlow { elapsed_ms: 1 })
            ),
            ServiceDemand::ChargerNotProgressing
        );
    }
}
