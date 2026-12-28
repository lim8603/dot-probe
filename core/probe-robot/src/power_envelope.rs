//! Battery-aware motor output derate — converts the current
//! [`BatteryStatus`] into a [`MotionEnvelope`] that limits acceleration
//! (and optionally velocity) based on the pack's current delivery
//! capability.
//!
//! This module is the acceleration-side counterpart to
//! [`SafetySpeedLimit`](crate::safety::SafetySpeedLimit): where
//! `SafetySpeedLimit` caps velocity magnitude in response to
//! ISO-3691-4 safety grades, [`PowerEnvelope`] caps acceleration in
//! response to `SoC` / cell temperature / DCL. The two compose
//! independently.
//!
//! # Source of truth for current limits
//!
//! When the BMS declares
//! [`BmsCapability::CURRENT_LIMIT_REPORTING`](probe_device::bms::BmsCapability::CURRENT_LIMIT_REPORTING)
//! and publishes `discharge_current_limit_a`, that value is trusted
//! directly — the BMS IC has a better model of the pack than a lookup
//! table. When the capability is absent, `PowerEnvelope` falls back to
//! [`DerateTable`] which maps (`SoC`, max cell temp) to a dimensionless
//! factor in `[0.0, 1.0]`.

use crate::battery_temperature::BatteryTemperatureLimits;
use crate::envelope::MotionEnvelope;
use crate::snapshot::BatteryStatus;

/// Default nominal linear acceleration (m/s²) used when scaling the
/// envelope by a derate factor. Indoor industrial AMRs operate in the
/// 0.5–1.5 m/s² range; `1.0` is a neutral midpoint that consumers may
/// override at construction.
pub const DEFAULT_MAX_LINEAR_ACCEL: f64 = 1.0;

/// Default nominal angular acceleration (rad/s²).
pub const DEFAULT_MAX_ANGULAR_ACCEL: f64 = 1.5;

/// A reasonable default for the ratio of discharge current limit (A)
/// to achievable linear acceleration (m/s²). Safety uses this to
/// translate a BMS-reported DCL into an acceleration cap.
///
/// The default `20 A / (m/s²)` is calibrated for a ~50 kg cargo AMR
/// drawing ~40 A peak at 1 m/s²; callers with a well-characterised
/// drivetrain should supply their own conversion via
/// [`PowerEnvelopeConfig`].
pub const DEFAULT_AMPERES_PER_MPS2: f64 = 20.0;

/// Derate lookup — (`SoC`, max cell temperature) → factor in `[0.0, 1.0]`.
///
/// Used when the BMS does not publish a real-time current limit. The
/// factor is applied multiplicatively to the nominal acceleration cap;
/// a returned `0.0` instructs the consumer to full-stop.
///
/// Temperature and `SoC` each yield a factor and the smaller wins; a
/// temperature in the first two rows returns at once. The temperatures are those the
/// alarms are raised at ([`BatteryTemperatureLimits`]):
///
/// | Condition | Factor |
/// |---|---|
/// | above `emergency_c` or below `low_c` | `0.0` |
/// | above `danger_c` or below 0 °C       | `0.2` |
/// | above `warning_c`                    | `0.5` |
/// | above `watch_c`                      | `0.8` |
/// | `soc < 10 %`                         | `0.5` |
/// | `soc < 20 %`                         | `0.8` |
/// | otherwise                            | `1.0` |
///
/// Only the temperature can force `0.0` or `0.2`: thermal damage is less
/// recoverable than `SoC` depletion.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DerateTable {
    temperature: BatteryTemperatureLimits,
}

/// Below this the cells give and take less current, whatever cold they bear, °C.
const COLD_C: f64 = 0.0;

impl DerateTable {
    #[must_use]
    pub const fn new(temperature: BatteryTemperatureLimits) -> Self {
        Self { temperature }
    }

    /// Look up the derate factor for the given `SoC` and worst-case cell
    /// temperature. `soc` is clamped to `[0, 1]` and `max_cell_temp_c`
    /// is taken at face value (NaN coerces to `0.0` factor).
    #[must_use]
    pub fn lookup(&self, soc: f32, max_cell_temp_c: f32) -> f32 {
        // Fail-safe: NaN temperature → full stop.
        if max_cell_temp_c.is_nan() || soc.is_nan() {
            return 0.0;
        }
        // Temperature — worst-case first.
        let (temp, limits) = (f64::from(max_cell_temp_c), self.temperature);
        if !(limits.low_c()..=limits.emergency_c()).contains(&temp) {
            return 0.0;
        }
        if !(COLD_C..=limits.danger_c()).contains(&temp) {
            return 0.2;
        }
        let temp_factor: f32 = if temp > limits.warning_c() {
            0.5
        } else if temp > limits.watch_c() {
            0.8
        } else {
            1.0
        };
        // SoC — worst-case first.
        let soc_clamped = soc.clamp(0.0, 1.0);
        let soc_factor: f32 = if soc_clamped < 0.10 {
            0.5
        } else if soc_clamped < 0.20 {
            0.8
        } else {
            1.0
        };
        temp_factor.min(soc_factor)
    }
}

