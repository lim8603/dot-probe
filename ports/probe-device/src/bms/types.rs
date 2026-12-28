//! BMS (Battery Management System) data types.
//!
//! Layer 1 (behavioural contract) types consumed by
//! [`BmsPort`](super::port::BmsPort) implementations and downstream
//! safety/telemetry code.
//!
//! # Sign convention
//!
//! [`BmsTelemetry::pack_current_a`] is **positive when discharging** and
//! **negative when charging** — matches automotive convention. Consumers
//! that need only magnitude should use `.abs()`.

use crate::error::ValidationError;

// ── Plausibility constants ────────────────────────────────────────────

/// Lower plausibility bound for cell/pack temperatures (°C).
///
/// Below this, the sensor reading is treated as a structural fault rather
/// than a real measurement — typical Li-ion packs are spec'd to operate
/// no colder than −40°C, and a stray −50°C is more likely a sensor
/// disconnect/short.
pub const TEMPERATURE_MIN_C: f32 = -50.0;

/// Upper plausibility bound for cell/pack temperatures (°C).
///
/// Above this the chemistry is in or past thermal runaway and the value
/// is no longer a meaningful operating measurement; safety state
/// (`THERMAL_RUNAWAY` flag) takes over reporting.
pub const TEMPERATURE_MAX_C: f32 = 100.0;

const _: () = assert!(TEMPERATURE_MIN_C < TEMPERATURE_MAX_C);

// ── Charge State ──────────────────────────────────────────────────────

/// Battery operating state — what the pack is currently doing.
///
/// State transitions are constrained by [`ChargeState::can_transition_to`];
/// drivers MUST report only physically plausible transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChargeState {
    /// No appreciable current flow. Pack is parked.
    Idle,
    /// Current is flowing into the pack (`pack_current_a < 0`).
    Charging,
    /// Current is flowing out of the pack (`pack_current_a > 0`).
    Discharging,
    /// Cell balancing is active — typically at the top of charge.
    /// Small bleed currents on individual cells; pack-level current may be near zero.
    Balancing,
    /// Pre-charge contactor sequence is active — limits inrush current
    /// before the main contactor closes.
    PreCharging,
    /// A protection trip has opened a FET / contactor. Pack is electrically
    /// isolated. Recovery requires explicit reset (and removal of the trip
    /// condition).
    Fault,
}

impl ChargeState {
    /// `true` when the pack is doing electrical work (not parked, not faulted).
    #[must_use]
    pub const fn is_active(self) -> bool {
        matches!(
            self,
            Self::Charging | Self::Discharging | Self::Balancing | Self::PreCharging,
        )
    }

    /// `true` when the pack has tripped a protection.
    #[must_use]
    pub const fn is_fault(self) -> bool {
        matches!(self, Self::Fault)
    }

    /// `true` when the vehicle is permitted to drive in this state.
    ///
    /// `Discharging` and `Idle` are normal driving states. `Charging` and
    /// `Balancing` typically require the vehicle to be parked at a charger
    /// (charge connector inserted ⇒ drive inhibited). `PreCharging` is a
    /// brief transient where contactors haven't fully closed yet.
    /// `Fault` cuts power entirely.
    #[must_use]
    pub const fn allows_motion(self) -> bool {
        matches!(self, Self::Idle | Self::Discharging)
    }

    /// Gate physically plausible state transitions.
    ///
    /// Reflects the cap-managed state machine: any state may trip to
    /// `Fault`; recovery from `Fault` always passes through `Idle`;
    /// `Charging` may transition to `Balancing` (top-of-charge) or back
    /// to `Idle`; `PreCharging` resolves to `Charging`/`Idle`/`Fault`.
    ///
    /// Self-transitions (no change) are always allowed and treated as
    /// "stay in state".
    #[must_use]
    pub const fn can_transition_to(self, next: Self) -> bool {
        matches!(
            (self, next),
            (
                Self::Idle,
                Self::Idle | Self::Charging | Self::Discharging | Self::PreCharging | Self::Fault,
            ) | (
                Self::Charging,
                Self::Charging | Self::Balancing | Self::Idle | Self::Fault,
            ) | (
                Self::Discharging,
                Self::Discharging | Self::Idle | Self::Fault,
            ) | (Self::Balancing, Self::Balancing | Self::Idle | Self::Fault,)
                | (
                    Self::PreCharging,
                    Self::PreCharging | Self::Charging | Self::Idle | Self::Fault,
                )
                | (Self::Fault, Self::Fault | Self::Idle)
        )
    }
}

