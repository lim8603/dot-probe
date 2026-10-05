use crate::alarm::{ActiveAlarms, AlarmCode, codes};
use crate::mapping::{raise_bms_alarms, raise_contactor_alarms, raise_interlock_alarms};
use crate::snapshot::{BatteryStatus, ContactorBankStatus};
use crate::types::{AlarmGrade, VelocityCommand};

// ── SafetySpeedLimit ──────────────────────────────────────────────────

/// Per-level speed limit: proportional factor + absolute cap.
///
/// Effective limit = min(commanded × factor, absolute cap).
/// Follows ISO 3691-4 §5.3.4 safety-rated speed monitoring:
/// each safety zone has both a proportional reduction and a hard
/// absolute ceiling to defend against misconfigured profiles.
#[derive(Debug, Clone, Copy, PartialEq)]
#[must_use = "safety speed limits must be applied via .apply()"]
pub struct SafetySpeedLimit {
    factor: f64,
    max_linear: f64,
    max_angular: f64,
}

impl SafetySpeedLimit {
    /// No restriction — passes through any velocity unchanged.
    ///
    /// Uses `INFINITY` for caps so that `apply()` produces `cmd × 1.0`
    /// without clamping. This is safe because `apply()` defends against
    /// NaN/negative caps at runtime.
    pub const NONE: Self = Self {
        factor: 1.0,
        max_linear: f64::INFINITY,
        max_angular: f64::INFINITY,
    };

    /// Create a safety speed limit.
    ///
    /// `apply()` defends against invalid values at runtime, but prefer
    /// using `for_grade()` or `NONE` for standard configurations.
    pub const fn new(factor: f64, max_linear: f64, max_angular: f64) -> Self {
        Self {
            factor,
            max_linear,
            max_angular,
        }
    }

    /// Proportional factor.
    #[must_use]
    pub fn factor(&self) -> f64 {
        self.factor
    }

    /// Absolute maximum linear speed (m/s).
    #[must_use]
    pub fn max_linear(&self) -> f64 {
        self.max_linear
    }

    /// Absolute maximum angular speed (rad/s).
    #[must_use]
    pub fn max_angular(&self) -> f64 {
        self.max_angular
    }

    /// The same limit with its factor lowered to `factor` when that is stricter.
    pub fn with_factor_at_most(mut self, factor: f64) -> Self {
        self.factor = self.factor.min(factor);
        self
    }

    /// Apply this limit to a velocity command.
    ///
    /// 1. Scale by proportional factor (capped at 1.0 — safety never amplifies).
    /// 2. Clamp to absolute caps.
    ///
    /// **Fail-safe**: NaN or invalid inputs produce immediate stop.
    #[must_use]
    pub fn apply(&self, cmd: &VelocityCommand) -> VelocityCommand {
        // Fail-safe: NaN in any input → immediate stop.
        if cmd.linear.is_nan() || cmd.angular.is_nan() || cmd.lateral.is_nan() {
            return VelocityCommand::ZERO;
        }
        if self.factor.is_nan() || self.factor <= 0.0 {
            return VelocityCommand::ZERO;
        }
        // Safety module must never amplify speed.
        let safe_factor = self.factor.min(1.0);
        // Defend against NaN/negative caps.
        let max_lin = if self.max_linear.is_nan() {
            0.0
        } else {
            self.max_linear.max(0.0)
        };
        let max_ang = if self.max_angular.is_nan() {
            0.0
        } else {
            self.max_angular.max(0.0)
        };
        cmd.scaled(safe_factor).clamped(max_lin, max_ang)
    }

    /// Look up the default speed limit for a given alarm grade.
    ///
    /// Default absolute caps follow ISO 3691-4 recommended values
    /// for indoor industrial AGV/AMR applications.
    pub fn for_grade(grade: Option<AlarmGrade>) -> Self {
        match grade {
            Some(AlarmGrade::Critical | AlarmGrade::Emergency) => Self {
                factor: 0.0,
                max_linear: 0.0,
                max_angular: 0.0,
            },
            Some(AlarmGrade::Danger) => Self {
                factor: 0.2,
                max_linear: 0.3,
                max_angular: 0.2,
            },
            Some(AlarmGrade::Warning) => Self {
                factor: 0.5,
                max_linear: 0.7,
                max_angular: 0.4,
            },
            Some(AlarmGrade::Caution) => Self {
                factor: 0.8,
                max_linear: 1.2,
                max_angular: 0.8,
            },
            None => Self::NONE,
        }
    }
}

// ── SoC band + hysteresis ────────────────────────────────────────────

/// `SoC` band tracked by [`SafetyMonitor`] for hysteresis latching.
///
/// Distinct from [`AlarmGrade`] because only battery-derived severity is
/// tracked here — other signals (interlocks, flags, E-Stop) are
/// recomputed fresh each tick and never latch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SocBand {
    /// `SoC` above the caution entry threshold — no battery alarm.
    Healthy,
    /// `SoC` in the caution band (between caution and warning entry).
    Caution,
    /// `SoC` in the warning band (between warning and danger entry).
    Warning,
    /// `SoC` in the danger band (between danger and emergency entry).
    /// No hysteresis — immediate classification on each call.
    Danger,
    /// `SoC` below the emergency threshold, or NaN/Inf sensor input.
    /// No hysteresis — immediate fail-safe.
    Emergency,
}

impl SocBand {
    const fn code(self) -> Option<AlarmCode> {
        match self {
            Self::Healthy => None,
            Self::Caution => Some(codes::BATTERY_SOC_CAUTION),
            Self::Warning => Some(codes::BATTERY_SOC_WARNING),
            Self::Danger => Some(codes::BATTERY_SOC_DANGER),
            Self::Emergency => Some(codes::BATTERY_SOC_EMERGENCY),
        }
    }
}

/// Hysteresis margin above the entry threshold required to exit a
/// sticky band: Caution 20 ↔ 23 %, Warning 15 ↔ 18 % (both 3 percentage
/// points of delta).
///
/// Expressed as a delta so that custom thresholds set via
/// [`SafetyMonitor::set_battery_thresholds`] keep the same band width.
const BAND_HYSTERESIS_DELTA: f64 = 0.03;

// ── Thermal band + hysteresis (ADR-005) ───────

/// Thermal band tracked by [`SafetyMonitor`] for Danger→Warning
/// hysteresis latching.
///
/// Independent of [`SocBand`] because this hysteresis applies only to
/// the thermal axis. Healthy / Warning / Danger / Emergency roughly
/// mirror [`AlarmGrade`] except that `Caution` is intentionally absent —
/// [`DerateTable`](crate::power_envelope::DerateTable) already covers
/// the throughput-reduction role at that severity level; the thermal
/// `AlarmGrade` axis is reserved for safety-rated speed throttling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ThermalBand {
    /// Temperature within normal operating range — no thermal alarm.
    Healthy,
    /// Temperature in the warning band (warning ≤ t < danger on the
    /// high side). Entry is immediate on upward crossing; exit is
    /// immediate on downward crossing.
    Warning,
    /// Temperature in the danger band (danger ≤ t < emergency on the
    /// high side). Entry is immediate; exit applies a
    /// [`THERMAL_HYSTERESIS_DELTA_C`] margin on the downward transition
    /// into `Warning` to suppress flap near the boundary.
    Danger,
    /// Temperature at or above the high emergency threshold, at or
    /// below the low emergency threshold, or a non-finite (NaN/Inf)
    /// sensor value. No hysteresis — immediate fail-safe.
    Emergency,
}

/// Hysteresis margin (°C) required below the Danger entry threshold
/// before the latched band drops from `Danger` back to `Warning`.
///
/// Applies only to the downward Danger→Warning transition (ADR-005).
/// Warning entry, Warning exit (downward), and all Emergency transitions
/// (entry and exit) are immediate.
///
/// Chosen as a fixed 2°C margin rather than a percentage of the
/// threshold because thermal sensor noise is additive (≈ ±1°C typical)
/// rather than multiplicative.
const THERMAL_HYSTERESIS_DELTA_C: f64 = 2.0;

