use crate::types::{AlarmGrade, VelocityCommand};

// ── SafetySpeedLimit ──────────────────────────────────────────────────

/// Per-level speed limit: proportional factor + absolute cap.
///
/// Effective limit = min(commanded × factor, absolute cap).
/// Follows ISO 3691-4 §5.3.4 safety-rated speed monitoring:
/// each safety zone has both a proportional reduction and a hard
/// absolute ceiling to defend against misconfigured profiles.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SafetySpeedLimit {
    /// Proportional factor (0.0–1.0) applied to commanded speed.
    pub factor: f64,
    /// Absolute maximum linear speed (m/s). Overrides factor if lower.
    pub max_linear: f64,
    /// Absolute maximum angular speed (rad/s). Overrides factor if lower.
    pub max_angular: f64,
}

impl SafetySpeedLimit {
    /// No restriction.
    pub const NONE: Self = Self {
        factor: 1.0,
        max_linear: f64::INFINITY,
        max_angular: f64::INFINITY,
    };

    /// Apply this limit to a velocity command.
    ///
    /// 1. Scale by proportional factor.
    /// 2. Clamp to absolute caps.
    #[must_use]
    pub fn apply(&self, cmd: &VelocityCommand) -> VelocityCommand {
        if self.factor <= 0.0 {
            return VelocityCommand::ZERO;
        }
        cmd.scaled(self.factor).clamped(self.max_linear, self.max_angular)
    }

    /// Look up the default speed limit for a given alarm grade.
    ///
    /// Default absolute caps follow ISO 3691-4 recommended values
    /// for indoor industrial AGV/AMR applications.
    #[must_use]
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
#[derive(Debug)]
pub struct SafetyMonitor {
    /// Battery level below which a Caution alarm is raised.
    pub battery_caution_threshold: f64,
    /// Battery level below which a Warning alarm is raised.
    pub battery_warning_threshold: f64,
    /// Battery level below which a Danger alarm is raised.
    pub battery_danger_threshold: f64,
    /// Battery level below which an Emergency alarm is raised.
    pub battery_emergency_threshold: f64,
    /// Whether E-Stop is currently active.
    estop_active: bool,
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
        }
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

    /// Check current conditions and return the highest alarm grade, if any.
    ///
    /// Checks are evaluated in priority order (highest severity first).
    #[must_use]
    pub fn check(&self, battery: f64) -> Option<AlarmGrade> {
        if self.estop_active {
            return Some(AlarmGrade::Emergency);
        }

        if battery < self.battery_emergency_threshold {
            return Some(AlarmGrade::Emergency);
        }

        if battery < self.battery_danger_threshold {
            return Some(AlarmGrade::Danger);
        }

        if battery < self.battery_warning_threshold {
            return Some(AlarmGrade::Warning);
        }

        if battery < self.battery_caution_threshold {
            return Some(AlarmGrade::Caution);
        }

        None
    }

    /// Compute the speed limit for the current alarm grade.
    #[must_use]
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
        monitor.battery_caution_threshold = 0.40;
        monitor.battery_warning_threshold = 0.30;
        monitor.battery_danger_threshold = 0.15;
        monitor.battery_emergency_threshold = 0.05;
        assert_eq!(monitor.check(0.35), Some(AlarmGrade::Caution));
        assert_eq!(monitor.check(0.25), Some(AlarmGrade::Warning));
        assert_eq!(monitor.check(0.10), Some(AlarmGrade::Danger));
        assert_eq!(monitor.check(0.03), Some(AlarmGrade::Emergency));
        assert!(monitor.check(0.50).is_none());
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
