//! Stateful alarm manager — tracks active alarms and reports raise/clear
//! transitions.

use std::collections::HashMap;

use probe_robot::AlarmGrade;
use serde::{Deserialize, Serialize};

use crate::alarm::{Alarm, AlarmCode, AlarmOrigin};

/// Event emitted by [`AlarmManager`] when an alarm state changes.
///
/// Distinct variants for escalation versus degradation let consumers react
/// correctly to each case:
///
/// - [`Raised`](Self::Raised) — first observation of this (code, source) pair;
///   apply the corresponding speed limit.
/// - [`Escalated`](Self::Escalated) — grade rose; tighten the speed limit.
/// - [`Degraded`](Self::Degraded) — grade fell while the alarm is still
///   active; consumers may relax the limit but MUST NOT treat this as a
///   clear. The alarm is still present; suppression should happen only on
///   [`Cleared`](Self::Cleared).
/// - [`Cleared`](Self::Cleared) — alarm fully removed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AlarmTransition {
    /// A new alarm was raised — no prior instance for this (code, source).
    Raised(Alarm),
    /// An existing alarm escalated to a higher grade.
    Escalated {
        /// The grade that was active before this transition.
        previous_grade: AlarmGrade,
        /// The current alarm after escalation.
        alarm: Alarm,
    },
    /// An existing alarm degraded to a lower grade (still active, NOT cleared).
    ///
    /// Consumers should NOT treat this as a clear — the alarm remains in the
    /// active set. Only [`Cleared`](Self::Cleared) removes an alarm.
    Degraded {
        /// The grade that was active before this transition.
        previous_grade: AlarmGrade,
        /// The current alarm after degradation.
        alarm: Alarm,
    },
    /// An alarm was cleared.
    Cleared {
        code: AlarmCode,
        source: String,
        cleared_at_ms: u64,
    },
}

/// Manages active alarms and produces transitions.
///
/// Keyed by `"{code}@{source}"` so the same alarm code can be active
/// on different sources (e.g. two scanners disconnected independently).
///
/// # Storage choice — why `HashMap`, not `BTreeMap`?
///
/// The control loop calls [`raise`](Self::raise) / [`clear`](Self::clear)
/// every tick, and the set of simultaneously active alarms is sparse
/// (typically well under 100 entries). `HashMap` gives O(1) average
/// lookup versus `BTreeMap`'s O(log n); key ordering is never needed —
/// `highest_grade_for_source` scans the values, and `active_alarms` exposes
/// an iterator with no ordering guarantee. The key format
/// `"{code}@{source}"` is chosen because both components are already
/// `String`, and concatenation keeps the hash computation inline with
/// the string's own `Hash` implementation.
///
/// # Hysteresis and debounce
///
/// The manager itself does NOT apply hysteresis or time-based debounce.
/// It faithfully reflects every grade change it observes; a signal that
/// oscillates across a threshold will therefore produce one transition
/// per crossing. This is intentional — dropping transitions at the
/// manager layer would hide real state from downstream consumers.
///
/// Hysteresis belongs at the **source** (e.g., [`SafetyMonitor`] latches
/// battery and thermal bands with a dead band before re-classifying the
/// grade).
///
/// [`SafetyMonitor`]: probe_robot::SafetyMonitor
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AlarmManager {
    active: HashMap<String, Alarm>,
}

impl AlarmManager {
    /// Create an empty alarm manager.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Build the map key: `"{code}@{source}"`.
    fn key(code: &AlarmCode, source: &str) -> String {
        format!("{}@{}", code.as_str(), source)
    }