// ── SafetyMonitor ─────────────────────────────────────────────────────

/// Safety monitor — evaluates alarm conditions and grades them.
///
/// Aggregates the worst-case [`AlarmGrade`] across multiple independent
/// signals on every [`check`](Self::check) call:
///
/// - Persistent critical fault flag (latched until cleared).
/// - Contactor weld / protection flag escalation
///   ([`contactor_state_to_grade`], [`contactor_protection_to_grade`]).
/// - BMS protection flag escalation ([`bms_protection_to_grade`]).
/// - Interlock rules ([`check_interlocks`]) — all map to Emergency.
/// - E-Stop (either the external wire parameter or the latched
///   software E-Stop managed via [`activate_estop`](Self::activate_estop)).
/// - `SoC` band with hysteresis on the Caution / Warning transitions.
///
/// **Fail-safe principle**: abnormal inputs (NaN, out-of-range) always
/// produce the highest applicable alarm grade, never silence. A
/// [`report_critical_fault`](Self::report_critical_fault) call latches
/// Critical until [`clear_critical_fault`](Self::clear_critical_fault).
#[derive(Debug)]
pub struct SafetyMonitor {
    /// `SoC` below which a Caution alarm is raised.
    battery_caution_threshold: f64,
    /// `SoC` below which a Warning alarm is raised.
    battery_warning_threshold: f64,
    /// `SoC` below which a Danger alarm is raised.
    battery_danger_threshold: f64,
    /// `SoC` below which an Emergency alarm is raised.
    battery_emergency_threshold: f64,
    /// Cell/pack temperature (°C) at or above which a Warning alarm is
    /// raised (ADR-005). Defaults to `50.0`; battery-model specific values
    /// are expected to be configured via
    /// [`set_thermal_thresholds`](Self::set_thermal_thresholds).
    thermal_warning_c: f64,
    /// Cell/pack temperature (°C) at or above which a Danger alarm is
    /// raised. Default `55.0`.
    thermal_danger_c: f64,
    /// Cell/pack temperature (°C) at or above which an Emergency alarm
    /// is raised (high side). Default `60.0`.
    thermal_emergency_c: f64,
    /// Cell/pack temperature (°C) at or below which an Emergency alarm
    /// is raised (low side — sub-zero / below safe charge window).
    /// Default `-10.0`.
    thermal_low_emergency_c: f64,
    /// Latched thermal band — retained across ticks so that the
    /// Danger→Warning downward transition can apply
    /// [`THERMAL_HYSTERESIS_DELTA_C`] without flapping at the boundary.
    thermal_band: ThermalBand,
    /// Whether software E-Stop is currently active (latched).
    estop_active: bool,
    /// Whether a critical fault has been reported (hardware failure, etc.).
    /// Only clearable via explicit `clear_critical_fault()` after inspection.
    critical_fault: bool,
    /// Latched `SoC` band — retained across ticks so that hysteresis on
    /// the Caution / Warning transitions can resist noise near the
    /// entry thresholds.
    soc_band: SocBand,
    /// Thread ID of the first caller of [`check`](Self::check), captured
    /// lazily on the first call. Subsequent calls from a different
    /// thread trigger a `debug_assert` — the `SoC` band hysteresis advance
    /// is not designed for multi-thread callers (each call mutates the
    /// latch), and the monitor is expected to be owned by a single
    /// thread (typically `safety_thread`).
    ///
    /// Debug-only; zero cost in release builds. Release builds trust
    /// the ownership invariant without runtime verification.
    #[cfg(debug_assertions)]
    first_caller_thread_id: Option<std::thread::ThreadId>,
}

impl SafetyMonitor {
    #[must_use]
    pub fn new() -> Self {
        Self {
            battery_caution_threshold: 0.20,
            battery_warning_threshold: 0.15,
            battery_danger_threshold: 0.08,
            battery_emergency_threshold: 0.03,
            thermal_warning_c: 50.0,
            thermal_danger_c: 55.0,
            thermal_emergency_c: 60.0,
            thermal_low_emergency_c: -10.0,
            thermal_band: ThermalBand::Healthy,
            estop_active: false,
            critical_fault: false,
            soc_band: SocBand::Healthy,
            #[cfg(debug_assertions)]
            first_caller_thread_id: None,
        }
    }

    /// Current battery thresholds: `(caution, warning, danger, emergency)`.
    #[must_use]
    pub fn battery_thresholds(&self) -> (f64, f64, f64, f64) {
        (
            self.battery_caution_threshold,
            self.battery_warning_threshold,
            self.battery_danger_threshold,
            self.battery_emergency_threshold,
        )
    }