// ── PowerEnvelope ─────────────────────────────────────────────────────

/// Configuration for the power-envelope computation.
///
/// Carries the nominal accelerations the envelope derates from and the
/// conversion factor from DCL (A) to linear acceleration (m/s²). A
/// default instance is sufficient for tests and generic tuning.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PowerEnvelopeConfig {
    /// Nominal linear acceleration cap when the battery is at full
    /// capability (m/s²).
    pub nominal_linear_accel: f64,
    /// Nominal angular acceleration cap when the battery is at full
    /// capability (rad/s²).
    pub nominal_angular_accel: f64,
    /// Amperes of discharge capacity required to sustain 1 m/s² of
    /// linear acceleration. Used to convert DCL → linear accel when the
    /// BMS publishes `discharge_current_limit_a`.
    pub amperes_per_mps2: f64,
    /// The drive slows the robot without feeding the pack, as through a braking
    /// resistor: the pack's charge-current limit then bounds no slowing down.
    /// A fact of the model's hardware; `false`, the cautious way, when unknown.
    /// See ADR-099.
    pub brakes_without_regen: bool,
}

impl Default for PowerEnvelopeConfig {
    fn default() -> Self {
        Self {
            nominal_linear_accel: DEFAULT_MAX_LINEAR_ACCEL,
            nominal_angular_accel: DEFAULT_MAX_ANGULAR_ACCEL,
            amperes_per_mps2: DEFAULT_AMPERES_PER_MPS2,
            brakes_without_regen: false,
        }
    }
}

/// Converts a [`BatteryStatus`] into a [`MotionEnvelope`].
#[derive(Debug, Clone, Copy)]
pub struct PowerEnvelope {
    config: PowerEnvelopeConfig,
    derate: DerateTable,
}

impl PowerEnvelope {
    /// Construct with the given configuration.
    #[must_use]
    pub const fn new(config: PowerEnvelopeConfig) -> Self {
        let derate = DerateTable::new(BatteryTemperatureLimits::DEFAULT);
        Self { config, derate }
    }

    /// The same, derated by the temperatures the battery's alarms are raised at.
    #[must_use]
    pub const fn with_battery_temperature(mut self, limits: BatteryTemperatureLimits) -> Self {
        self.derate = DerateTable::new(limits);
        self
    }

    /// Compute the envelope for the given battery status.
    ///
    /// Ordering of sources, strongest first:
    /// 1. If the BMS publishes `discharge_current_limit_a`, derive the
    ///    linear acceleration cap from it (`DCL ÷ amperes_per_mps2`).
    /// 2. Otherwise, look up the derate factor via [`DerateTable`] and
    ///    scale the configured nominals.
    ///
    /// In both cases `velocity_factor` tracks the temperature / `SoC`
    /// derate so the shaper can also reduce velocity when the pack is
    /// distressed.
    #[must_use]
    pub fn compute(&self, battery: &BatteryStatus) -> MotionEnvelope {
        let soc = battery.preferred_soc;
        let temp = battery.max_cell_temp_c;
        let table_factor = self.derate.lookup(soc, temp);

        let linear_accel = match battery.discharge_current_limit_a {
            Some(dcl) if dcl.is_finite() && dcl >= 0.0 && self.config.amperes_per_mps2 > 0.0 => {
                // BMS knows best; translate A → m/s² and cap at nominal.
                let derived = f64::from(dcl) / self.config.amperes_per_mps2;
                derived.min(self.config.nominal_linear_accel)
            }
            _ => self.config.nominal_linear_accel * f64::from(table_factor),
        };
        let angular_accel = self.config.nominal_angular_accel * f64::from(table_factor);

        // Regenerative (motor-braking) deceleration cap from the BMS
        // charge-current limit (CCL), symmetric to the DCL → traction path
        // (ADR-005). A low CCL (cold / full / aged
        // pack) limits how hard the motor may regen-brake. When the BMS does
        // **not** report a CCL we leave regen UNRESTRICTED (INFINITY) rather
        // than guess — gating deceleration without evidence could needlessly
        // slow stopping, and the mechanical brake remains the safety backstop.
        // A drive that brakes without regeneration is bounded by no CCL at all.
        let max_regen_accel = match battery.charge_current_limit_a {
            _ if self.config.brakes_without_regen => f64::INFINITY,
            Some(ccl) if ccl.is_finite() && ccl >= 0.0 && self.config.amperes_per_mps2 > 0.0 => {
                let derived = f64::from(ccl) / self.config.amperes_per_mps2;
                derived.min(self.config.nominal_linear_accel)
            }
            _ => f64::INFINITY,
        };

        MotionEnvelope::new_with_regen(
            linear_accel,
            angular_accel,
            f64::from(table_factor),
            max_regen_accel,
        )
    }
}