// ── BmsCapability ─────────────────────────────────────────────────────

/// What features a BMS reports/supports.
///
/// Algorithms check capabilities once at initialization and rely on the
/// declared fields being populated on every subsequent telemetry frame.
/// Use bitwise OR to combine: `CELL_VOLTAGE | CELL_TEMPERATURE | SOC_REPORTING`.
///
/// # Capability vs. value contracts
///
/// A *declared* capability creates a contract: the corresponding field
/// MUST be present on every telemetry frame, validated by
/// [`BmsTelemetry::validate_for_capabilities`]. An *undeclared* capability
/// makes no claim — the field may be present (extra info) or empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BmsCapability(u16);

impl BmsCapability {
    /// Per-cell voltages reported. `cell_voltages_v.len()` MUST equal the
    /// declared `cell_count()`.
    pub const CELL_VOLTAGE: Self = Self(1 << 0);
    /// Per-cell temperatures reported. `cell_temperatures_c.len()` MUST
    /// equal the declared `cell_count()`.
    pub const CELL_TEMPERATURE: Self = Self(1 << 1);
    /// A pack-level temperature is reported (`pack_temperature_c.is_some()`).
    pub const PACK_TEMPERATURE: Self = Self(1 << 2);
    /// `soc_reported` is a meaningful estimate (vs. a placeholder).
    pub const SOC_REPORTING: Self = Self(1 << 3);
    /// `soh` is a meaningful estimate.
    pub const SOH_REPORTING: Self = Self(1 << 4);
    /// `cycle_count` tracks completed full-equivalent cycles.
    pub const CYCLE_COUNT: Self = Self(1 << 5);
    /// Active cell balancing supported. Reported by `BALANCING_ACTIVE` flag.
    pub const BALANCING: Self = Self(1 << 6);
    /// Pre-charge contactor sequence supported.
    pub const PRE_CHARGE: Self = Self(1 << 7);
    /// Charge-side protection (cell OV, OT/UT charge, charge OC).
    pub const CHARGE_PROTECTION: Self = Self(1 << 8);
    /// Discharge-side protection (cell UV, OT/UT discharge, discharge OC, SCD).
    pub const DISCHARGE_PROTECTION: Self = Self(1 << 9);
    /// FET / contactor on/off command capability. The command interface
    /// itself lives in `ContactorPort` — this flag declares only that the
    /// BMS *exposes* it.
    pub const CONTACTOR_CONTROL: Self = Self(1 << 10);
    /// BMS publishes real-time discharge / charge current limits
    /// (`discharge_current_limit_a`, `charge_current_limit_a`), typically
    /// derived internally from `SoC`, temperature, and `SoH`. When declared,
    /// both fields MUST be `Some` on every telemetry frame; safety / motion
    /// derate consumers prefer these over fallback lookup tables.
    pub const CURRENT_LIMIT_REPORTING: Self = Self(1 << 11);

    const ALL_BITS: u16 = (1 << 12) - 1;

    /// No capabilities.
    #[must_use]
    pub const fn empty() -> Self {
        Self(0)
    }

    /// All declared capabilities.
    #[must_use]
    pub const fn all() -> Self {
        Self(Self::ALL_BITS)
    }

    /// Combine two capability sets (bitwise OR).
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// `true` when every bit set in `other` is also set in `self`.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    /// `true` when at least one bit set in `other` is also set in `self`.
    #[must_use]
    pub const fn intersects(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }

    /// Raw bits.
    #[must_use]
    pub const fn bits(self) -> u16 {
        self.0
    }
}

impl std::ops::BitOr for BmsCapability {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        self.union(rhs)
    }
}