    /// Set battery thresholds with validation.
    ///
    /// Must satisfy all of the following:
    ///
    /// - `0 < emergency < danger < warning < caution ≤ 1.0` (strict
    ///   ordering).
    /// - `caution − warning ≥ BAND_HYSTERESIS_DELTA` — otherwise the
    ///   Warning recovery exit (`warning + BAND_HYSTERESIS_DELTA`) would
    ///   sit above the Caution entry, making Warning stick in a range
    ///   the classifier would otherwise call Caution.
    /// - `caution + BAND_HYSTERESIS_DELTA ≤ 1.0` — `SoC` is normalized
    ///   to `[0, 1]`, so an unreachable Caution exit above 1.0 would
    ///   leave the latch permanently stuck.
    ///
    /// On success also clears the latched `SoC` band so the next
    /// [`check`](Self::check) re-evaluates against the new thresholds cleanly.
    ///
    /// # Errors
    ///
    /// Returns `Err(&'static str)` describing the first violated invariant:
    /// - any threshold is `NaN`,
    /// - strict ordering `0 < emergency < danger < warning < caution ≤ 1.0` is broken,
    /// - `caution − warning < BAND_HYSTERESIS_DELTA` (hysteresis gap violated),
    /// - `caution + BAND_HYSTERESIS_DELTA > 1.0` (Caution recovery exit unreachable).
    pub fn set_battery_thresholds(
        &mut self,
        caution: f64,
        warning: f64,
        danger: f64,
        emergency: f64,
    ) -> Result<(), &'static str> {
        if emergency.is_nan() || danger.is_nan() || warning.is_nan() || caution.is_nan() {
            return Err("thresholds must not be NaN");
        }
        if !(0.0 < emergency
            && emergency < danger
            && danger < warning
            && warning < caution
            && caution <= 1.0)
        {
            return Err("must satisfy: 0 < emergency < danger < warning < caution <= 1.0");
        }
        if caution - warning < BAND_HYSTERESIS_DELTA {
            return Err(
                "caution - warning must be >= BAND_HYSTERESIS_DELTA (0.03) so the \
                 Warning recovery exit stays below the Caution entry",
            );
        }
        if caution + BAND_HYSTERESIS_DELTA > 1.0 {
            return Err(
                "caution + BAND_HYSTERESIS_DELTA (0.03) must stay <= 1.0 so the \
                 Caution recovery exit is reachable within [0, 1] SoC",
            );
        }
        self.battery_emergency_threshold = emergency;
        self.battery_danger_threshold = danger;
        self.battery_warning_threshold = warning;
        self.battery_caution_threshold = caution;
        // Discard stale hysteresis state — old-threshold bands are not
        // comparable with new-threshold bands.
        self.soc_band = SocBand::Healthy;
        Ok(())
    }

    /// Current thermal thresholds (°C):
    /// `(warning, danger, emergency, low_emergency)`.
    ///
    /// Matches the axes exposed by
    /// [`set_thermal_thresholds`](Self::set_thermal_thresholds).
    #[must_use]
    pub fn thermal_thresholds(&self) -> (f64, f64, f64, f64) {
        (
            self.thermal_warning_c,
            self.thermal_danger_c,
            self.thermal_emergency_c,
            self.thermal_low_emergency_c,
        )
    }

    /// Set thermal thresholds (°C) for the thermal classifier.
    ///
    /// Defaults follow generic Li-ion / NMC practice (Warning 50 / Danger
    /// 55 / Emergency 60 / Low Emergency -10). Battery chemistry varies
    /// (`LiFePO4`, LTO, NMC, solid-state, …) so this is expected to be
    /// surfaced via UI and tuned per deployment / per battery profile.
    ///
    /// Must satisfy all of the following:
    ///
    /// - `low_emergency < warning < danger < emergency` (strict ordering
    ///   of the three-stage high ladder plus the low sentinel).
    /// - `danger − warning ≥ THERMAL_HYSTERESIS_DELTA_C` — otherwise the
    ///   Danger recovery exit (`danger − THERMAL_HYSTERESIS_DELTA_C`)
    ///   would sit at or below the Warning entry, leaving the latch
    ///   unable to drop from Danger in a range the classifier would
    ///   otherwise call Warning.
    /// - No threshold may be `NaN` or non-finite.
    ///
    /// On success also clears the latched thermal band so the next
    /// [`check`](Self::check) re-evaluates against the new thresholds cleanly.
    ///
    /// # Errors
    ///
    /// Returns `Err(&'static str)` describing the first violated invariant:
    /// - any threshold is `NaN` or infinite,
    /// - strict ordering `low_emergency < warning < danger < emergency` is broken,
    /// - `danger − warning < THERMAL_HYSTERESIS_DELTA_C` (hysteresis gap violated).
    pub fn set_thermal_thresholds(
        &mut self,
        warning: f64,
        danger: f64,
        emergency: f64,
        low_emergency: f64,
    ) -> Result<(), &'static str> {
        if !warning.is_finite()
            || !danger.is_finite()
            || !emergency.is_finite()
            || !low_emergency.is_finite()
        {
            return Err("thermal thresholds must be finite (no NaN / Inf)");
        }
        if !(low_emergency < warning && warning < danger && danger < emergency) {
            return Err(
                "must satisfy: low_emergency < warning < danger < emergency (°C, strict ordering)",
            );
        }
        if danger - warning < THERMAL_HYSTERESIS_DELTA_C {
            return Err(
                "danger - warning must be >= THERMAL_HYSTERESIS_DELTA_C (2.0 °C) so the \
                 Danger recovery exit stays above the Warning entry",
            );
        }
        self.thermal_warning_c = warning;
        self.thermal_danger_c = danger;
        self.thermal_emergency_c = emergency;
        self.thermal_low_emergency_c = low_emergency;
        // Discard stale hysteresis — old-threshold bands are not
        // comparable with new-threshold bands.
        self.thermal_band = ThermalBand::Healthy;
        Ok(())
    }

    /// Whether software E-Stop is currently latched active.
    ///
    /// Distinct from the `estop_active` parameter passed to
    /// [`check`](Self::check): that parameter is an instantaneous wire
    /// input, this flag is the software-latched E-Stop managed by
    /// [`activate_estop`](Self::activate_estop) /
    /// [`clear_estop`](Self::clear_estop). Either path is sufficient to
    /// raise Emergency.
    #[must_use]
    pub fn is_estop_active(&self) -> bool {
        self.estop_active
    }

    /// Latch software E-Stop.
    pub fn activate_estop(&mut self) {
        self.estop_active = true;
    }

    /// Clear the software-latched E-Stop (after inspection).
    pub fn clear_estop(&mut self) {
        self.estop_active = false;
    }

    /// Report a critical fault (hardware failure, unrecoverable error).
    ///
    /// Once set, [`check`](Self::check) returns `AlarmGrade::Critical`
    /// until the fault is explicitly cleared via
    /// [`clear_critical_fault`](Self::clear_critical_fault).
    pub fn report_critical_fault(&mut self) {
        self.critical_fault = true;
    }

    /// Clear a previously reported critical fault (after physical inspection).
    pub fn clear_critical_fault(&mut self) {
        self.critical_fault = false;
    }

    /// Whether a critical fault is currently latched.
    #[must_use]
    pub fn is_critical_fault(&self) -> bool {
        self.critical_fault
    }

    /// The `SoC` band latched by the last [`check`](Self::check) call,
    /// exposed for tests and observability. Fresh monitors start in
    /// `Healthy`.
    #[cfg(test)]
    fn soc_band(&self) -> SocBand {
        self.soc_band
    }

    /// The thermal band latched by the last [`check`](Self::check) call,
    /// exposed for tests and observability. Fresh monitors start in
    /// `Healthy`.
    #[cfg(test)]
    fn thermal_band(&self) -> ThermalBand {
        self.thermal_band
    }

    /// Evaluate the current safety state and return the worst-case
    /// [`AlarmGrade`].
    ///
    /// The monitor inspects every independent signal and returns the
    /// highest grade encountered. Signals are, in increasing severity
    /// priority but without short-circuit (worst-wins):
    ///
    /// 1. `SoC` band (with hysteresis on Caution / Warning).
    /// 2. Thermal band on `battery.max_cell_temp_c` (ADR-005; independent
    ///    of BMS protection flags so that a low-quality BMS IC that fails
    ///    to raise a thermal flag still produces a safety grade from the
    ///    continuous temperature reading).
    /// 3. Interlock rules (`ChargeContactorConducting`, `EmergencyStopInput`,
    ///    `BatteryStateBlocksMotion`).
    /// 4. E-Stop (parameter or latched software E-Stop).
    /// 5. Contactor bank protection flags.
    /// 6. BMS protection flags.
    /// 7. Contactor welded state (always Critical).
    /// 8. Persistent critical fault.
    ///
    /// **Fail-safe**: NaN or infinite `SoC` produces `Emergency` via the
    /// `SoC` band classifier. NaN / non-finite `max_cell_temp_c`
    /// produces `Emergency` via the thermal classifier. "Missing data"
    /// (e.g. transient serial packet loss) is the driver's
    /// responsibility to absorb via last-known-good — see the driver
    /// contract in ADR-005.
    ///
    /// **Side effect**: advances the internal `SoC` band latch on every
    /// call, even when a higher-severity signal from another source
    /// wins. This keeps the latch consistent with the freshest battery
    /// reading so later ticks — after the other signal clears — recover
    /// through the hysteresis path rather than from a stale band.
    #[must_use]
    pub fn check(
        &mut self,
        battery: &BatteryStatus,
        bank: &ContactorBankStatus,
        estop_active: bool,
    ) -> Option<AlarmGrade> {
        // Single-thread ownership guard (debug only). The SoC band
        // hysteresis latch is advanced on every call — if two threads
        // call `check` against the same monitor they race each other's
        // latch in semantically surprising ways. Lazy-capture the first
        // caller's thread id and assert subsequent calls match.
        #[cfg(debug_assertions)]
        {
            let current = std::thread::current().id();
            match self.first_caller_thread_id {
                None => self.first_caller_thread_id = Some(current),
                Some(expected) => debug_assert_eq!(
                    current, expected,
                    "SafetyMonitor::check was first called from {expected:?} but now from \
                     {current:?}. SoC band hysteresis is not safe under multi-thread caller \
                     advance — the monitor must be owned by a single thread (typically \
                     safety_thread).",
                ),
            }
        }

        let mut active = ActiveAlarms::NONE;
        self.check_alarms(battery, bank, estop_active, &mut active);
        active.worst_by_catalog()
    }

    /// Raises into `out` the catalog code of every signal [`check`](Self::check)
    /// evaluates, so each alarm stays visible even when a worse one decides the
    /// grade (ADR-079). `estop_requested` raises `ESTOP_REQUESTED`; the latch set by
    /// [`activate_estop`](Self::activate_estop) raises `STOP_LATCHED`.
    ///
    /// Advances the `SoC` and thermal band latches exactly as `check` does.
    pub fn check_alarms(
        &mut self,
        battery: &BatteryStatus,
        bank: &ContactorBankStatus,
        estop_requested: bool,
        out: &mut ActiveAlarms,
    ) {
        // Advance hysteresis state first so it stays consistent with
        // the battery reading regardless of whether a higher-severity
        // signal from another source wins this tick.
        if let Some(code) = self.classify_soc(battery.preferred_soc) {
            out.raise(code);
        }
        // Independent of the BMS thermal flags: a low-quality BMS that fails to
        // raise one must not silence the continuous reading (ADR-005).
        if let Some(code) = self.classify_thermal(battery.max_cell_temp_c) {
            out.raise(code);
        }
        raise_bms_alarms(battery.protection_flags, out);
        raise_contactor_alarms(bank, out);
        raise_interlock_alarms(battery, bank, out);
        // Only raises: `out` may already carry another source's alarms.
        for (code, on) in [
            (codes::ESTOP_REQUESTED, estop_requested),
            (codes::STOP_LATCHED, self.estop_active),
            (codes::CRITICAL_FAULT, self.critical_fault),
        ] {
            if on {
                out.raise(code);
            }
        }
    }

    /// Compute the speed limit for the current alarm grade.
    pub fn speed_limit(alarm: Option<AlarmGrade>) -> SafetySpeedLimit {
        SafetySpeedLimit::for_grade(alarm)
    }

    /// Classify `SoC` into a band with Caution / Warning hysteresis, and
    /// update the latched band. Returns the alarm code for the new
    /// band (if any).
    ///
    /// `preferred_soc` is a raw sensor reading; NaN / Inf collapses to
    /// `Emergency` (sensor fault assumed) without touching any
    /// threshold comparison path.
    fn classify_soc(&mut self, preferred_soc: f32) -> Option<AlarmCode> {
        let soc = f64::from(preferred_soc);

        if !soc.is_finite() {
            self.soc_band = SocBand::Emergency;
            return Some(codes::BATTERY_SOC_INVALID);
        }

        // Pure (ratcheting-down) classification against absolute
        // thresholds, most-severe first.
        let pure = if soc <= self.battery_emergency_threshold {
            SocBand::Emergency
        } else if soc <= self.battery_danger_threshold {
            SocBand::Danger
        } else if soc <= self.battery_warning_threshold {
            SocBand::Warning
        } else if soc <= self.battery_caution_threshold {
            SocBand::Caution
        } else {
            SocBand::Healthy
        };

        // Hysteresis applies only on the upward (recovery) transitions
        // out of Caution / Warning. Danger / Emergency always use
        // immediate classification (no latching).
        let next = match (self.soc_band, pure) {
            (SocBand::Warning, SocBand::Caution | SocBand::Healthy)
                if soc < self.battery_warning_threshold + BAND_HYSTERESIS_DELTA =>
            {
                SocBand::Warning
            }
            (SocBand::Caution, SocBand::Healthy)
                if soc < self.battery_caution_threshold + BAND_HYSTERESIS_DELTA =>
            {
                SocBand::Caution
            }
            _ => pure,
        };

        self.soc_band = next;
        next.code()
    }

    /// Classify `max_cell_temp_c` into a thermal band with Danger→Warning
    /// hysteresis and update the latched band. Returns the alarm code
    /// for the new band (if any).
    ///
    /// Independent of BMS protection flags; both are combined via
    /// worst-wins in [`check`](Self::check). See ADR-005.
    ///
    /// **Sensor fault**: NaN or non-finite `max_cell_temp_c` collapses
    /// to `Emergency` (sensor hardware fault). "Missing data" (transient
    /// serial packet loss, etc.) is the driver's responsibility to
    /// absorb via last-known-good — this classifier does not attempt to
    /// detect staleness. Per the ADR-005 driver contract, the driver
    /// surfaces extended communication loss via
    /// `BmsProtectionFlags::COMMUNICATION_LOST` (→ Danger).
    fn classify_thermal(&mut self, max_cell_temp_c: f32) -> Option<AlarmCode> {
        let temp = f64::from(max_cell_temp_c);

        if !temp.is_finite() {
            self.thermal_band = ThermalBand::Emergency;
            return Some(codes::BATTERY_TEMP_INVALID);
        }

        // Pure classification against the high-side ladder plus the
        // low-side emergency sentinel. Most-severe first on the high
        // side so that the `if` chain short-circuits correctly when
        // thresholds are close to each other.
        let pure = if temp >= self.thermal_emergency_c || temp <= self.thermal_low_emergency_c {
            ThermalBand::Emergency
        } else if temp >= self.thermal_danger_c {
            ThermalBand::Danger
        } else if temp >= self.thermal_warning_c {
            ThermalBand::Warning
        } else {
            ThermalBand::Healthy
        };

        // Hysteresis applies only on the downward Danger → Warning
        // transition. Emergency entry/exit and Warning entry/exit are
        // immediate. The latched band sticks at Danger until the
        // temperature drops by `THERMAL_HYSTERESIS_DELTA_C` below the
        // Danger entry.
        let next = match (self.thermal_band, pure) {
            (ThermalBand::Danger, ThermalBand::Warning | ThermalBand::Healthy)
                if temp > self.thermal_danger_c - THERMAL_HYSTERESIS_DELTA_C =>
            {
                ThermalBand::Danger
            }
            _ => pure,
        };

        self.thermal_band = next;
        match next {
            ThermalBand::Healthy => None,
            ThermalBand::Warning => Some(codes::BATTERY_TEMP_WARNING),
            ThermalBand::Danger => Some(codes::BATTERY_TEMP_DANGER),
            ThermalBand::Emergency if temp <= self.thermal_low_emergency_c => {
                Some(codes::BATTERY_TEMP_LOW_EMERGENCY)
            }
            ThermalBand::Emergency => Some(codes::BATTERY_TEMP_HIGH_EMERGENCY),
        }
    }
}

