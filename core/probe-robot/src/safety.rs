use crate::types::AlarmGrade;

/// Safety monitor — evaluates alarm conditions and grades them.
///
/// In MS-002, this provides basic threshold-based checking.
/// Dynamic safety scanner zones are deferred to MS-005.
#[derive(Debug)]
pub struct SafetyMonitor {
    /// Battery level below which a Warning alarm is raised.
    pub battery_warning_threshold: f64,
    /// Battery level below which a Critical alarm is raised.
    pub battery_critical_threshold: f64,
    /// Whether E-Stop is currently active.
    estop_active: bool,
}

impl SafetyMonitor {
    #[must_use]
    pub fn new() -> Self {
        Self {
            battery_warning_threshold: 0.15,
            battery_critical_threshold: 0.05,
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
    /// Checks are evaluated in priority order (Critical first).
    #[must_use]
    pub fn check(&self, battery: f64) -> Option<AlarmGrade> {
        // Critical: E-Stop active
        if self.estop_active {
            return Some(AlarmGrade::Critical);
        }

        // Critical: battery critically low
        if battery < self.battery_critical_threshold {
            return Some(AlarmGrade::Critical);
        }

        // Warning: battery low
        if battery < self.battery_warning_threshold {
            return Some(AlarmGrade::Warning);
        }

        None
    }

    /// Apply deceleration factor based on alarm grade.
    ///
    /// - `Critical` → 0.0 (full stop)
    /// - `Warning` → 0.5 (half speed)
    /// - `Info` → 1.0 (no change)
    /// - `None` → 1.0
    #[must_use]
    pub fn deceleration_factor(alarm: Option<AlarmGrade>) -> f64 {
        match alarm {
            Some(AlarmGrade::Critical) => 0.0,
            Some(AlarmGrade::Warning) => 0.5,
            Some(AlarmGrade::Info) | None => 1.0,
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

    #[test]
    fn no_alarm_when_healthy() {
        let monitor = SafetyMonitor::new();
        assert!(monitor.check(0.8).is_none());
    }

    #[test]
    fn warning_on_low_battery() {
        let monitor = SafetyMonitor::new();
        assert_eq!(monitor.check(0.10), Some(AlarmGrade::Warning));
    }

    #[test]
    fn critical_on_very_low_battery() {
        let monitor = SafetyMonitor::new();
        assert_eq!(monitor.check(0.03), Some(AlarmGrade::Critical));
    }

    #[test]
    fn critical_on_estop() {
        let mut monitor = SafetyMonitor::new();
        monitor.activate_estop();
        assert!(monitor.is_estop_active());
        // E-Stop overrides everything
        assert_eq!(monitor.check(0.8), Some(AlarmGrade::Critical));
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
    fn deceleration_factors() {
        assert_eq!(SafetyMonitor::deceleration_factor(None), 1.0);
        assert_eq!(SafetyMonitor::deceleration_factor(Some(AlarmGrade::Info)), 1.0);
        assert_eq!(SafetyMonitor::deceleration_factor(Some(AlarmGrade::Warning)), 0.5);
        assert_eq!(SafetyMonitor::deceleration_factor(Some(AlarmGrade::Critical)), 0.0);
    }

    #[test]
    fn custom_thresholds() {
        let mut monitor = SafetyMonitor::new();
        monitor.battery_warning_threshold = 0.30;
        monitor.battery_critical_threshold = 0.10;
        assert_eq!(monitor.check(0.25), Some(AlarmGrade::Warning));
        assert_eq!(monitor.check(0.08), Some(AlarmGrade::Critical));
        assert!(monitor.check(0.50).is_none());
    }
}