impl std::ops::BitAnd for BmsCapability {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

impl std::ops::Not for BmsCapability {
    type Output = Self;
    /// Complement across declared capability bits only — high bits of `u16`
    /// outside [`BmsCapability::all`] never flip on. Same convention as the
    /// `Not` impl of [`ImuCapability`](crate::imu::ImuCapability).
    fn not(self) -> Self {
        Self((!self.0) & Self::ALL_BITS)
    }
}

impl std::ops::Sub for BmsCapability {
    type Output = Self;
    /// Set difference: `self − rhs = self ∩ ¬rhs`.
    fn sub(self, rhs: Self) -> Self {
        Self(self.0 & !rhs.0)
    }
}

// ── BmsProtectionFlags ────────────────────────────────────────────────

/// Active protection / state flags reported by the BMS.
///
/// 25 flags grouped into 6 logical categories:
/// **Cell voltage** (4), **Pack voltage** (2), **Current** (4),
/// **Temperature** (4), **State** (4 — FET / balance / pre-charge),
/// **Diagnostic** (7).
///
/// A source that warns before it trips reports the two apart: the warning slows the
/// robot, the trip stops it until a person resets it (ADR-079 Amendment 2).
///
/// State flags (`*_FET_OFF`, `BALANCING_ACTIVE`, `PRE_CHARGE_ACTIVE`)
/// are *not* faults — they describe normal operating conditions.
/// Real faults are summarised via [`BmsProtectionFlags::has_any_fault`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BmsProtectionFlags(u32);

impl BmsProtectionFlags {
    // ── Cell voltage (group 1) ──
    /// At least one cell exceeded its overvoltage trip threshold.
    pub const CELL_OVERVOLTAGE: Self = Self(1 << 0);
    /// At least one cell dropped below its undervoltage trip threshold.
    pub const CELL_UNDERVOLTAGE: Self = Self(1 << 1);
    /// Early warning — at least one cell approaching OV (no trip yet).
    pub const CELL_OV_WARNING: Self = Self(1 << 2);
    /// Early warning — at least one cell approaching UV (no trip yet).
    pub const CELL_UV_WARNING: Self = Self(1 << 3);

    // ── Pack voltage (group 2) ──
    /// Pack-level overvoltage trip.
    pub const PACK_OVERVOLTAGE: Self = Self(1 << 4);
    /// Pack-level undervoltage trip.
    pub const PACK_UNDERVOLTAGE: Self = Self(1 << 5);

    // ── Current (group 3) ──
    /// Charge current exceeded its limit.
    pub const CHARGE_OVERCURRENT: Self = Self(1 << 6);
    /// Discharge current exceeded its limit.
    pub const DISCHARGE_OVERCURRENT: Self = Self(1 << 7);
    /// Short-circuit on the discharge side (instantaneous, hardware-detected).
    pub const SHORT_CIRCUIT_DISCHARGE: Self = Self(1 << 8);

    // ── Temperature (group 4) ──
    /// Cell temperature too high while charging.
    pub const CELL_OVERTEMP_CHARGE: Self = Self(1 << 9);
    /// Cell temperature too high while discharging.
    pub const CELL_OVERTEMP_DISCHARGE: Self = Self(1 << 10);
    /// Cell temperature too low while charging.
    pub const CELL_UNDERTEMP_CHARGE: Self = Self(1 << 11);
    /// Cell temperature too low while discharging.
    pub const CELL_UNDERTEMP_DISCHARGE: Self = Self(1 << 12);

    // ── State (group 5 — informational, not faults) ──
    /// Charge FET / contactor is open (charging blocked).
    pub const CHARGE_FET_OFF: Self = Self(1 << 13);
    /// Discharge FET / contactor is open (discharge blocked).
    pub const DISCHARGE_FET_OFF: Self = Self(1 << 14);
    /// Cell balancing is currently active on at least one cell.
    pub const BALANCING_ACTIVE: Self = Self(1 << 15);
    /// Pre-charge sequence is in progress.
    pub const PRE_CHARGE_ACTIVE: Self = Self(1 << 16);

    // ── Diagnostic (group 6) ──
    /// Cell voltage spread exceeded the imbalance threshold.
    pub const CELL_IMBALANCE: Self = Self(1 << 17);
    /// Thermal runaway suspected (rapid temperature rise + voltage drop pattern).
    pub const THERMAL_RUNAWAY: Self = Self(1 << 18);
    /// BMS IC reported an internal fault (POR, watchdog, etc.).
    pub const INTERNAL_FAULT: Self = Self(1 << 19);
    /// Communication with the BMS IC has been lost (CAN/RS485 silent).
    pub const COMMUNICATION_LOST: Self = Self(1 << 20);
    /// Calibration data is missing or out of date.
    pub const CALIBRATION_INVALID: Self = Self(1 << 21);
    /// One or more cell voltage / temperature sensors are disconnected or shorted.
    pub const SENSOR_FAULT: Self = Self(1 << 22);