impl Default for SafetyMonitor {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_device::bms::{BmsProtectionFlags, ChargeState};
    use probe_device::contactor::{ContactorProtectionFlags, ContactorState};

    // ── Test fixtures ────────────────────────────────────────────────

    /// Healthy `BatteryStatus` with a given `SoC` — all other fields at
    /// their permissive defaults (matches `BatteryStatus::UNKNOWN`
    /// except for the configurable `SoC` and a Discharging state so that
    /// interlocks don't block motion).
    fn battery(soc: f32) -> BatteryStatus {
        BatteryStatus {
            preferred_soc: soc,
            charge_state: ChargeState::Discharging,
            ..BatteryStatus::UNKNOWN
        }
    }

    /// Healthy `ContactorBankStatus` — no welded / conducting contactors,
    /// no flags, no E-Stop.
    fn healthy_bank() -> ContactorBankStatus {
        ContactorBankStatus::UNKNOWN
    }

    // ── SafetyMonitor grade tests ─────────────────────────────────────

    #[test]
    fn no_alarm_when_healthy() {
        let mut monitor = SafetyMonitor::new();
        assert!(
            monitor
                .check(&battery(0.8), &healthy_bank(), false)
                .is_none()
        );
    }

    #[test]
    fn caution_on_moderate_battery() {
        let mut monitor = SafetyMonitor::new();
        // Between caution (0.20) and warning (0.15)
        assert_eq!(
            monitor.check(&battery(0.18), &healthy_bank(), false),
            Some(AlarmGrade::Caution),
        );
    }

    #[test]
    fn warning_on_low_battery() {
        let mut monitor = SafetyMonitor::new();
        // Between warning (0.15) and danger (0.08)
        assert_eq!(
            monitor.check(&battery(0.12), &healthy_bank(), false),
            Some(AlarmGrade::Warning),
        );
    }

    #[test]
    fn danger_on_very_low_battery() {
        let mut monitor = SafetyMonitor::new();
        // Between danger (0.08) and emergency (0.03)
        assert_eq!(
            monitor.check(&battery(0.05), &healthy_bank(), false),
            Some(AlarmGrade::Danger),
        );
    }

    #[test]
    fn emergency_on_critical_battery() {
        let mut monitor = SafetyMonitor::new();
        assert_eq!(
            monitor.check(&battery(0.02), &healthy_bank(), false),
            Some(AlarmGrade::Emergency),
        );
    }

