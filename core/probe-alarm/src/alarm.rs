//! Alarm and alarm code definitions.

use probe_robot::AlarmGrade;
use serde::{Deserialize, Serialize};

/// Structured alarm code following the pattern:
/// `{source}_{condition}` — e.g. `battery_low`, `scanner_disconnect`.
///
/// Alarm codes are simple strings for flexibility.  Well-known codes
/// are defined as constants on [`AlarmCode`].
///
/// The inner `String` is private so external callers cannot mutate an
/// existing `AlarmCode` in place. Construct via [`AlarmCode::new`] or
/// the well-known constants; read via [`as_str`](Self::as_str) or the
/// `Display` impl.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AlarmCode(String);

impl AlarmCode {
    /// Create a new alarm code.
    #[must_use]
    pub fn new(code: impl Into<String>) -> Self {
        Self(code.into())
    }

    /// The code string.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    // ── Well-known codes ────────────────────────────────────────────

    /// Battery level below caution threshold.
    pub const BATTERY_LOW: &str = "battery_low";
    /// Battery level below danger threshold.
    pub const BATTERY_CRITICAL: &str = "battery_critical";
    /// Emergency stop activated.
    pub const ESTOP_ACTIVATED: &str = "estop_activated";
    /// Scanner communication lost.
    pub const SCANNER_DISCONNECT: &str = "scanner_disconnect";
    /// IMU communication lost.
    pub const IMU_DISCONNECT: &str = "imu_disconnect";
    /// Sensor data stale beyond threshold.
    pub const SENSOR_STALE: &str = "sensor_stale";
    /// Motor overheated.
    pub const MOTOR_OVERHEAT: &str = "motor_overheat";
    /// Localization quality degraded.
    pub const LOCALIZATION_DEGRADED: &str = "localization_degraded";
}

impl std::fmt::Display for AlarmCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// How an active alarm clears: **what the operator must do**. See ADR-054.
///
/// The control plane does not need the protective-zone taxonomy, only
/// *"do I have to walk over and press a reset button, or will it clear
/// itself?"*. The robot or adapter derives it (hardware protective stop →
/// `Manual`, software protective stop → `Auto`); the panel turns it into a
/// one-line instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum AlarmRecovery {
    /// Clears on its own once the condition passes (soft protective stop, most
    /// graded faults). The default — a plain alarm needs no site visit.
    #[default]
    Auto,
    /// Needs a person on site — a latched hardware protective stop that only a
    /// physical reset button releases.
    Manual,
    /// Not a recoverable condition in this sense (informational).
    None,
}

/// Who authored an alarm: the authoritative layer. See ADR-055.
///
/// Orthogonal to [`Alarm::source`], which says *who the alarm is about*
/// (a robot/device id): a `robot_state_mismatch` alarm carries
/// `source = robot_id` but `origin = Control`, because the control plane
/// detected it; the robot never reported it.
///
/// `Platform` (host/OS-resource conditions an agent observes) is named in
/// ADR-055 but deliberately *not* a variant yet, so the match arms it
/// forces do not appear until something can construct it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum AlarmOrigin {
    /// Reported by the robot itself on its state stream — reflected nearly
    /// as-is (the robot is the authority). E.g. E-Stop, graded faults.
    #[default]
    Robot,
    /// Raised by the control plane's own judgement, not from a robot report.
    /// E.g. robot state mismatch, order deadline. Agent-observed managed-SW
    /// conditions fold in here too — the agent is a limb of control.
    Control,
}

impl AlarmOrigin {
    /// Stable wire string for the (stringly-typed) event lane — `AlarmRaised`
    /// carries `origin` as a `String`, decoupled from this enum like `grade`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Robot => "Robot",
            Self::Control => "Control",
        }
    }
}