    // ── Early warnings added after the groups above (bits 23+) ──
    /// Early warning — charge current approaching its limit (no trip yet). Current group.
    pub const CHARGE_OVERCURRENT_WARNING: Self = Self(1 << 23);
    /// Early warning — cell voltage spread approaching the imbalance threshold (no trip
    /// yet). Diagnostic group.
    pub const CELL_IMBALANCE_WARNING: Self = Self(1 << 24);

    // ── Group masks ──

    /// All cell-voltage related flags (group 1).
    pub const GROUP_CELL_VOLTAGE: Self = Self(0xF);
    /// All pack-voltage related flags (group 2).
    pub const GROUP_PACK_VOLTAGE: Self = Self(0x30);
    /// All current related flags (group 3).
    pub const GROUP_CURRENT: Self = Self(0x80_01C0);
    /// All temperature related flags (group 4).
    pub const GROUP_TEMPERATURE: Self = Self(0x1E00);
    /// All state related flags (group 5 — informational, not faults).
    pub const GROUP_STATE: Self = Self(0x1_E000);
    /// All diagnostic related flags (group 6).
    pub const GROUP_DIAGNOSTIC: Self = Self(0x17E_0000);

    /// All real faults across groups 1–4 and 6 (excludes informational state).
    pub const ALL_FAULTS: Self = Self(0x1FE_1FFF);

    const ALL_BITS: u32 = (1 << 25) - 1;

    /// No flags set.
    #[must_use]
    pub const fn empty() -> Self {
        Self(0)
    }

    /// All 25 flags set.
    #[must_use]
    pub const fn all() -> Self {
        Self(Self::ALL_BITS)
    }

    /// Combine two flag sets (bitwise OR).
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// `true` when every bit in `other` is set in `self`.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    /// `true` when at least one bit in `other` is set in `self`.
    #[must_use]
    pub const fn intersects(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }

    /// Raw bits.
    #[must_use]
    pub const fn bits(self) -> u32 {
        self.0
    }

    /// `true` if any group-1 (cell voltage) fault is set.
    #[must_use]
    pub const fn has_cell_voltage_fault(self) -> bool {
        (self.0 & Self::GROUP_CELL_VOLTAGE.0) != 0
    }

    /// `true` if any group-2 (pack voltage) fault is set.
    #[must_use]
    pub const fn has_pack_voltage_fault(self) -> bool {
        (self.0 & Self::GROUP_PACK_VOLTAGE.0) != 0
    }

    /// `true` if any group-3 (current) fault is set.
    #[must_use]
    pub const fn has_current_fault(self) -> bool {
        (self.0 & Self::GROUP_CURRENT.0) != 0
    }

    /// `true` if any group-4 (temperature) fault is set.
    #[must_use]
    pub const fn has_temperature_fault(self) -> bool {
        (self.0 & Self::GROUP_TEMPERATURE.0) != 0
    }

    /// `true` if any group-6 (diagnostic) fault is set.
    #[must_use]
    pub const fn has_diagnostic_fault(self) -> bool {
        (self.0 & Self::GROUP_DIAGNOSTIC.0) != 0
    }

    /// `true` if any real fault (groups 1–4, 6) is set. Excludes group-5
    /// (state flags), which are informational.
    #[must_use]
    pub const fn has_any_fault(self) -> bool {
        (self.0 & Self::ALL_FAULTS.0) != 0
    }
}

impl std::ops::BitOr for BmsProtectionFlags {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        self.union(rhs)
    }
}