    #[test]
    fn emergency_on_latched_estop() {
        let mut monitor = SafetyMonitor::new();
        monitor.activate_estop();
        assert!(monitor.is_estop_active());
        assert_eq!(
            monitor.check(&battery(0.8), &healthy_bank(), false),
            Some(AlarmGrade::Emergency),
        );
    }

    #[test]
    fn emergency_on_parameter_estop() {
        let mut monitor = SafetyMonitor::new();
        assert!(!monitor.is_estop_active());
        // Parameter-driven E-Stop (e.g. wire input) — no internal latch.
        assert_eq!(
            monitor.check(&battery(0.8), &healthy_bank(), true),
            Some(AlarmGrade::Emergency),
        );
        // Still no latch after the call.
        assert!(!monitor.is_estop_active());
    }

    #[test]
    fn clear_estop_removes_alarm() {
        let mut monitor = SafetyMonitor::new();
        monitor.activate_estop();
        monitor.clear_estop();
        assert!(!monitor.is_estop_active());
        assert!(
            monitor
                .check(&battery(0.8), &healthy_bank(), false)
                .is_none()
        );
    }

    #[test]
    fn custom_thresholds() {
        let mut monitor = SafetyMonitor::new();
        monitor
            .set_battery_thresholds(0.40, 0.30, 0.15, 0.05)
            .unwrap();
        assert_eq!(
            monitor.check(&battery(0.35), &healthy_bank(), false),
            Some(AlarmGrade::Caution),
        );
        assert_eq!(
            monitor.check(&battery(0.25), &healthy_bank(), false),
            Some(AlarmGrade::Warning),
        );
        assert_eq!(
            monitor.check(&battery(0.10), &healthy_bank(), false),
            Some(AlarmGrade::Danger),
        );
        assert_eq!(
            monitor.check(&battery(0.03), &healthy_bank(), false),
            Some(AlarmGrade::Emergency),
        );
        assert!(
            monitor
                .check(&battery(0.50), &healthy_bank(), false)
                .is_none()
        );
    }

    #[test]
    fn threshold_inversion_rejected() {
        let mut monitor = SafetyMonitor::new();
        // emergency > danger → invalid
        assert!(
            monitor
                .set_battery_thresholds(0.40, 0.30, 0.05, 0.10)
                .is_err()
        );
    }

    #[test]
    fn threshold_nan_rejected() {
        let mut monitor = SafetyMonitor::new();
        assert!(
            monitor
                .set_battery_thresholds(f64::NAN, 0.30, 0.15, 0.05)
                .is_err()
        );
    }

    #[test]
    fn threshold_narrow_caution_warning_gap_rejected() {
        // caution - warning = 0.02 < BAND_HYSTERESIS_DELTA (0.03). With
        // this gap the Warning exit (warning + 0.03 = 0.18) would sit
        // above the Caution entry (0.17), which breaks the hysteresis
        // invariant.
        let mut monitor = SafetyMonitor::new();
        assert!(
            monitor
                .set_battery_thresholds(0.17, 0.15, 0.08, 0.03)
                .is_err()
        );
    }

    #[test]
    fn threshold_caution_exit_above_one_rejected() {
        // caution + BAND_HYSTERESIS_DELTA > 1.0 means the Caution
        // recovery exit is unreachable (SoC ≤ 1.0), so the latch would
        // never release.
        let mut monitor = SafetyMonitor::new();
        assert!(
            monitor
                .set_battery_thresholds(0.99, 0.30, 0.15, 0.05)
                .is_err()
        );
    }

    #[test]
    fn nan_battery_produces_emergency() {
        let mut monitor = SafetyMonitor::new();
        assert_eq!(
            monitor.check(&battery(f32::NAN), &healthy_bank(), false),
            Some(AlarmGrade::Emergency),
        );
    }

    #[test]
    fn infinite_battery_produces_emergency() {
        let mut monitor = SafetyMonitor::new();
        assert_eq!(
            monitor.check(&battery(f32::INFINITY), &healthy_bank(), false),
            Some(AlarmGrade::Emergency),
        );
    }

    #[test]
    fn critical_fault_produces_critical_grade() {
        let mut monitor = SafetyMonitor::new();
        monitor.report_critical_fault();
        assert_eq!(
            monitor.check(&battery(0.8), &healthy_bank(), false),
            Some(AlarmGrade::Critical),
        );
    }

    #[test]
    fn critical_fault_overrides_estop() {
        let mut monitor = SafetyMonitor::new();
        monitor.activate_estop();
        monitor.report_critical_fault();
        // Critical > Emergency — worst-wins must survive both being set.
        assert_eq!(
            monitor.check(&battery(0.8), &healthy_bank(), false),
            Some(AlarmGrade::Critical),
        );
    }

    #[test]
    fn clear_critical_fault() {
        let mut monitor = SafetyMonitor::new();
        monitor.report_critical_fault();
        monitor.clear_critical_fault();
        assert!(
            monitor
                .check(&battery(0.8), &healthy_bank(), false)
                .is_none()
        );
    }

    #[test]
    fn alarm_grade_ordering() {
        assert!(AlarmGrade::Caution < AlarmGrade::Warning);
        assert!(AlarmGrade::Warning < AlarmGrade::Danger);
        assert!(AlarmGrade::Danger < AlarmGrade::Emergency);
        assert!(AlarmGrade::Emergency < AlarmGrade::Critical);
    }

    // ── SoC hysteresis ────────────────────────────────────────────────

    #[test]
    fn hysteresis_caution_sticks_in_recovery_zone() {
        let mut monitor = SafetyMonitor::new();
        // Enter Caution (below 0.20).
        assert_eq!(
            monitor.check(&battery(0.19), &healthy_bank(), false),
            Some(AlarmGrade::Caution),
        );
        // Recover into 0.20–0.23 hysteresis zone — stay Caution.
        assert_eq!(
            monitor.check(&battery(0.22), &healthy_bank(), false),
            Some(AlarmGrade::Caution),
        );
        // Cross the 0.23 exit threshold — drop to Healthy.
        assert_eq!(monitor.check(&battery(0.23), &healthy_bank(), false), None);
    }

    #[test]
    fn hysteresis_warning_sticks_in_recovery_zone() {
        let mut monitor = SafetyMonitor::new();
        // Enter Warning.
        assert_eq!(
            monitor.check(&battery(0.14), &healthy_bank(), false),
            Some(AlarmGrade::Warning),
        );
        // Recover into 0.15–0.18 hysteresis zone — stay Warning.
        assert_eq!(
            monitor.check(&battery(0.17), &healthy_bank(), false),
            Some(AlarmGrade::Warning),
        );
        // Cross the 0.18 exit — drop to Caution (still below 0.20).
        assert_eq!(
            monitor.check(&battery(0.19), &healthy_bank(), false),
            Some(AlarmGrade::Caution),
        );
    }

    #[test]
    fn hysteresis_large_recovery_skips_intermediate_bands() {
        let mut monitor = SafetyMonitor::new();
        // Enter Warning.
        assert_eq!(
            monitor.check(&battery(0.14), &healthy_bank(), false),
            Some(AlarmGrade::Warning),
        );
        // A jump clear of every exit threshold releases all alarms in
        // one step — hysteresis only guards single-band noise, not
        // legitimate rapid-recovery readings (e.g. a BMS reconnect
        // delivering a fresh SoC estimate).
        assert_eq!(monitor.check(&battery(0.80), &healthy_bank(), false), None);
    }

    #[test]
    fn hysteresis_downward_transitions_immediate() {
        let mut monitor = SafetyMonitor::new();
        // Values chosen just below each entry threshold so that the
        // test is robust to the f32 → f64 promotion that happens
        // inside the monitor (exact-threshold probes would be
        // sensitive to representation error on the `0.2 / 0.15 / ...`
        // constants).
        assert_eq!(
            monitor.check(&battery(0.199), &healthy_bank(), false),
            Some(AlarmGrade::Caution),
        );
        assert_eq!(
            monitor.check(&battery(0.149), &healthy_bank(), false),
            Some(AlarmGrade::Warning),
        );
        assert_eq!(
            monitor.check(&battery(0.079), &healthy_bank(), false),
            Some(AlarmGrade::Danger),
        );
        assert_eq!(
            monitor.check(&battery(0.029), &healthy_bank(), false),
            Some(AlarmGrade::Emergency),
        );
    }

