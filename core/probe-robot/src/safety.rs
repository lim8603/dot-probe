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
        Self { factor, max_linear, max_angular }
    }

    /// Proportional factor.
    #[must_use]
    pub fn factor(&self) -> f64 { self.factor }

    /// Absolute maximum linear speed (m/s).
    #[must_use]
    pub fn max_linear(&self) -> f64 { self.max_linear }

    /// Absolute maximum angular speed (rad/s).
    #[must_use]
    pub fn max_angular(&self) -> f64 { self.max_angular }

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
        let max_lin = if self.max_linear.is_nan() { 0.0 } else { self.max_linear.max(0.0) };
        let max_ang = if self.max_angular.is_nan() { 0.0 } else { self.max_angular.max(0.0) };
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

// ── SafetyMonitor ─────────────────────────────────────────────────────

/// Safety monitor — evaluates alarm conditions and grades them.
///
/// Provides battery-level and E-Stop based alarm grading.
/// Dynamic safety scanner zones are deferred to MS-005.
///
/// **Fail-safe principle**: abnormal inputs (NaN, out-of-range) always
/// produce the highest applicable alarm grade, never silence.
#[derive(Debug)]
pub struct SafetyMonitor {
    /// Battery level below which a Caution alarm is raised.
    battery_caution_threshold: f64,
    /// Battery level below which a Warning alarm is raised.
    battery_warning_threshold: f64,
    /// Battery level below which a Danger alarm is raised.
    battery_danger_threshold: f64,
    /// Battery level below which an Emergency alarm is raised.
    battery_emergency_threshold: f64,
    /// Whether E-Stop is currently active.
    estop_active: bool,
    /// Whether a critical fault has been reported (hardware failure, etc.).
    /// Only clearable via explicit `clear_critical_fault()` after inspection.
    critical_fault: bool,
}