impl std::ops::BitAnd for BmsProtectionFlags {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

impl std::ops::Not for BmsProtectionFlags {
    type Output = Self;
    /// Complement across declared flag bits only.
    fn not(self) -> Self {
        Self((!self.0) & Self::ALL_BITS)
    }
}

impl std::ops::Sub for BmsProtectionFlags {
    type Output = Self;
    /// Set difference: `self − rhs = self ∩ ¬rhs`.
    fn sub(self, rhs: Self) -> Self {
        Self(self.0 & !rhs.0)
    }
}

// ── BmsTelemetry ──────────────────────────────────────────────────────

/// One telemetry frame from a BMS.
///
/// Drivers MUST call [`validate`](Self::validate) and
/// [`validate_for_capabilities`](Self::validate_for_capabilities) before
/// publishing — Layer 1 consumers (safety, telemetry UI) rely on the
/// invariants those checks enforce.
///
/// # Cell vector contract
///
/// `cell_voltages_v` and `cell_temperatures_c` are length-gated by
/// [`BmsCapability`]:
/// - If `CELL_VOLTAGE` is declared, `cell_voltages_v.len() == cell_count()`.
/// - If `CELL_TEMPERATURE` is declared, `cell_temperatures_c.len() == cell_count()`.
/// - If neither is declared, the vectors MAY be empty (low-cost BMS that
///   only reports pack-level summary).
///
/// # Derived fields
///
/// `min_cell_voltage_v`, `max_cell_voltage_v`, `avg_cell_voltage_v` are
/// computed by the driver at publish time and supplied as fields rather
/// than recomputed by every consumer. They are required to be consistent
/// (`min ≤ avg ≤ max`) with the cell voltage vector when present —
/// validation enforces this.
#[derive(Debug, Clone, PartialEq)]
pub struct BmsTelemetry {
    /// Monotonic timestamp in milliseconds.
    ///
    /// **Clock source contract**: drivers MUST stamp frames using a
    /// local monotonic clock (e.g. `std::time::Instant` relative to
    /// driver start). BMS IC on-chip clocks MUST NOT be used directly —
    /// those drift, reset on power-cycle, and are unrelated to the
    /// consumer's wall-time frame. Downstream monitors such as
    /// `ChargeProgressMonitor` use this field as their "now" reference
    /// to detect `SoC` stagnation / no-current-flow windows, so any
    /// jump or rewind here produces false positives or false negatives.
    pub timestamp_ms: u64,

    // ── State of charge / health ──
    /// State of charge as reported by the BMS IC, normalised to `[0.0, 1.0]`.
    pub soc_reported: f32,
    /// Optional refined State of Charge from an external estimator (Coulomb
    /// counting, OCV, EKF). `None` when no estimator is wired up — consumers
    /// fall back to `soc_reported`.
    pub soc_estimated: Option<f32>,
    /// State of health, normalised to `[0.0, 1.0]`. `1.0` = nominal capacity.
    pub soh: f32,

    // ── Pack-level instantaneous ──
    /// Pack terminal voltage (V).
    pub pack_voltage_v: f32,
    /// Pack current (A). **Positive when discharging, negative when charging.**
    pub pack_current_a: f32,
    /// Pack-level temperature (°C). `None` when the BMS does not provide
    /// a top-level reading separate from per-cell sensors.
    pub pack_temperature_c: Option<f32>,

    // ── Cell-level (capability-gated) ──
    /// Per-cell voltages (V). Empty when `CELL_VOLTAGE` capability is not declared.
    pub cell_voltages_v: Vec<f32>,
    /// Per-cell temperatures (°C). Empty when `CELL_TEMPERATURE` capability is not declared.
    pub cell_temperatures_c: Vec<f32>,

    // ── Derived (driver computed) ──
    /// Minimum across `cell_voltages_v`. Driver computes; required to be
    /// consistent with the vector when cells are present.
    pub min_cell_voltage_v: f32,
    /// Maximum across `cell_voltages_v`.
    pub max_cell_voltage_v: f32,
    /// Arithmetic mean across `cell_voltages_v`.
    pub avg_cell_voltage_v: f32,

    // ── Lifetime ──
    /// Completed full-equivalent cycles. `0` when not tracked.
    pub cycle_count: u32,

    // ── Current envelope (capability-gated) ──
    /// Maximum allowed discharge current (A), as computed by the BMS from
    /// `SoC`, cell temperature, and `SoH`. `None` when the BMS does not report
    /// this value — consumers fall back to a static derate table.
    /// Always non-negative (magnitude); the `pack_current_a` sign convention
    /// applies to instantaneous current, not to this envelope.
    /// Requires [`BmsCapability::CURRENT_LIMIT_REPORTING`].
    pub discharge_current_limit_a: Option<f32>,
    /// Maximum allowed charge current (A), as computed by the BMS from
    /// `SoC`, cell temperature, and `SoH`. `None` when the BMS does not report
    /// this value. Always non-negative (magnitude).
    /// Requires [`BmsCapability::CURRENT_LIMIT_REPORTING`].
    pub charge_current_limit_a: Option<f32>,