    #[test]
    fn hysteresis_danger_emergency_no_sticky_recovery() {
        let mut monitor = SafetyMonitor::new();
        // Enter Danger.
        assert_eq!(
            monitor.check(&battery(0.05), &healthy_bank(), false),
            Some(AlarmGrade::Danger),
        );
        // Recover just above the danger threshold — Danger/Emergency
        // bands carry no hysteresis so the classifier drops to Warning.
        assert_eq!(
            monitor.check(&battery(0.09), &healthy_bank(), false),
            Some(AlarmGrade::Warning),
        );
    }

    #[test]
    fn hysteresis_cleared_on_threshold_change() {
        let mut monitor = SafetyMonitor::new();
        assert_eq!(
            monitor.check(&battery(0.19), &healthy_bank(), false),
            Some(AlarmGrade::Caution),
        );
        monitor
            .set_battery_thresholds(0.50, 0.30, 0.15, 0.05)
            .unwrap();
        // Latch should have been reset to Healthy — 0.19 now qualifies
        // as Warning under the new thresholds (0.19 ≤ 0.30 > 0.15).
        assert_eq!(
            monitor.check(&battery(0.19), &healthy_bank(), false),
            Some(AlarmGrade::Warning),
        );
    }

    #[test]
    fn soc_band_tracks_latched_state() {
        let mut monitor = SafetyMonitor::new();
        assert_eq!(monitor.soc_band(), SocBand::Healthy);
        let _ = monitor.check(&battery(0.18), &healthy_bank(), false);
        assert_eq!(monitor.soc_band(), SocBand::Caution);
        let _ = monitor.check(&battery(0.12), &healthy_bank(), false);
        assert_eq!(monitor.soc_band(), SocBand::Warning);
    }

    // ── Interlock integration ────────────────────────────────────────

    #[test]
    fn charge_contactor_closed_forces_emergency() {
        let mut monitor = SafetyMonitor::new();
        let bank = ContactorBankStatus {
            charge_state: Some(ContactorState::Closed),
            ..ContactorBankStatus::UNKNOWN
        };
        assert_eq!(
            monitor.check(&battery(0.8), &bank, false),
            Some(AlarmGrade::Emergency),
        );
    }

    #[test]
    fn bank_estop_forces_emergency() {
        let mut monitor = SafetyMonitor::new();
        let bank = ContactorBankStatus {
            estop_asserted: true,
            ..ContactorBankStatus::UNKNOWN
        };
        assert_eq!(
            monitor.check(&battery(0.8), &bank, false),
            Some(AlarmGrade::Emergency),
        );
    }

    #[test]
    fn battery_precharging_forces_emergency() {
        let mut monitor = SafetyMonitor::new();
        let b = BatteryStatus {
            charge_state: ChargeState::PreCharging,
            ..BatteryStatus::UNKNOWN
        };
        assert_eq!(
            monitor.check(&b, &healthy_bank(), false),
            Some(AlarmGrade::Emergency),
        );
    }

    // ── BMS / Contactor flag integration ─────────────────────────────

    #[test]
    fn bms_thermal_runaway_elevates_to_critical() {
        let mut monitor = SafetyMonitor::new();
        let b = BatteryStatus {
            protection_flags: BmsProtectionFlags::THERMAL_RUNAWAY,
            charge_state: ChargeState::Discharging,
            ..BatteryStatus::UNKNOWN
        };
        assert_eq!(
            monitor.check(&b, &healthy_bank(), false),
            Some(AlarmGrade::Critical),
        );
    }

    #[test]
    fn contactor_welded_elevates_to_critical() {
        let mut monitor = SafetyMonitor::new();
        let bank = ContactorBankStatus {
            main_state: Some(ContactorState::Welded),
            ..ContactorBankStatus::UNKNOWN
        };
        assert_eq!(
            monitor.check(&battery(0.8), &bank, false),
            Some(AlarmGrade::Critical),
        );
    }

    #[test]
    fn contactor_coil_fault_is_danger() {
        let mut monitor = SafetyMonitor::new();
        let bank = ContactorBankStatus {
            protection_flags: ContactorProtectionFlags::COIL_OVER_TEMPERATURE,
            ..ContactorBankStatus::UNKNOWN
        };
        assert_eq!(
            monitor.check(&battery(0.8), &bank, false),
            Some(AlarmGrade::Danger),
        );
    }

    #[test]
    fn bms_warning_combines_with_soc_caution_worst_wins() {
        let mut monitor = SafetyMonitor::new();
        // SoC at Caution (0.18) AND BMS calibration-invalid (Warning):
        // worst-wins → Warning.
        let b = BatteryStatus {
            preferred_soc: 0.18,
            protection_flags: BmsProtectionFlags::CALIBRATION_INVALID,
            charge_state: ChargeState::Discharging,
            ..BatteryStatus::UNKNOWN
        };
        assert_eq!(
            monitor.check(&b, &healthy_bank(), false),
            Some(AlarmGrade::Warning),
        );
    }

    #[test]
    fn critical_fault_overrides_contactor_welded() {
        let mut monitor = SafetyMonitor::new();
        monitor.report_critical_fault();
        let bank = ContactorBankStatus {
            main_state: Some(ContactorState::Welded),
            ..ContactorBankStatus::UNKNOWN
        };
        // Both yield Critical — result must not degrade.
        assert_eq!(
            monitor.check(&battery(0.8), &bank, false),
            Some(AlarmGrade::Critical),
        );
    }

    // ── SafetySpeedLimit tests ────────────────────────────────────────

    #[test]
    fn speed_limit_critical_stops() {
        let limit = SafetySpeedLimit::for_grade(Some(AlarmGrade::Critical));
        let cmd = VelocityCommand::new(1.5, 1.0);
        let result = limit.apply(&cmd);
        assert!(result.is_stopped());
    }

    #[test]
    fn speed_limit_emergency_stops() {
        let limit = SafetySpeedLimit::for_grade(Some(AlarmGrade::Emergency));
        let cmd = VelocityCommand::new(1.5, 1.0);
        let result = limit.apply(&cmd);
        assert!(result.is_stopped());
    }

    #[test]
    fn speed_limit_critical_and_emergency_are_equivalent() {
        // Both full-stop grades MUST produce identical speed limits — the
        // Critical > Emergency ordering governs lifecycle only, never
        // velocity output. If they diverge, either would mask the other
        // depending on iteration order in `highest_grade`.
        let critical = SafetySpeedLimit::for_grade(Some(AlarmGrade::Critical));
        let emergency = SafetySpeedLimit::for_grade(Some(AlarmGrade::Emergency));
        assert_eq!(critical, emergency);
    }

    #[test]
    fn for_grade_is_exhaustive_over_all_variants() {
        // Compile-time exhaustiveness via match is implicit in for_grade;
        // this test pins the full-stop predicate to each variant.
        for g in [
            AlarmGrade::Caution,
            AlarmGrade::Warning,
            AlarmGrade::Danger,
            AlarmGrade::Emergency,
            AlarmGrade::Critical,
        ] {
            let limit = SafetySpeedLimit::for_grade(Some(g));
            if g.is_full_stop() {
                assert!(
                    (limit.factor() - 0.0).abs() < 1e-12,
                    "grade {g:?} is full-stop but factor != 0"
                );
            } else {
                assert!(
                    limit.factor() > 0.0 && limit.factor() <= 1.0,
                    "operational grade {g:?} has invalid factor {}",
                    limit.factor()
                );
            }
        }
    }

    #[test]
    fn speed_limit_danger_aggressive_reduction() {
        let limit = SafetySpeedLimit::for_grade(Some(AlarmGrade::Danger));
        // 1.5 * 0.2 = 0.3, cap 0.3 → 0.3
        let cmd = VelocityCommand::new(1.5, 0.0);
        let result = limit.apply(&cmd);
        assert!((result.linear - 0.3).abs() < 1e-9);
    }