impl Default for PowerEnvelope {
    fn default() -> Self {
        Self::new(PowerEnvelopeConfig::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn battery_at(soc: f32, temp: f32) -> BatteryStatus {
        BatteryStatus {
            preferred_soc: soc,
            max_cell_temp_c: temp,
            ..BatteryStatus::UNKNOWN
        }
    }

    // ── DerateTable ───────────────────────────────────────────────────

    #[test]
    fn derate_full_power_when_healthy() {
        let f = DerateTable::default().lookup(0.8, 25.0);
        assert!((f - 1.0).abs() < 1e-6);
    }

    #[test]
    fn derate_soc_under_20_percent_caps_at_0_8() {
        assert!((DerateTable::default().lookup(0.15, 25.0) - 0.8).abs() < 1e-6);
    }

    #[test]
    fn derate_soc_under_10_percent_caps_at_0_5() {
        assert!((DerateTable::default().lookup(0.05, 25.0) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn derate_temp_above_45_caps_at_0_8() {
        assert!((DerateTable::default().lookup(1.0, 48.0) - 0.8).abs() < 1e-6);
    }

    #[test]
    fn derate_temp_above_50_caps_at_0_5() {
        assert!((DerateTable::default().lookup(1.0, 52.0) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn derate_temp_above_55_caps_at_0_2() {
        assert!((DerateTable::default().lookup(1.0, 57.0) - 0.2).abs() < 1e-6);
    }

    #[test]
    fn derate_temp_above_60_is_zero_emergency() {
        assert!(DerateTable::default().lookup(1.0, 62.0) < 1e-6);
    }

    #[test]
    fn derate_cold_below_zero_is_warning() {
        assert!((DerateTable::default().lookup(1.0, -5.0) - 0.2).abs() < 1e-6);
    }

    #[test]
    fn derate_cold_below_minus10_is_emergency() {
        assert!(DerateTable::default().lookup(1.0, -15.0) < 1e-6);
    }

    #[test]
    fn derate_nan_coerces_to_zero() {
        assert!(DerateTable::default().lookup(f32::NAN, 25.0) < 1e-6);
        assert!(DerateTable::default().lookup(0.5, f32::NAN) < 1e-6);
    }

    #[test]
    fn derate_combines_worst_of_soc_and_temp() {
        // soc 0.15 → 0.8, temp 48 → 0.8 → combined 0.8.
        assert!((DerateTable::default().lookup(0.15, 48.0) - 0.8).abs() < 1e-6);
        // soc 0.05 → 0.5, temp 48 → 0.8 → combined 0.5.
        assert!((DerateTable::default().lookup(0.05, 48.0) - 0.5).abs() < 1e-6);
        // soc 0.15 → 0.8, temp 52 → 0.5 → combined 0.5.
        assert!((DerateTable::default().lookup(0.15, 52.0) - 0.5).abs() < 1e-6);
    }

    // ── PowerEnvelope ─────────────────────────────────────────────────

    #[test]
    fn envelope_healthy_battery_full_nominal() {
        let pe = PowerEnvelope::default();
        let b = battery_at(0.8, 25.0);
        let env = pe.compute(&b);
        assert!((env.max_linear_accel - DEFAULT_MAX_LINEAR_ACCEL).abs() < 1e-9);
        assert!((env.max_angular_accel - DEFAULT_MAX_ANGULAR_ACCEL).abs() < 1e-9);
        assert!((env.velocity_factor - 1.0).abs() < 1e-9);
    }

    #[test]
    fn envelope_uses_bms_dcl_when_provided() {
        // DCL = 10 A, 20 A/(m/s²) ⇒ 0.5 m/s² — narrower than nominal.
        let pe = PowerEnvelope::default();
        let b = BatteryStatus {
            preferred_soc: 0.8,
            max_cell_temp_c: 25.0,
            discharge_current_limit_a: Some(10.0),
            ..BatteryStatus::UNKNOWN
        };
        let env = pe.compute(&b);
        assert!((env.max_linear_accel - 0.5).abs() < 1e-9);
        // Angular still takes derate-table path (no current → accel
        // conversion for rotation), healthy battery ⇒ nominal.
        assert!((env.max_angular_accel - DEFAULT_MAX_ANGULAR_ACCEL).abs() < 1e-9);
    }

    #[test]
    fn envelope_uses_bms_ccl_for_regen_when_provided() {
        // CCL = 6 A, 20 A/(m/s²) ⇒ 0.3 m/s² regen cap.
        let pe = PowerEnvelope::default();
        let b = BatteryStatus {
            preferred_soc: 0.8,
            max_cell_temp_c: 25.0,
            charge_current_limit_a: Some(6.0),
            ..BatteryStatus::UNKNOWN
        };
        let env = pe.compute(&b);
        assert!((env.max_regen_accel - 0.3).abs() < 1e-9);
    }

    #[test]
    fn a_drive_that_brakes_without_regen_is_bounded_by_no_ccl() {
        let pe = PowerEnvelope::new(PowerEnvelopeConfig {
            brakes_without_regen: true,
            ..PowerEnvelopeConfig::default()
        });
        for ccl in [6.0, 0.0] {
            let b = BatteryStatus {
                preferred_soc: 0.8,
                max_cell_temp_c: 25.0,
                charge_current_limit_a: Some(ccl),
                ..BatteryStatus::UNKNOWN
            };
            let env = pe.compute(&b);
            assert!(
                env.max_regen_accel.is_sign_positive() && env.max_regen_accel.is_infinite(),
                "CCL {ccl}: {}",
                env.max_regen_accel
            );
        }
    }

    #[test]
    fn envelope_leaves_regen_unrestricted_without_ccl() {
        // No CCL reported → do not gate deceleration (mechanical brake is the
        // safety backstop). The DCL path still bounds traction.
        let pe = PowerEnvelope::default();
        let b = BatteryStatus {
            preferred_soc: 0.8,
            max_cell_temp_c: 25.0,
            discharge_current_limit_a: Some(10.0),
            charge_current_limit_a: None,
            ..BatteryStatus::UNKNOWN
        };
        let env = pe.compute(&b);
        assert!(env.max_regen_accel.is_sign_positive() && env.max_regen_accel.is_infinite());
    }

    #[test]
    fn envelope_caps_dcl_derived_accel_at_nominal() {
        // DCL = 1000 A way more than needed; still capped at nominal.
        let pe = PowerEnvelope::default();
        let b = BatteryStatus {
            preferred_soc: 0.8,
            max_cell_temp_c: 25.0,
            discharge_current_limit_a: Some(1000.0),
            ..BatteryStatus::UNKNOWN
        };
        let env = pe.compute(&b);
        assert!((env.max_linear_accel - DEFAULT_MAX_LINEAR_ACCEL).abs() < 1e-9);
    }

    #[test]
    fn envelope_falls_back_to_table_when_no_dcl() {
        let pe = PowerEnvelope::default();
        // soc 0.15, temp 25 → factor 0.8
        let b = battery_at(0.15, 25.0);
        let env = pe.compute(&b);
        // f32-factor → f64 conversion introduces ~1e-8 precision loss;
        // 1e-6 tolerance is tight enough to catch table errors while
        // accepting the representation gap.
        assert!((env.max_linear_accel - DEFAULT_MAX_LINEAR_ACCEL * 0.8).abs() < 1e-6);
        assert!((env.max_angular_accel - DEFAULT_MAX_ANGULAR_ACCEL * 0.8).abs() < 1e-6);
        assert!((env.velocity_factor - 0.8).abs() < 1e-6);
    }

    #[test]
    fn envelope_zero_when_temperature_emergency() {
        let pe = PowerEnvelope::default();
        let b = battery_at(0.8, 65.0);
        let env = pe.compute(&b);
        // Without DCL, everything scales by 0.0.
        assert!(env.max_linear_accel.abs() < 1e-9);
        assert!(env.max_angular_accel.abs() < 1e-9);
        assert!(env.velocity_factor.abs() < 1e-9);
        assert!(env.is_full_stop());
    }

    #[test]
    fn envelope_custom_config_respected() {
        let cfg = PowerEnvelopeConfig {
            nominal_linear_accel: 2.0,
            nominal_angular_accel: 3.0,
            amperes_per_mps2: 40.0,
            brakes_without_regen: false,
        };
        let pe = PowerEnvelope::new(cfg);
        let b = battery_at(0.8, 25.0);
        let env = pe.compute(&b);
        assert!((env.max_linear_accel - 2.0).abs() < 1e-9);
        assert!((env.max_angular_accel - 3.0).abs() < 1e-9);
    }

    #[test]
    fn envelope_nan_temperature_forces_stop() {
        let pe = PowerEnvelope::default();
        let b = battery_at(0.8, f32::NAN);
        let env = pe.compute(&b);
        // NaN coerces the factor to 0.0 in DerateTable → angular and
        // velocity factor go to 0. Linear also when no DCL is provided.
        assert!(env.is_full_stop());
    }
}