/// An active alarm instance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Alarm {
    /// Structured alarm code.
    pub code: AlarmCode,
    /// Severity grade.
    pub grade: AlarmGrade,
    /// Human-readable message.
    pub message: String,
    /// Source identifier (e.g. robot ID, device ID).
    pub source: String,
    /// Timestamp when the alarm was raised (simulation time in ms).
    pub raised_at_ms: u64,
    /// Optional timeout: if set, the alarm auto-clears after this
    /// many ms without being refreshed.
    pub timeout_ms: Option<u64>,
    /// How this alarm clears: what the operator must do. See ADR-054.
    /// `#[serde(default)]` keeps payloads written before this field valid.
    #[serde(default)]
    pub recovery: AlarmRecovery,
    /// Which layer authored this alarm (ADR-055), distinct from `source`
    /// (who it is *about*). `#[serde(default)]` = `Robot` keeps payloads
    /// written before this field valid (all earlier alarms were
    /// robot-reported).
    #[serde(default)]
    pub origin: AlarmOrigin,
    /// Values the alarm's sentence is filled with, by name, so a console can word
    /// it in the viewer's language; empty when the text is not ours (a robot's).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub params: std::collections::BTreeMap<String, String>,
    /// What the alarm is about, in the closed classification the fleet imposes on
    /// robots (`power`, `drive`, … `other`); `None` for an alarm the control plane
    /// raises about itself. See ADR-079 D5.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
}

impl Alarm {
    /// Create a new alarm.
    #[must_use]
    pub fn new(
        code: impl Into<String>,
        grade: AlarmGrade,
        message: impl Into<String>,
        source: impl Into<String>,
        raised_at_ms: u64,
    ) -> Self {
        Self {
            code: AlarmCode::new(code),
            grade,
            message: message.into(),
            source: source.into(),
            raised_at_ms,
            timeout_ms: None,
            recovery: AlarmRecovery::Auto,
            origin: AlarmOrigin::Robot,
            params: std::collections::BTreeMap::new(),
            category: None,
        }
    }

    /// Set what the alarm is about. See ADR-079 D5.
    #[must_use]
    pub fn with_category(mut self, category: impl Into<String>) -> Self {
        self.category = Some(category.into());
        self
    }

    /// Set the values the alarm's sentence is filled with.
    #[must_use]
    pub fn with_params(mut self, params: std::collections::BTreeMap<String, String>) -> Self {
        self.params = params;
        self
    }

    /// Set an auto-clear timeout.
    #[must_use]
    pub fn with_timeout(mut self, timeout_ms: u64) -> Self {
        self.timeout_ms = Some(timeout_ms);
        self
    }

    /// Set how this alarm clears. See ADR-054.
    #[must_use]
    pub fn with_recovery(mut self, recovery: AlarmRecovery) -> Self {
        self.recovery = recovery;
        self
    }

    /// Set which layer authored this alarm (ADR-055). Defaults to `Robot`;
    /// control-plane alarms (mismatch, order) set `Control`.
    #[must_use]
    pub fn with_origin(mut self, origin: AlarmOrigin) -> Self {
        self.origin = origin;
        self
    }

    /// Whether this alarm has expired at the given simulation time.
    ///
    /// Uses `>=` (inclusive) so an alarm raised at `t = 1000` with
    /// `timeout_ms = 5000` expires at exactly `t = 6000`, not
    /// `t = 6001`. Inclusive deadlines match the expectations of
    /// timeout consumers that sample the clock on fixed ticks.
    #[must_use]
    pub fn is_expired(&self, now_ms: u64) -> bool {
        self.timeout_ms
            .is_some_and(|t| now_ms >= self.raised_at_ms + t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alarm_code_display() {
        let code = AlarmCode::new("battery_low");
        assert_eq!(code.to_string(), "battery_low");
        assert_eq!(code.as_str(), "battery_low");
    }

    #[test]
    fn alarm_not_expired_without_timeout() {
        let alarm = Alarm::new("test", AlarmGrade::Warning, "msg", "robot-1", 1000);
        assert!(!alarm.is_expired(999_999));
    }

    #[test]
    fn alarm_expired_with_timeout() {
        let alarm =
            Alarm::new("test", AlarmGrade::Warning, "msg", "robot-1", 1000).with_timeout(5000);
        assert!(!alarm.is_expired(5999)); // 1000 + 5000 = 6000, not yet
        assert!(alarm.is_expired(6000)); // exactly at deadline
        assert!(alarm.is_expired(7000)); // past deadline
    }

    #[test]
    fn serde_roundtrip() {
        let alarm = Alarm::new(
            "battery_low",
            AlarmGrade::Caution,
            "Battery 18%",
            "R-01",
            500,
        )
        .with_timeout(10_000);
        let json = serde_json::to_string(&alarm).unwrap();
        let restored: Alarm = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.code, alarm.code);
        assert_eq!(restored.grade, alarm.grade);
        assert_eq!(restored.timeout_ms, Some(10_000));
    }
}