    #[test]
    fn speed_limit_warning_factor_and_cap() {
        let limit = SafetySpeedLimit::for_grade(Some(AlarmGrade::Warning));
        // 1.5 * 0.5 = 0.75, cap 0.7 → 0.7 (cap wins)
        let cmd = VelocityCommand::new(1.5, 0.0);
        let result = limit.apply(&cmd);
        assert!((result.linear - 0.7).abs() < 1e-9);
    }

    #[test]
    fn speed_limit_warning_cap_defends_against_misconfiguration() {
        let limit = SafetySpeedLimit::for_grade(Some(AlarmGrade::Warning));
        // 40 * 0.5 = 20.0, cap 0.7 → 0.7 (cap wins)
        let cmd = VelocityCommand::new(40.0, 0.0);
        let result = limit.apply(&cmd);
        assert!(
            (result.linear - 0.7).abs() < 1e-9,
            "absolute cap should defend, got {}",
            result.linear,
        );
    }

    #[test]
    fn speed_limit_caution_factor_and_cap() {
        let limit = SafetySpeedLimit::for_grade(Some(AlarmGrade::Caution));
        // 1.5 * 0.8 = 1.2, cap 1.2 → 1.2
        let cmd = VelocityCommand::new(1.5, 0.0);
        let result = limit.apply(&cmd);
        assert!((result.linear - 1.2).abs() < 1e-9);
    }

    #[test]
    fn speed_limit_caution_cap_defends() {
        let limit = SafetySpeedLimit::for_grade(Some(AlarmGrade::Caution));
        // 40 * 0.8 = 32.0, cap 1.2 → 1.2
        let cmd = VelocityCommand::new(40.0, 0.0);
        let result = limit.apply(&cmd);
        assert!(
            (result.linear - 1.2).abs() < 1e-9,
            "cap should defend at caution, got {}",
            result.linear,
        );
    }

    // RATIONALE: `SafetySpeedLimit::for_grade(None)` is a pass-through —
    //            input `10.0` must propagate bit-exact.
    #[allow(clippy::float_cmp)]
    #[test]
    fn speed_limit_none_no_restriction() {
        let limit = SafetySpeedLimit::for_grade(None);
        let cmd = VelocityCommand::new(10.0, 5.0);
        let result = limit.apply(&cmd);
        assert_eq!(result.linear, 10.0);
    }

    #[test]
    fn speed_limit_preserves_sign() {
        let limit = SafetySpeedLimit::for_grade(Some(AlarmGrade::Warning));
        let cmd = VelocityCommand::new(-1.0, -0.5);
        let result = limit.apply(&cmd);
        assert!(result.linear < 0.0, "should preserve negative linear");
        assert!(result.angular < 0.0, "should preserve negative angular");
    }

    #[test]
    fn speed_limit_angular_capped() {
        let limit = SafetySpeedLimit::for_grade(Some(AlarmGrade::Warning));
        // Angular: 5.0 * 0.5 = 2.5, cap 0.4 → 0.4
        let cmd = VelocityCommand::new(0.0, 5.0);
        let result = limit.apply(&cmd);
        assert!(
            (result.angular - 0.4).abs() < 1e-9,
            "angular should be capped at 0.4, got {}",
            result.angular,
        );
    }

    #[test]
    fn safety_never_amplifies_speed() {
        let limit = SafetySpeedLimit::new(2.0, 10.0, 10.0); // misconfigured: > 1.0
        let cmd = VelocityCommand::new(1.0, 0.5);
        let result = limit.apply(&cmd);
        // factor capped at 1.0 — output must not exceed input.
        assert!(result.linear <= 1.0 + 1e-12, "got {}", result.linear);
        assert!(result.angular <= 0.5 + 1e-12, "got {}", result.angular);
    }

    #[test]
    fn nan_input_produces_stop() {
        let limit = SafetySpeedLimit::NONE;
        let nan_cmd = VelocityCommand::new(f64::NAN, 1.0);
        assert!(limit.apply(&nan_cmd).is_stopped(), "NaN linear → stop");

        let nan_cmd2 = VelocityCommand::new(1.0, f64::NAN);
        assert!(limit.apply(&nan_cmd2).is_stopped(), "NaN angular → stop");
    }

    #[test]
    fn nan_factor_produces_stop() {
        let limit = SafetySpeedLimit::new(f64::NAN, 1.0, 1.0);
        let cmd = VelocityCommand::new(1.0, 0.5);
        assert!(limit.apply(&cmd).is_stopped());
    }

    #[test]
    fn negative_max_linear_does_not_panic() {
        let limit = SafetySpeedLimit::new(0.5, -1.0, 1.0); // misconfigured
        let cmd = VelocityCommand::new(1.0, 0.5);
        let result = limit.apply(&cmd);
        // max_linear clamped to 0.0 → linear must be 0.
        assert!((result.linear).abs() < 1e-12);
    }

    #[test]
    fn speed_limit_lateral_capped() {
        let limit = SafetySpeedLimit::for_grade(Some(AlarmGrade::Caution));
        // Lateral: 5.0 * 0.8 = 4.0, cap 1.2 → 1.2
        let cmd = VelocityCommand::new_3axis(0.0, 5.0, 0.0);
        let result = limit.apply(&cmd);
        assert!(
            (result.lateral - 1.2).abs() < 1e-9,
            "lateral should be capped at 1.2, got {}",
            result.lateral,
        );
    }

    // ── Thermal grade independent path (ADR-005) ──

    /// `BatteryStatus` helper with a configurable temperature. `SoC`
    /// held at a permissive 0.8 so the thermal axis is the only grade
    /// source unless the test explicitly configures otherwise.
    fn battery_with_temp(temp_c: f32) -> BatteryStatus {
        BatteryStatus {
            preferred_soc: 0.8,
            max_cell_temp_c: temp_c,
            charge_state: ChargeState::Discharging,
            ..BatteryStatus::UNKNOWN
        }
    }

    #[test]
    fn thermal_healthy_below_warning_threshold() {
        let mut monitor = SafetyMonitor::new();
        // Default warning = 50.0; 45 °C is comfortably below.
        assert_eq!(
            monitor.check(&battery_with_temp(45.0), &healthy_bank(), false),
            None,
        );
        assert_eq!(monitor.thermal_band(), ThermalBand::Healthy);
    }

    #[test]
    fn thermal_warning_at_entry_threshold() {
        let mut monitor = SafetyMonitor::new();
        // Entry uses `>= warning`, so 50.0 (default warning) itself
        // must produce Warning.
        assert_eq!(
            monitor.check(&battery_with_temp(50.0), &healthy_bank(), false),
            Some(AlarmGrade::Warning),
        );
        assert_eq!(monitor.thermal_band(), ThermalBand::Warning);
    }

    #[test]
    fn thermal_danger_between_thresholds() {
        let mut monitor = SafetyMonitor::new();
        // Default danger = 55.0, emergency = 60.0.
        assert_eq!(
            monitor.check(&battery_with_temp(57.0), &healthy_bank(), false),
            Some(AlarmGrade::Danger),
        );
        assert_eq!(monitor.thermal_band(), ThermalBand::Danger);
    }

    #[test]
    fn thermal_emergency_high_at_entry_threshold() {
        let mut monitor = SafetyMonitor::new();
        // Entry uses `>= emergency`, so 60.0 (default) itself must
        // produce Emergency on the high side.
        assert_eq!(
            monitor.check(&battery_with_temp(60.0), &healthy_bank(), false),
            Some(AlarmGrade::Emergency),
        );
        assert_eq!(monitor.thermal_band(), ThermalBand::Emergency);
    }

    #[test]
    fn thermal_emergency_low_at_entry_threshold() {
        let mut monitor = SafetyMonitor::new();
        // Low-side uses `<= low_emergency`, so -10.0 (default) itself
        // must produce Emergency.
        assert_eq!(
            monitor.check(&battery_with_temp(-10.0), &healthy_bank(), false),
            Some(AlarmGrade::Emergency),
        );
        assert_eq!(monitor.thermal_band(), ThermalBand::Emergency);
    }