impl SafetyMonitor {
    #[must_use]
    pub fn new() -> Self {
        Self {
            battery_caution_threshold: 0.20,
            battery_warning_threshold: 0.15,
            battery_danger_threshold: 0.08,
            battery_emergency_threshold: 0.03,
            estop_active: false,
            critical_fault: false,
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
    /// Must satisfy: `0 < emergency < danger < warning < caution ≤ 1.0`.
    /// Returns `Err` if the ordering is violated.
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
        if !(0.0 < emergency && emergency < danger && danger < warning && warning < caution && caution <= 1.0) {
            return Err("must satisfy: 0 < emergency < danger < warning < caution <= 1.0");
        }
        self.battery_emergency_threshold = emergency;
        self.battery_danger_threshold = danger;
        self.battery_warning_threshold = warning;
        self.battery_caution_threshold = caution;
        Ok(())
    }

    /// Whether E-Stop is currently active.
    #[must_use]
    pub fn is_estop_active(&self) -> bool {
        self.estop_active
    }

    /// Activate E-Stop.
    pub fn activate_estop(&mut self) {
        self.estop_active = true;
    }

    /// Clear E-Stop (after inspection).
    pub fn clear_estop(&mut self) {
        self.estop_active = false;
    }

    /// Report a critical fault (hardware failure, unrecoverable error).
    ///
    /// Once set, `check()` returns `AlarmGrade::Critical` until the fault
    /// is explicitly cleared via `clear_critical_fault()`.
    pub fn report_critical_fault(&mut self) {
        self.critical_fault = true;
    }

    /// Clear a previously reported critical fault (after physical inspection).
    pub fn clear_critical_fault(&mut self) {
        self.critical_fault = false;
    }

    /// Whether a critical fault is active.
    #[must_use]
    pub fn is_critical_fault(&self) -> bool {
        self.critical_fault
    }

    /// Check current conditions and return the highest alarm grade, if any.
    ///
    /// Checks are evaluated in priority order (highest severity first).
    ///
    /// **Fail-safe**: NaN or infinite battery readings produce `Emergency`
    /// (sensor fault assumed).
    #[must_use]
    pub fn check(&self, battery: f64) -> Option<AlarmGrade> {
        // Critical fault has highest priority — robot must not operate.
        if self.critical_fault {
            return Some(AlarmGrade::Critical);
        }

        if self.estop_active {
            return Some(AlarmGrade::Emergency);
        }

        // Fail-safe: abnormal sensor reading → Emergency.
        if battery.is_nan() || battery.is_infinite() {
            return Some(AlarmGrade::Emergency);
        }

        if battery <= self.battery_emergency_threshold {
            return Some(AlarmGrade::Emergency);
        }

        if battery <= self.battery_danger_threshold {
            return Some(AlarmGrade::Danger);
        }

        if battery <= self.battery_warning_threshold {
            return Some(AlarmGrade::Warning);
        }

        if battery <= self.battery_caution_threshold {
            return Some(AlarmGrade::Caution);
        }

        None
    }

    /// Compute the speed limit for the current alarm grade.
    pub fn speed_limit(alarm: Option<AlarmGrade>) -> SafetySpeedLimit {
        SafetySpeedLimit::for_grade(alarm)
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

    // ── SafetyMonitor tests ──────────────────────────────────────────

    #[test]
    fn no_alarm_when_healthy() {
        let monitor = SafetyMonitor::new();
        assert!(monitor.check(0.8).is_none());
    }

    #[test]
    fn caution_on_moderate_battery() {
        let monitor = SafetyMonitor::new();
        // Between caution (0.20) and warning (0.15)
        assert_eq!(monitor.check(0.18), Some(AlarmGrade::Caution));
    }

    #[test]
    fn warning_on_low_battery() {
        let monitor = SafetyMonitor::new();
        // Between warning (0.15) and danger (0.08)
        assert_eq!(monitor.check(0.12), Some(AlarmGrade::Warning));
    }

    #[test]
    fn danger_on_very_low_battery() {
        let monitor = SafetyMonitor::new();
        // Between danger (0.08) and emergency (0.03)
        assert_eq!(monitor.check(0.05), Some(AlarmGrade::Danger));
    }

    #[test]
    fn emergency_on_critical_battery() {
        let monitor = SafetyMonitor::new();
        assert_eq!(monitor.check(0.02), Some(AlarmGrade::Emergency));
    }

    #[test]
    fn emergency_on_estop() {
        let mut monitor = SafetyMonitor::new();
        monitor.activate_estop();
        assert!(monitor.is_estop_active());
        assert_eq!(monitor.check(0.8), Some(AlarmGrade::Emergency));
    }

    #[test]
    fn clear_estop() {
        let mut monitor = SafetyMonitor::new();
        monitor.activate_estop();
        monitor.clear_estop();
        assert!(!monitor.is_estop_active());
        assert!(monitor.check(0.8).is_none());
    }

    #[test]
    fn custom_thresholds() {
        let mut monitor = SafetyMonitor::new();
        monitor.set_battery_thresholds(0.40, 0.30, 0.15, 0.05).unwrap();
        assert_eq!(monitor.check(0.35), Some(AlarmGrade::Caution));
        assert_eq!(monitor.check(0.25), Some(AlarmGrade::Warning));
        assert_eq!(monitor.check(0.10), Some(AlarmGrade::Danger));
        assert_eq!(monitor.check(0.03), Some(AlarmGrade::Emergency));
        assert!(monitor.check(0.50).is_none());
    }

    #[test]
    fn threshold_inversion_rejected() {
        let mut monitor = SafetyMonitor::new();
        // emergency > danger → invalid
        assert!(monitor.set_battery_thresholds(0.40, 0.30, 0.05, 0.10).is_err());
    }

    #[test]
    fn threshold_nan_rejected() {
        let mut monitor = SafetyMonitor::new();
        assert!(monitor.set_battery_thresholds(f64::NAN, 0.30, 0.15, 0.05).is_err());
    }

    #[test]
    fn nan_battery_produces_emergency() {
        let monitor = SafetyMonitor::new();
        assert_eq!(monitor.check(f64::NAN), Some(AlarmGrade::Emergency));
    }

    #[test]
    fn critical_fault_produces_critical_grade() {
        let mut monitor = SafetyMonitor::new();
        monitor.report_critical_fault();
        assert_eq!(monitor.check(0.8), Some(AlarmGrade::Critical));
    }

    #[test]
    fn critical_fault_overrides_estop() {
        let mut monitor = SafetyMonitor::new();
        monitor.activate_estop();
        monitor.report_critical_fault();
        // Critical > Emergency
        assert_eq!(monitor.check(0.8), Some(AlarmGrade::Critical));
    }

    #[test]
    fn clear_critical_fault() {
        let mut monitor = SafetyMonitor::new();
        monitor.report_critical_fault();
        monitor.clear_critical_fault();
        assert!(monitor.check(0.8).is_none());
    }

    #[test]
    fn infinite_battery_produces_emergency() {
        let monitor = SafetyMonitor::new();
        assert_eq!(monitor.check(f64::INFINITY), Some(AlarmGrade::Emergency));
    }

    #[test]
    fn alarm_grade_ordering() {
        assert!(AlarmGrade::Caution < AlarmGrade::Warning);
        assert!(AlarmGrade::Warning < AlarmGrade::Danger);
        assert!(AlarmGrade::Danger < AlarmGrade::Emergency);
        assert!(AlarmGrade::Emergency < AlarmGrade::Critical);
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
}