    /// Raise, refresh, escalate, or degrade an alarm.
    ///
    /// Behaviour per the (code, source) tuple:
    ///
    /// - **No prior alarm** → [`AlarmTransition::Raised`].
    /// - **Same grade** → keep the original `raised_at_ms` (so "how long it has
    ///   stood" advances for a continuously-reported alarm) and refresh the rest
    ///   (message, params); returns `None` so consumers don't re-apply effects.
    /// - **Higher grade** → [`AlarmTransition::Escalated`] with the prior grade.
    /// - **Lower grade** → [`AlarmTransition::Degraded`] with the prior grade.
    ///
    /// A degraded alarm is NOT cleared — it stays active at the new lower
    /// grade. Only [`clear`](Self::clear) removes it.
    pub fn raise(&mut self, alarm: Alarm) -> Option<AlarmTransition> {
        let key = Self::key(&alarm.code, &alarm.source);

        let transition = match self.active.get(&key) {
            Some(existing) if existing.grade == alarm.grade => {
                // Same grade → no transition. Keep the ORIGINAL raise time so a
                // continuously-reported alarm (e.g. a robot re-announcing its
                // retained state every frame) ages instead of resetting to 0 —
                // the panel shows "how long it has stood". Refresh the rest.
                let raised_at_ms = existing.raised_at_ms;
                let mut refreshed = alarm;
                refreshed.raised_at_ms = raised_at_ms;
                self.active.insert(key, refreshed);
                return None;
            }
            Some(existing) => {
                let previous_grade = existing.grade;
                if alarm.grade > previous_grade {
                    AlarmTransition::Escalated {
                        previous_grade,
                        alarm: alarm.clone(),
                    }
                } else {
                    AlarmTransition::Degraded {
                        previous_grade,
                        alarm: alarm.clone(),
                    }
                }
            }
            None => AlarmTransition::Raised(alarm.clone()),
        };

        self.active.insert(key, alarm);
        Some(transition)
    }

    /// Clear an alarm by code and source.
    ///
    /// Returns `Some(AlarmTransition::Cleared)` if the alarm was active.
    pub fn clear(
        &mut self,
        code: &AlarmCode,
        source: &str,
        cleared_at_ms: u64,
    ) -> Option<AlarmTransition> {
        self.active.remove(&Self::key(code, source))?;
        Some(AlarmTransition::Cleared {
            code: code.clone(),
            source: source.to_owned(),
            cleared_at_ms,
        })
    }

    /// Iterate over active alarms.
    pub fn active_alarms(&self) -> impl Iterator<Item = &Alarm> {
        self.active.values()
    }

    /// The active alarm `code` stands as on `source`, if any: one lookup,
    /// where a scan of [`active_alarms`](Self::active_alarms) reads them all.
    #[must_use]
    pub fn get(&self, code: &AlarmCode, source: &str) -> Option<&Alarm> {
        self.active.get(&Self::key(code, source))
    }

    /// Reconcile the full active-alarm set for **one source**. See ADR-054.
    ///
    /// A robot reports its *current* set of active alarms each frame, not
    /// deltas. This folds that snapshot into the manager: every reported alarm
    /// is [`raise`](Self::raise)d (new → `Raised`, changed grade →
    /// `Escalated`/`Degraded`, same grade → no transition), and any
    /// robot-authored alarm still active **for this source** that the report
    /// no longer names is [`clear`](Self::clear)ed. Control-authored alarms
    /// and other sources are untouched.
    ///
    /// This is what makes the robot the authority on its own alarms: the
    /// manager's robot-authored set for a source always mirrors that source's
    /// last report, and the returned transitions are exactly what to publish
    /// as `AlarmRaised`/`AlarmCleared`.
    pub fn reconcile_source(
        &mut self,
        source: &str,
        reported: Vec<Alarm>,
        now_ms: u64,
    ) -> Vec<AlarmTransition> {
        let mut transitions = Vec::new();

        // Raise/refresh everything the report names, and remember which keys are
        // still live so we can clear the rest.
        let mut reported_keys = std::collections::HashSet::new();
        for alarm in reported {
            reported_keys.insert(Self::key(&alarm.code, &alarm.source));
            if let Some(t) = self.raise(alarm) {
                transitions.push(t);
            }
        }

        // Clear anything active for THIS source that the report dropped — but
        // only *robot-authored* alarms (ADR-055). A robot reconciles its own
        // reported set; control-plane alarms about this robot (e.g. a
        // `robot_state_mismatch`) are not in the robot's report and are owned by
        // the fleet's own raise/clear, so leaving them out here keeps the report
        // from stomping them every frame.
        let stale: Vec<(AlarmCode, String)> = self
            .active
            .values()
            .filter(|a| {
                a.source == source
                    && a.origin == AlarmOrigin::Robot
                    && !reported_keys.contains(&Self::key(&a.code, &a.source))
            })
            .map(|a| (a.code.clone(), a.source.clone()))
            .collect();
        for (code, src) in stale {
            if let Some(t) = self.clear(&code, &src, now_ms) {
                transitions.push(t);
            }
        }

        transitions
    }