    #[test]
    fn thermal_nan_produces_emergency() {
        let mut monitor = SafetyMonitor::new();
        // NaN = "physically impossible reading" — HW-level sensor fault.
        // Distinct from "missing data", which is the driver's
        // responsibility to absorb (ADR-005 driver contract).
        assert_eq!(
            monitor.check(&battery_with_temp(f32::NAN), &healthy_bank(), false),
            Some(AlarmGrade::Emergency),
        );
        assert_eq!(monitor.thermal_band(), ThermalBand::Emergency);
    }

    #[test]
    fn thermal_inf_produces_emergency() {
        let mut monitor = SafetyMonitor::new();
        assert_eq!(
            monitor.check(&battery_with_temp(f32::INFINITY), &healthy_bank(), false),
            Some(AlarmGrade::Emergency),
        );
        assert_eq!(monitor.thermal_band(), ThermalBand::Emergency);
    }

    #[test]
    fn thermal_hysteresis_latches_danger_within_delta() {
        let mut monitor = SafetyMonitor::new();
        // Step 1: enter Danger at 57 °C.
        assert_eq!(
            monitor.check(&battery_with_temp(57.0), &healthy_bank(), false),
            Some(AlarmGrade::Danger),
        );
        assert_eq!(monitor.thermal_band(), ThermalBand::Danger);
        // Step 2: drop to 54 °C (danger − 1 °C, within the 2 °C
        // hysteresis window of `danger - THERMAL_HYSTERESIS_DELTA_C =
        // 53.0`). Pure band would be Warning, but the latch must
        // sustain Danger.
        assert_eq!(
            monitor.check(&battery_with_temp(54.0), &healthy_bank(), false),
            Some(AlarmGrade::Danger),
        );
        assert_eq!(monitor.thermal_band(), ThermalBand::Danger);
    }

    #[test]
    fn thermal_hysteresis_releases_below_delta() {
        let mut monitor = SafetyMonitor::new();
        // Step 1: enter Danger.
        let _ = monitor.check(&battery_with_temp(57.0), &healthy_bank(), false);
        assert_eq!(monitor.thermal_band(), ThermalBand::Danger);
        // Step 2: drop to 52 °C — below `danger (55) -
        // THERMAL_HYSTERESIS_DELTA_C (2)` = 53, so the latch must
        // release to Warning (52 is still ≥ warning=50).
        assert_eq!(
            monitor.check(&battery_with_temp(52.0), &healthy_bank(), false),
            Some(AlarmGrade::Warning),
        );
        assert_eq!(monitor.thermal_band(), ThermalBand::Warning);
    }

    #[test]
    fn thermal_warning_entry_is_immediate_no_hysteresis() {
        let mut monitor = SafetyMonitor::new();
        // Healthy → Warning at the threshold must be instantaneous;
        // hysteresis applies only to Danger → Warning downward.
        assert_eq!(
            monitor.check(&battery_with_temp(49.9), &healthy_bank(), false),
            None,
        );
        assert_eq!(
            monitor.check(&battery_with_temp(50.0), &healthy_bank(), false),
            Some(AlarmGrade::Warning),
        );
    }

    #[test]
    fn thermal_bumps_worst_wins_with_bms_flag() {
        let mut monitor = SafetyMonitor::new();
        // Case A: temperature triggers Emergency (62 °C ≥ emergency=60)
        //         while BMS flag reports nothing — classify_thermal
        //         must lift the grade to Emergency on its own
        //         (a low-quality BMS IC that doesn't raise a thermal flag).
        let battery_hot_no_flag = BatteryStatus {
            preferred_soc: 0.8,
            max_cell_temp_c: 62.0,
            protection_flags: BmsProtectionFlags::empty(),
            charge_state: ChargeState::Discharging,
            ..BatteryStatus::UNKNOWN
        };
        assert_eq!(
            monitor.check(&battery_hot_no_flag, &healthy_bank(), false),
            Some(AlarmGrade::Emergency),
            "continuous-value thermal path must lift Emergency \
             when BMS flag is silent"
        );

        // Case B: flag triggers Warning (CalibrationInvalid → Warning
        //         per `bms_protection_to_grade`) while temperature is healthy —
        //         worst-wins must honor the flag grade.
        let mut monitor = SafetyMonitor::new();
        let battery_cold_with_flag = BatteryStatus {
            preferred_soc: 0.8,
            max_cell_temp_c: 25.0,
            protection_flags: BmsProtectionFlags::CALIBRATION_INVALID,
            charge_state: ChargeState::Discharging,
            ..BatteryStatus::UNKNOWN
        };
        assert_eq!(
            monitor.check(&battery_cold_with_flag, &healthy_bank(), false),
            Some(AlarmGrade::Warning),
            "flag-derived Warning must survive when thermal path is Healthy"
        );
    }

    #[test]
    fn set_thermal_thresholds_accepts_lifepo4_profile() {
        let mut monitor = SafetyMonitor::new();
        // LiFePO4 typically tolerates higher temperatures than NMC —
        // test fixture only; actual profile values belong to UI config.
        monitor
            .set_thermal_thresholds(55.0, 60.0, 65.0, -20.0)
            .expect("LiFePO4-style thresholds are monotonic with 5 °C gaps");
        assert_eq!(monitor.thermal_thresholds(), (55.0, 60.0, 65.0, -20.0));
        // 57 °C is still Warning under the new thresholds (was Danger
        // under defaults) — confirms the runtime reconfiguration took
        // effect.
        assert_eq!(
            monitor.check(&battery_with_temp(57.0), &healthy_bank(), false),
            Some(AlarmGrade::Warning),
        );
    }

    #[test]
    fn set_thermal_thresholds_rejects_non_monotonic() {
        let mut monitor = SafetyMonitor::new();
        // warning ≥ danger breaks strict ordering.
        assert!(
            monitor
                .set_thermal_thresholds(55.0, 55.0, 60.0, -10.0)
                .is_err()
        );
        // low_emergency ≥ warning breaks ordering.
        assert!(
            monitor
                .set_thermal_thresholds(50.0, 55.0, 60.0, 60.0)
                .is_err()
        );
        // Original defaults must still be intact after failed calls.
        assert_eq!(monitor.thermal_thresholds(), (50.0, 55.0, 60.0, -10.0));
    }

    #[test]
    fn set_thermal_thresholds_rejects_narrow_hysteresis_gap() {
        let mut monitor = SafetyMonitor::new();
        // danger − warning = 1 °C < THERMAL_HYSTERESIS_DELTA_C (2 °C)
        // would leave the Danger recovery exit at or below the Warning
        // entry, blocking the downward transition.
        assert!(
            monitor
                .set_thermal_thresholds(54.0, 55.0, 60.0, -10.0)
                .is_err()
        );
    }

    #[test]
    fn set_thermal_thresholds_rejects_nan_and_inf() {
        let mut monitor = SafetyMonitor::new();
        assert!(
            monitor
                .set_thermal_thresholds(f64::NAN, 55.0, 60.0, -10.0)
                .is_err()
        );
        assert!(
            monitor
                .set_thermal_thresholds(50.0, 55.0, f64::INFINITY, -10.0)
                .is_err()
        );
    }

    #[test]
    fn set_thermal_thresholds_clears_latched_band() {
        let mut monitor = SafetyMonitor::new();
        // Latch Danger first.
        let _ = monitor.check(&battery_with_temp(57.0), &healthy_bank(), false);
        assert_eq!(monitor.thermal_band(), ThermalBand::Danger);
        // Reconfiguration must reset the latch so stale hysteresis
        // state does not carry across threshold semantics.
        monitor
            .set_thermal_thresholds(55.0, 60.0, 65.0, -20.0)
            .expect("valid thresholds");
        assert_eq!(monitor.thermal_band(), ThermalBand::Healthy);
    }
}