    // ── Status ──
    /// Active protection and state flags.
    pub protection_flags: BmsProtectionFlags,
    /// What the pack is currently doing.
    pub charge_state: ChargeState,
}

impl BmsTelemetry {
    /// Structural validation — checks finiteness, range, and derived-field
    /// consistency. Does NOT cross-check against capabilities — use
    /// [`validate_for_capabilities`](Self::validate_for_capabilities) for that.
    ///
    /// # Errors
    ///
    /// Returns the first violated invariant as a [`ValidationError`].
    pub fn validate(&self) -> Result<(), ValidationError> {
        check_unit_ratio("soc_reported", self.soc_reported)?;
        if let Some(est) = self.soc_estimated {
            check_unit_ratio("soc_estimated", est)?;
        }
        check_unit_ratio("soh", self.soh)?;

        check_pack_voltage(self.pack_voltage_v)?;
        check_finite_value("pack_current_a", self.pack_current_a)?;

        if let Some(t) = self.pack_temperature_c {
            check_temperature("pack_temperature_c", t)?;
        }

        if let Some(dcl) = self.discharge_current_limit_a {
            check_current_limit("discharge_current_limit_a", dcl)?;
        }
        if let Some(ccl) = self.charge_current_limit_a {
            check_current_limit("charge_current_limit_a", ccl)?;
        }

        for &v in &self.cell_voltages_v {
            if !v.is_finite() || v < 0.0 {
                return Err(ValidationError::BmsValueOutOfRange {
                    field: "cell_voltages_v[i]",
                    value: f64::from(v),
                    min: 0.0,
                    max: f64::INFINITY,
                });
            }
            // Li-ion chemistries top out at ~4.5 V; > 10 V is almost
            // certainly a stuck sensor or wiring fault.
            if v > 10.0 {
                return Err(ValidationError::BmsValueOutOfRange {
                    field: "cell_voltages_v[i]",
                    value: f64::from(v),
                    min: 0.0,
                    max: 10.0,
                });
            }
        }

        for &t in &self.cell_temperatures_c {
            check_temperature("cell_temperatures_c[i]", t)?;
        }

        // Derived consistency: only when at least one cell voltage exists.
        if !self.cell_voltages_v.is_empty() {
            check_finite_value("min_cell_voltage_v", self.min_cell_voltage_v)?;
            check_finite_value("max_cell_voltage_v", self.max_cell_voltage_v)?;
            check_finite_value("avg_cell_voltage_v", self.avg_cell_voltage_v)?;

            if self.min_cell_voltage_v < 0.0
                || self.max_cell_voltage_v < self.min_cell_voltage_v
                || self.avg_cell_voltage_v < self.min_cell_voltage_v
                || self.avg_cell_voltage_v > self.max_cell_voltage_v
            {
                return Err(ValidationError::BmsDerivedVoltageInconsistent {
                    min: self.min_cell_voltage_v,
                    avg: self.avg_cell_voltage_v,
                    max: self.max_cell_voltage_v,
                });
            }

            let observed_min = self
                .cell_voltages_v
                .iter()
                .copied()
                .fold(f32::INFINITY, f32::min);
            let observed_max = self
                .cell_voltages_v
                .iter()
                .copied()
                .fold(f32::NEG_INFINITY, f32::max);
            // Allow small rounding error between driver-supplied and recomputed values.
            let tol = 1e-3_f32;
            if (self.min_cell_voltage_v - observed_min).abs() > tol
                || (self.max_cell_voltage_v - observed_max).abs() > tol
            {
                return Err(ValidationError::BmsDerivedVoltageInconsistent {
                    min: self.min_cell_voltage_v,
                    avg: self.avg_cell_voltage_v,
                    max: self.max_cell_voltage_v,
                });
            }
        }

        Ok(())
    }