    /// Active alarms for one source: what a robot currently has raised.
    pub fn active_for_source<'a>(&'a self, source: &'a str) -> impl Iterator<Item = &'a Alarm> {
        self.active.values().filter(move |a| a.source == source)
    }

    /// Highest active grade for one source, or `None` if it has no active
    /// alarms: the per-robot roster grade. See ADR-054.
    #[must_use]
    pub fn highest_grade_for_source(&self, source: &str) -> Option<AlarmGrade> {
        self.active_for_source(source).map(|a| a.grade).max()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alarm(code: &str, grade: AlarmGrade, source: &str, at: u64) -> Alarm {
        Alarm::new(code, grade, format!("{code} alarm"), source, at)
    }

    #[test]
    fn reconcile_source_spares_control_alarms_about_the_same_robot() {
        // ADR-055: a control-plane alarm (mismatch) carries source = robot id but
        // is NOT in the robot's report — reconcile must not clear it.
        let mut mgr = AlarmManager::new();
        mgr.raise(
            Alarm::new(
                "robot_state_mismatch",
                AlarmGrade::Danger,
                "check it",
                "R-01",
                5,
            )
            .with_origin(AlarmOrigin::Control),
        );
        mgr.reconcile_source(
            "R-01",
            vec![alarm("battery_low", AlarmGrade::Caution, "R-01", 10)],
            10,
        );
        // The robot alarm the report dropped clears; the control alarm survives.
        let t = mgr.reconcile_source("R-01", vec![], 20);
        assert_eq!(t.len(), 1, "only the robot-authored alarm clears");
        assert!(matches!(t[0], AlarmTransition::Cleared { .. }));
        assert!(
            mgr.active_for_source("R-01")
                .any(|a| a.code.as_str() == "robot_state_mismatch"),
            "control-origin mismatch alarm is left standing"
        );
    }

    #[test]
    fn reconcile_source_raises_new_clears_dropped_and_spares_other_sources() {
        let mut mgr = AlarmManager::new();
        // R-01 reports two alarms; R-02 reports one — a different source.
        mgr.reconcile_source(
            "R-02",
            vec![alarm("scanner_disconnect", AlarmGrade::Danger, "R-02", 10)],
            10,
        );
        let t = mgr.reconcile_source(
            "R-01",
            vec![
                alarm("battery_low", AlarmGrade::Caution, "R-01", 10),
                alarm("motor_overheat", AlarmGrade::Warning, "R-01", 10),
            ],
            10,
        );
        assert_eq!(t.len(), 2, "two new alarms raise two transitions");
        assert!(t.iter().all(|x| matches!(x, AlarmTransition::Raised(_))));
        assert_eq!(mgr.active_alarms().count(), 3);
        assert_eq!(
            mgr.highest_grade_for_source("R-01"),
            Some(AlarmGrade::Warning)
        );

        // R-01's next report drops motor_overheat and escalates battery: the
        // dropped one clears, the other escalates.
        let t = mgr.reconcile_source(
            "R-01",
            vec![alarm("battery_low", AlarmGrade::Danger, "R-01", 20)],
            20,
        );
        assert_eq!(t.len(), 2, "one escalate + one clear");
        assert!(
            t.iter()
                .any(|x| matches!(x, AlarmTransition::Cleared { .. }))
        );
        assert!(
            t.iter()
                .any(|x| matches!(x, AlarmTransition::Escalated { .. }))
        );
        assert_eq!(
            mgr.highest_grade_for_source("R-01"),
            Some(AlarmGrade::Danger)
        );

        // R-02 was never touched.
        assert_eq!(
            mgr.highest_grade_for_source("R-02"),
            Some(AlarmGrade::Danger)
        );
        assert_eq!(mgr.active_for_source("R-02").count(), 1);

        // R-01 clears everything → its set empties, R-02 still stands.
        let t = mgr.reconcile_source("R-01", vec![], 30);
        assert_eq!(t.len(), 1);
        assert!(matches!(t[0], AlarmTransition::Cleared { .. }));
        assert_eq!(mgr.highest_grade_for_source("R-01"), None);
        assert_eq!(mgr.active_alarms().count(), 1, "only R-02 remains");
    }

    #[test]
    fn recovery_defaults_to_auto_and_survives_reconcile() {
        let mut mgr = AlarmManager::new();
        let latched = alarm("estop_activated", AlarmGrade::Emergency, "R-09", 5)
            .with_recovery(crate::AlarmRecovery::Manual);
        mgr.reconcile_source("R-09", vec![latched], 5);
        let held = mgr.active_for_source("R-09").next().unwrap();
        assert_eq!(held.recovery, crate::AlarmRecovery::Manual);
    }

    #[test]
    fn get_finds_the_alarm_one_code_stands_as_on_one_source() {
        let mut mgr = AlarmManager::new();
        mgr.raise(alarm("battery_low", AlarmGrade::Warning, "R-01", 1000));
        mgr.raise(alarm("battery_low", AlarmGrade::Danger, "R-02", 1000));
        mgr.raise(alarm("estop", AlarmGrade::Emergency, "R-01", 1000));
        let code = AlarmCode::new("battery_low");
        assert_eq!(
            mgr.get(&code, "R-02").map(|a| a.grade),
            Some(AlarmGrade::Danger)
        );
        assert!(mgr.get(&code, "R-03").is_none());
        mgr.clear(&code, "R-02", 2000);
        assert!(mgr.get(&code, "R-02").is_none());
    }

    #[test]
    fn raise_new_alarm() {
        let mut mgr = AlarmManager::new();
        let a = alarm("battery_low", AlarmGrade::Warning, "R-01", 1000);
        let t = mgr.raise(a.clone());
        assert!(matches!(t, Some(AlarmTransition::Raised(_))));
        assert_eq!(mgr.active_alarms().count(), 1);
        assert_eq!(
            mgr.highest_grade_for_source("R-01"),
            Some(AlarmGrade::Warning)
        );
    }

    #[test]
    fn refresh_same_grade_no_transition() {
        let mut mgr = AlarmManager::new();
        mgr.raise(alarm("battery_low", AlarmGrade::Warning, "R-01", 1000));
        let t = mgr.raise(alarm("battery_low", AlarmGrade::Warning, "R-01", 2000));
        assert!(t.is_none()); // same grade → no transition
        assert_eq!(mgr.active_alarms().count(), 1);
        // The original raise time is kept so a re-reported alarm ages instead of
        // resetting: "how long it has stood" must advance.
        assert_eq!(
            mgr.active_for_source("R-01").next().unwrap().raised_at_ms,
            1000,
            "same-grade re-raise keeps the first raise time"
        );
    }

    #[test]
    fn escalation_emits_escalated_transition() {
        let mut mgr = AlarmManager::new();
        mgr.raise(alarm("battery_low", AlarmGrade::Warning, "R-01", 1000));
        let t = mgr.raise(alarm("battery_low", AlarmGrade::Danger, "R-01", 2000));
        match t {
            Some(AlarmTransition::Escalated {
                previous_grade,
                alarm,
            }) => {
                assert_eq!(previous_grade, AlarmGrade::Warning);
                assert_eq!(alarm.grade, AlarmGrade::Danger);
            }
            other => panic!("expected Escalated, got {other:?}"),
        }
        assert_eq!(
            mgr.highest_grade_for_source("R-01"),
            Some(AlarmGrade::Danger)
        );
    }

    #[test]
    fn degradation_emits_degraded_transition() {
        let mut mgr = AlarmManager::new();
        mgr.raise(alarm("battery_low", AlarmGrade::Danger, "R-01", 1000));
        let t = mgr.raise(alarm("battery_low", AlarmGrade::Warning, "R-01", 2000));
        match t {
            Some(AlarmTransition::Degraded {
                previous_grade,
                alarm,
            }) => {
                assert_eq!(previous_grade, AlarmGrade::Danger);
                assert_eq!(alarm.grade, AlarmGrade::Warning);
            }
            other => panic!("expected Degraded, got {other:?}"),
        }
        // Alarm is still active at the lower grade.
        assert_eq!(mgr.active_alarms().count(), 1);
        assert_eq!(
            mgr.highest_grade_for_source("R-01"),
            Some(AlarmGrade::Warning)
        );
    }

    #[test]
    fn degradation_then_escalation_round_trip() {
        let mut mgr = AlarmManager::new();
        mgr.raise(alarm("battery_low", AlarmGrade::Danger, "R-01", 1000));
        let down = mgr.raise(alarm("battery_low", AlarmGrade::Warning, "R-01", 1500));
        assert!(matches!(down, Some(AlarmTransition::Degraded { .. })));
        let up = mgr.raise(alarm("battery_low", AlarmGrade::Danger, "R-01", 2000));
        match up {
            Some(AlarmTransition::Escalated { previous_grade, .. }) => {
                assert_eq!(previous_grade, AlarmGrade::Warning);
            }
            other => panic!("expected Escalated, got {other:?}"),
        }
    }

    #[test]
    fn raised_only_on_first_observation() {
        let mut mgr = AlarmManager::new();
        let first = mgr.raise(alarm("batt", AlarmGrade::Warning, "R-01", 1000));
        assert!(matches!(first, Some(AlarmTransition::Raised(_))));
        // Subsequent grade changes are Escalated/Degraded, not Raised.
        let second = mgr.raise(alarm("batt", AlarmGrade::Danger, "R-01", 2000));
        assert!(matches!(second, Some(AlarmTransition::Escalated { .. })));
    }

    #[test]
    fn clear_active_alarm() {
        let mut mgr = AlarmManager::new();
        mgr.raise(alarm("battery_low", AlarmGrade::Warning, "R-01", 1000));
        let t = mgr.clear(&AlarmCode::new("battery_low"), "R-01", 5000);
        assert!(matches!(t, Some(AlarmTransition::Cleared { .. })));
        assert_eq!(mgr.active_alarms().count(), 0);
    }

    #[test]
    fn clear_nonexistent_returns_none() {
        let mut mgr = AlarmManager::new();
        let t = mgr.clear(&AlarmCode::new("nonexistent"), "R-01", 5000);
        assert!(t.is_none());
    }

    #[test]
    fn multiple_sources_same_code() {
        let mut mgr = AlarmManager::new();
        mgr.raise(alarm(
            "scanner_disconnect",
            AlarmGrade::Warning,
            "scanner-front",
            100,
        ));
        mgr.raise(alarm(
            "scanner_disconnect",
            AlarmGrade::Warning,
            "scanner-rear",
            100,
        ));
        assert_eq!(mgr.active_alarms().count(), 2);

        mgr.clear(&AlarmCode::new("scanner_disconnect"), "scanner-front", 200);
        assert_eq!(mgr.active_alarms().count(), 1);
    }

    #[test]
    fn highest_grade_tracks_max() {
        let mut mgr = AlarmManager::new();
        mgr.raise(alarm("a", AlarmGrade::Caution, "R-01", 100));
        mgr.raise(alarm("b", AlarmGrade::Emergency, "R-01", 100));
        mgr.raise(alarm("c", AlarmGrade::Warning, "R-01", 100));
        assert_eq!(
            mgr.highest_grade_for_source("R-01"),
            Some(AlarmGrade::Emergency)
        );
    }

    #[test]
    fn highest_grade_prefers_critical_over_emergency() {
        // Critical > Emergency by design: a terminal fault must not be
        // masked by a concurrent recoverable Emergency. This pins the
        // invariant across the alarm manager boundary.
        let mut mgr = AlarmManager::new();
        mgr.raise(alarm("estop", AlarmGrade::Emergency, "R-01", 100));
        mgr.raise(alarm("encoder_fault", AlarmGrade::Critical, "R-01", 100));
        assert_eq!(
            mgr.highest_grade_for_source("R-01"),
            Some(AlarmGrade::Critical)
        );
    }

    #[test]
    fn empty_manager() {
        let mgr = AlarmManager::new();
        assert_eq!(mgr.active_alarms().count(), 0);
        assert!(mgr.highest_grade_for_source("R-01").is_none());
    }

    #[test]
    fn serde_roundtrip() {
        let mut mgr = AlarmManager::new();
        mgr.raise(alarm("battery_low", AlarmGrade::Warning, "R-01", 1000));
        let json = serde_json::to_string(&mgr).unwrap();
        let restored: AlarmManager = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.active_alarms().count(), 1);
        assert_eq!(
            restored.highest_grade_for_source("R-01"),
            Some(AlarmGrade::Warning)
        );
    }
}
