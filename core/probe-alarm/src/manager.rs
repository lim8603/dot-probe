//! Stateful alarm manager — tracks active alarms, handles timeouts,
//! and reports raise/clear transitions.

use std::collections::HashMap;

use probe_robot::AlarmGrade;
use serde::{Deserialize, Serialize};

use crate::alarm::{Alarm, AlarmCode};

/// Event emitted by [`AlarmManager`] when an alarm state changes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AlarmTransition {
    /// A new alarm was raised (or an existing alarm escalated).
    Raised(Alarm),
    /// An alarm was cleared (by source or by timeout).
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

    /// Raise or refresh an alarm.
    ///
    /// Returns `Some(AlarmTransition::Raised)` if the alarm is new or
    /// the grade changed.  Returns `None` if the alarm is unchanged
    /// (refresh only updates the timestamp internally).
    pub fn raise(&mut self, alarm: Alarm) -> Option<AlarmTransition> {
        let key = Self::key(&alarm.code, &alarm.source);

        if let Some(existing) = self.active.get(&key)
            && existing.grade == alarm.grade
        {
            // Same grade → refresh timestamp only, no transition.
            self.active.insert(key, alarm);
            return None;
        }

        let transition = AlarmTransition::Raised(alarm.clone());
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
        let key = Self::key(code, source);
        self.active.remove(&key).map(|_| AlarmTransition::Cleared {
            code: code.clone(),
            source: source.to_owned(),
            cleared_at_ms,
        })
    }

    /// Expire alarms whose timeout has elapsed.
    ///
    /// Returns all cleared transitions.
    pub fn expire(&mut self, now_ms: u64) -> Vec<AlarmTransition> {
        let expired: Vec<_> = self
            .active
            .values()
            .filter(|alarm| alarm.is_expired(now_ms))
            .map(|alarm| (alarm.code.clone(), alarm.source.clone()))
            .collect();

        expired
            .into_iter()
            .filter_map(|(code, source)| self.clear(&code, &source, now_ms))
            .collect()
    }

    /// Highest active alarm grade, or `None` if no alarms are active.
    #[must_use]
    pub fn highest_grade(&self) -> Option<AlarmGrade> {
        self.active.values().map(|a| a.grade).max()
    }

    /// Number of active alarms.
    #[must_use]
    pub fn active_count(&self) -> usize {
        self.active.len()
    }

    /// Whether any alarm of the given grade or higher is active.
    #[must_use]
    pub fn has_grade_or_higher(&self, min_grade: AlarmGrade) -> bool {
        self.active.values().any(|a| a.grade >= min_grade)
    }

    /// Iterate over active alarms.
    pub fn active_alarms(&self) -> impl Iterator<Item = &Alarm> {
        self.active.values()
    }

    /// Clear all active alarms.
    pub fn clear_all(&mut self, cleared_at_ms: u64) -> Vec<AlarmTransition> {
        let pairs: Vec<_> = self
            .active
            .values()
            .map(|a| (a.code.clone(), a.source.clone()))
            .collect();
        pairs
            .into_iter()
            .filter_map(|(code, source)| self.clear(&code, &source, cleared_at_ms))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alarm(code: &str, grade: AlarmGrade, source: &str, at: u64) -> Alarm {
        Alarm::new(code, grade, format!("{code} alarm"), source, at)
    }

    #[test]
    fn raise_new_alarm() {
        let mut mgr = AlarmManager::new();
        let a = alarm("battery_low", AlarmGrade::Warning, "R-01", 1000);
        let t = mgr.raise(a.clone());
        assert!(matches!(t, Some(AlarmTransition::Raised(_))));
        assert_eq!(mgr.active_count(), 1);
        assert_eq!(mgr.highest_grade(), Some(AlarmGrade::Warning));
    }

    #[test]
    fn refresh_same_grade_no_transition() {
        let mut mgr = AlarmManager::new();
        mgr.raise(alarm("battery_low", AlarmGrade::Warning, "R-01", 1000));
        let t = mgr.raise(alarm("battery_low", AlarmGrade::Warning, "R-01", 2000));
        assert!(t.is_none()); // same grade → no transition
        assert_eq!(mgr.active_count(), 1);
    }

    #[test]
    fn escalation_emits_transition() {
        let mut mgr = AlarmManager::new();
        mgr.raise(alarm("battery_low", AlarmGrade::Warning, "R-01", 1000));
        let t = mgr.raise(alarm("battery_low", AlarmGrade::Danger, "R-01", 2000));
        assert!(matches!(t, Some(AlarmTransition::Raised(_))));
        assert_eq!(mgr.highest_grade(), Some(AlarmGrade::Danger));
    }

    #[test]
    fn clear_active_alarm() {
        let mut mgr = AlarmManager::new();
        mgr.raise(alarm("battery_low", AlarmGrade::Warning, "R-01", 1000));
        let t = mgr.clear(&AlarmCode::new("battery_low"), "R-01", 5000);
        assert!(matches!(t, Some(AlarmTransition::Cleared { .. })));
        assert_eq!(mgr.active_count(), 0);
    }

    #[test]
    fn clear_nonexistent_returns_none() {
        let mut mgr = AlarmManager::new();
        let t = mgr.clear(&AlarmCode::new("nonexistent"), "R-01", 5000);
        assert!(t.is_none());
    }

    #[test]
    fn timeout_expiry() {
        let mut mgr = AlarmManager::new();
        let a = alarm("sensor_stale", AlarmGrade::Caution, "R-01", 1000)
            .with_timeout(3000);
        mgr.raise(a);

        let expired = mgr.expire(3999);
        assert!(expired.is_empty()); // not yet

        let expired = mgr.expire(4000); // 1000 + 3000
        assert_eq!(expired.len(), 1);
        assert_eq!(mgr.active_count(), 0);
    }

    #[test]
    fn multiple_sources_same_code() {
        let mut mgr = AlarmManager::new();
        mgr.raise(alarm("scanner_disconnect", AlarmGrade::Warning, "scanner-front", 100));
        mgr.raise(alarm("scanner_disconnect", AlarmGrade::Warning, "scanner-rear", 100));
        assert_eq!(mgr.active_count(), 2);

        mgr.clear(&AlarmCode::new("scanner_disconnect"), "scanner-front", 200);
        assert_eq!(mgr.active_count(), 1);
    }

    #[test]
    fn highest_grade_tracks_max() {
        let mut mgr = AlarmManager::new();
        mgr.raise(alarm("a", AlarmGrade::Caution, "R-01", 100));
        mgr.raise(alarm("b", AlarmGrade::Emergency, "R-01", 100));
        mgr.raise(alarm("c", AlarmGrade::Warning, "R-01", 100));
        assert_eq!(mgr.highest_grade(), Some(AlarmGrade::Emergency));
    }

    #[test]
    fn has_grade_or_higher() {
        let mut mgr = AlarmManager::new();
        mgr.raise(alarm("a", AlarmGrade::Warning, "R-01", 100));
        assert!(mgr.has_grade_or_higher(AlarmGrade::Caution));
        assert!(mgr.has_grade_or_higher(AlarmGrade::Warning));
        assert!(!mgr.has_grade_or_higher(AlarmGrade::Danger));
    }

    #[test]
    fn clear_all() {
        let mut mgr = AlarmManager::new();
        mgr.raise(alarm("a", AlarmGrade::Caution, "R-01", 100));
        mgr.raise(alarm("b", AlarmGrade::Warning, "R-02", 100));
        let cleared = mgr.clear_all(500);
        assert_eq!(cleared.len(), 2);
        assert_eq!(mgr.active_count(), 0);
    }

    #[test]
    fn empty_manager() {
        let mgr = AlarmManager::new();
        assert_eq!(mgr.active_count(), 0);
        assert!(mgr.highest_grade().is_none());
        assert!(!mgr.has_grade_or_higher(AlarmGrade::Caution));
    }

    #[test]
    fn serde_roundtrip() {
        let mut mgr = AlarmManager::new();
        mgr.raise(alarm("battery_low", AlarmGrade::Warning, "R-01", 1000));
        let json = serde_json::to_string(&mgr).unwrap();
        let restored: AlarmManager = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.active_count(), 1);
        assert_eq!(restored.highest_grade(), Some(AlarmGrade::Warning));
    }
}