    /// Cross-check the frame against the port's declared capabilities and
    /// cell count. Call AFTER [`validate`](Self::validate) on the driver
    /// side — this method checks contract presence, not value sanity.
    ///
    /// # Errors
    ///
    /// - [`ValidationError::BmsCellCountMismatch`] when a cell-level capability
    ///   is declared but the corresponding vector length disagrees with `cell_count`.
    /// - [`ValidationError::BmsMissingCapabilityField`] when a non-vector
    ///   capability is declared but the field is missing or NaN.
    pub fn validate_for_capabilities(
        &self,
        capabilities: BmsCapability,
        cell_count: u32,
    ) -> Result<(), ValidationError> {
        let expected = cell_count as usize;

        if capabilities.contains(BmsCapability::CELL_VOLTAGE)
            && self.cell_voltages_v.len() != expected
        {
            return Err(ValidationError::BmsCellCountMismatch {
                capability: "CELL_VOLTAGE",
                expected: cell_count,
                actual: self.cell_voltages_v.len(),
            });
        }

        if capabilities.contains(BmsCapability::CELL_TEMPERATURE)
            && self.cell_temperatures_c.len() != expected
        {
            return Err(ValidationError::BmsCellCountMismatch {
                capability: "CELL_TEMPERATURE",
                expected: cell_count,
                actual: self.cell_temperatures_c.len(),
            });
        }

        if capabilities.contains(BmsCapability::PACK_TEMPERATURE)
            && self.pack_temperature_c.is_none()
        {
            return Err(ValidationError::BmsMissingCapabilityField {
                capability: "PACK_TEMPERATURE",
                field: "pack_temperature_c",
            });
        }

        if capabilities.contains(BmsCapability::SOC_REPORTING) && !self.soc_reported.is_finite() {
            return Err(ValidationError::BmsMissingCapabilityField {
                capability: "SOC_REPORTING",
                field: "soc_reported",
            });
        }

        if capabilities.contains(BmsCapability::SOH_REPORTING) && !self.soh.is_finite() {
            return Err(ValidationError::BmsMissingCapabilityField {
                capability: "SOH_REPORTING",
                field: "soh",
            });
        }

        if capabilities.contains(BmsCapability::CURRENT_LIMIT_REPORTING) {
            if self.discharge_current_limit_a.is_none() {
                return Err(ValidationError::BmsMissingCapabilityField {
                    capability: "CURRENT_LIMIT_REPORTING",
                    field: "discharge_current_limit_a",
                });
            }
            if self.charge_current_limit_a.is_none() {
                return Err(ValidationError::BmsMissingCapabilityField {
                    capability: "CURRENT_LIMIT_REPORTING",
                    field: "charge_current_limit_a",
                });
            }
        }

        Ok(())
    }
}

// ── Internal validation helpers ───────────────────────────────────────

fn check_unit_ratio(field: &'static str, value: f32) -> Result<(), ValidationError> {
    if !value.is_finite() || !(0.0..=1.0).contains(&value) {
        return Err(ValidationError::BmsValueOutOfRange {
            field,
            value: f64::from(value),
            min: 0.0,
            max: 1.0,
        });
    }
    Ok(())
}

fn check_pack_voltage(value: f32) -> Result<(), ValidationError> {
    if !value.is_finite() || value < 0.0 {
        return Err(ValidationError::BmsValueOutOfRange {
            field: "pack_voltage_v",
            value: f64::from(value),
            min: 0.0,
            max: f64::INFINITY,
        });
    }
    Ok(())
}

fn check_finite_value(field: &'static str, value: f32) -> Result<(), ValidationError> {
    if !value.is_finite() {
        return Err(ValidationError::NonFiniteMetadata {
            field,
            value: f64::from(value),
        });
    }
    Ok(())
}

fn check_temperature(field: &'static str, value: f32) -> Result<(), ValidationError> {
    if !value.is_finite() || !(TEMPERATURE_MIN_C..=TEMPERATURE_MAX_C).contains(&value) {
        return Err(ValidationError::BmsValueOutOfRange {
            field,
            value: f64::from(value),
            min: f64::from(TEMPERATURE_MIN_C),
            max: f64::from(TEMPERATURE_MAX_C),
        });
    }
    Ok(())
}

fn check_current_limit(field: &'static str, value: f32) -> Result<(), ValidationError> {
    // DCL / CCL are magnitudes — negative or NaN indicates driver error.
    if !value.is_finite() || value < 0.0 {
        return Err(ValidationError::BmsValueOutOfRange {
            field,
            value: f64::from(value),
            min: 0.0,
            max: f64::INFINITY,
        });
    }
    Ok(())
}
