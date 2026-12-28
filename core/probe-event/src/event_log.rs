use crate::error::EventError;
use crate::event::ProbeEvent;
use crate::types::SimTime;

/// In-memory append-only event log.
///
/// # Role in the three-tier pipeline (ADR-003)
///
/// This is an **in-memory buffer** used inside a single process. It is NOT
/// the SSOT for persisted events. Durability guarantees come from:
///
/// - **Tier 1 (SSOT)** — the append-only file with `fdatasync`, written by
///   the server. Callers MUST persist each event here before
///   acknowledging it to producers.
/// - **Tier 2 (fan-out)** — `Redis` Streams for real-time subscribers.
/// - **Tier 3 (analytics)** — `TimescaleDB` for batch queries.
///
/// `EventLog` exists to support:
/// - Tick-local buffering during a simulation step.
/// - Level 0 / Level 1 deterministic replay when `external_inputs` is
///   provided alongside the event stream (see ADR-003 §8 & §12).
/// - Range queries over a loaded event set (WASM analytics, CLI tools).
///
/// Dropping an `EventLog` discards the buffer. If the owning process is
/// also responsible for persistence (single-node setup), invoke the
/// appropriate writer before drop.
///
/// Enforces monotonically increasing `sim_time` on append.
#[derive(Debug, Default)]
pub struct EventLog {
    events: Vec<ProbeEvent>,
    last_sim_time: SimTime,
}

impl EventLog {
    /// Create an empty event log.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Append an event. `sim_time` must be >= the last recorded time.
    ///
    /// # Errors
    ///
    /// Returns `NonMonotonicTime` if the event's sim time is less than
    /// the last recorded sim time.
    pub fn append(&mut self, event: ProbeEvent) -> Result<(), EventError> {
        let t = event.sim_time();
        if t < self.last_sim_time {
            return Err(EventError::NonMonotonicTime {
                last: self.last_sim_time.as_ms(),
                new: t.as_ms(),
            });
        }
        self.last_sim_time = t;
        self.events.push(event);
        Ok(())
    }

    /// Number of recorded events.
    #[must_use]
    pub fn len(&self) -> usize {
        self.events.len()
    }

    /// Whether the log is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    /// Last recorded sim time.
    #[must_use]
    pub fn last_sim_time(&self) -> SimTime {
        self.last_sim_time
    }

    /// All events as a slice.
    #[must_use]
    pub fn events(&self) -> &[ProbeEvent] {
        &self.events
    }

    /// Take every recorded event, leaving the log empty. The time guard carries
    /// on from the last one, so later appends are still checked against it.
    pub fn take(&mut self) -> Vec<ProbeEvent> {
        std::mem::take(&mut self.events)
    }

    /// Events within a sim time range, inclusive on both boundaries.
    ///
    /// Returns all events `e` with `from <= e.sim_time() <= to`.
    /// Leverages monotonic ordering for an O(log n) binary search.
    ///
    /// # Errors
    ///
    /// Returns [`EventError::InvalidRange`] when `from > to`. WASM/API
    /// consumers forward client-supplied bounds here, so validating is
    /// required at the boundary — without this check the downstream slice
    /// indexing would panic.
    pub fn events_in_range(&self, from: SimTime, to: SimTime) -> Result<&[ProbeEvent], EventError> {
        if from > to {
            return Err(EventError::InvalidRange {
                from: from.as_ms(),
                to: to.as_ms(),
            });
        }
        let start = self.events.partition_point(|e| e.sim_time() < from);
        let end = self.events.partition_point(|e| e.sim_time() <= to);
        Ok(&self.events[start..end])
    }

    /// Events matching a specific type name (JSON `type` tag).
    #[must_use]
    pub fn events_by_type(&self, type_name: &str) -> Vec<&ProbeEvent> {
        self.events
            .iter()
            .filter(|e| e.type_name() == type_name)
            .collect()
    }

    /// Serialize the entire log to JSON.
    ///
    /// # Errors
    ///
    /// Returns `EventError::Json` on serialization failure.
    pub fn to_json(&self) -> Result<String, EventError> {
        Ok(serde_json::to_string(&self.events)?)
    }

    /// Deserialize events from JSON and rebuild the log.
    ///
    /// # Errors
    ///
    /// Returns `EventError::Json` on parse failure, or `NonMonotonicTime`
    /// if the data is not properly ordered.
    pub fn from_json(json: &str) -> Result<Self, EventError> {
        let events: Vec<ProbeEvent> = serde_json::from_str(json)?;
        let mut log = Self::new();
        for event in events {
            log.append(event)?;
        }
        Ok(log)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::EventEnvelope;

    #[test]
    fn taking_empties_the_log_and_keeps_the_time_guard() {
        let mut log = EventLog::new();
        log.append(make_event(100, "mission")).unwrap();
        log.append(make_event(200, "task")).unwrap();
        assert_eq!(log.take().len(), 2);
        assert!(log.is_empty());
        assert!(log.append(make_event(150, "task")).is_err());
        log.append(make_event(200, "task")).unwrap();
        assert_eq!(log.len(), 1);
    }

    fn make_event(time_ms: u64, type_: &str) -> ProbeEvent {
        let env = EventEnvelope::new(SimTime::from_ms(time_ms), "test");
        match type_ {
            "mission" => ProbeEvent::MissionStarted {
                envelope: env,
                mission_id: "M-001".into(),
            },
            "task" => ProbeEvent::TaskStarted {
                envelope: env,
                task_id: "T-001".into(),
                robot_id: "R-01".into(),
            },
            _ => ProbeEvent::WorldStateChanged {
                envelope: env,
                changes: serde_json::json!({}),
            },
        }
    }

    #[test]
    fn append_and_query() {
        let mut log = EventLog::new();
        log.append(make_event(100, "mission")).unwrap();
        log.append(make_event(200, "task")).unwrap();
        log.append(make_event(300, "world")).unwrap();

        assert_eq!(log.len(), 3);
        assert_eq!(log.last_sim_time(), SimTime::from_ms(300));
    }

    #[test]
    fn monotonic_time_enforced() {
        let mut log = EventLog::new();
        log.append(make_event(200, "mission")).unwrap();
        let result = log.append(make_event(100, "task"));
        assert!(result.is_err());
    }

    #[test]
    fn same_time_allowed() {
        let mut log = EventLog::new();
        log.append(make_event(100, "mission")).unwrap();
        // Same sim_time is OK (≥, not strictly >).
        log.append(make_event(100, "task")).unwrap();
        assert_eq!(log.len(), 2);
    }

    #[test]
    fn events_in_range() {
        let mut log = EventLog::new();
        log.append(make_event(100, "mission")).unwrap();
        log.append(make_event(200, "task")).unwrap();
        log.append(make_event(300, "world")).unwrap();

        let range = log
            .events_in_range(SimTime::from_ms(150), SimTime::from_ms(250))
            .unwrap();
        assert_eq!(range.len(), 1);
        assert_eq!(range[0].sim_time().as_ms(), 200);
    }

    #[test]
    fn events_by_type() {
        let mut log = EventLog::new();
        log.append(make_event(100, "mission")).unwrap();
        log.append(make_event(200, "task")).unwrap();
        log.append(make_event(300, "mission")).unwrap();

        // The helper maps "mission" to MissionStarted, so t=100 and t=300 both match.
        let missions = log.events_by_type("MissionStarted");
        assert_eq!(missions.len(), 2);
    }

    #[test]
    fn empty_log_properties() {
        let log = EventLog::new();
        assert!(log.is_empty());
        assert_eq!(log.len(), 0);
        assert_eq!(log.last_sim_time(), SimTime::from_ms(0));
        assert!(log.events().is_empty());
    }

    #[test]
    fn events_in_range_empty_result() {
        let mut log = EventLog::new();
        log.append(make_event(100, "mission")).unwrap();
        log.append(make_event(200, "task")).unwrap();
        let range = log
            .events_in_range(SimTime::from_ms(300), SimTime::from_ms(400))
            .unwrap();
        assert!(range.is_empty());
    }

    #[test]
    fn events_in_range_boundary_inclusive() {
        let mut log = EventLog::new();
        log.append(make_event(100, "mission")).unwrap();
        log.append(make_event(200, "task")).unwrap();
        log.append(make_event(300, "world")).unwrap();
        // Boundary values should be included.
        let range = log
            .events_in_range(SimTime::from_ms(100), SimTime::from_ms(300))
            .unwrap();
        assert_eq!(range.len(), 3);
    }

    #[test]
    fn events_in_range_exact_single_point() {
        // from == to == X must include events exactly at X.
        let mut log = EventLog::new();
        log.append(make_event(100, "mission")).unwrap();
        log.append(make_event(200, "task")).unwrap();
        log.append(make_event(300, "world")).unwrap();

        let range = log
            .events_in_range(SimTime::from_ms(200), SimTime::from_ms(200))
            .unwrap();
        assert_eq!(range.len(), 1);
        assert_eq!(range[0].sim_time().as_ms(), 200);

        // A point with no events returns empty, not an error.
        let empty = log
            .events_in_range(SimTime::from_ms(150), SimTime::from_ms(150))
            .unwrap();
        assert!(empty.is_empty());
    }

    #[test]
    fn events_in_range_duplicate_times_both_included() {
        let mut log = EventLog::new();
        log.append(make_event(100, "mission")).unwrap();
        log.append(make_event(100, "task")).unwrap(); // same sim_time allowed
        log.append(make_event(200, "world")).unwrap();

        let range = log
            .events_in_range(SimTime::from_ms(100), SimTime::from_ms(100))
            .unwrap();
        assert_eq!(range.len(), 2);
    }

    #[test]
    fn events_in_range_rejects_inverted_bounds() {
        // from > to must surface as InvalidRange, not panic.
        let mut log = EventLog::new();
        log.append(make_event(100, "mission")).unwrap();
        log.append(make_event(200, "task")).unwrap();
        let err = log
            .events_in_range(SimTime::from_ms(300), SimTime::from_ms(100))
            .expect_err("inverted range must fail");
        match err {
            EventError::InvalidRange { from, to } => {
                assert_eq!(from, 300);
                assert_eq!(to, 100);
            }
            other => panic!("expected InvalidRange, got {other:?}"),
        }
    }

    #[test]
    fn events_in_range_on_empty_log_is_ok() {
        let log = EventLog::new();
        let range = log
            .events_in_range(SimTime::from_ms(0), SimTime::from_ms(1000))
            .unwrap();
        assert!(range.is_empty());
    }

    #[test]
    fn from_json_non_monotonic_fails() {
        // Manually craft a JSON array with out-of-order sim times.
        let json = r#"[
            {"type":"MissionStarted","envelope":{"event_id":"00000000-0000-0000-0000-000000000001","sim_time":200,"producer":"t"},"mission_id":"M1"},
            {"type":"MissionStarted","envelope":{"event_id":"00000000-0000-0000-0000-000000000002","sim_time":100,"producer":"t"},"mission_id":"M2"}
        ]"#;
        let result = EventLog::from_json(json);
        assert!(result.is_err());
    }

    #[test]
    fn events_by_type_no_match() {
        let mut log = EventLog::new();
        log.append(make_event(100, "mission")).unwrap();
        let results = log.events_by_type("NonexistentType");
        assert!(results.is_empty());
    }

    #[test]
    fn json_roundtrip() {
        let mut log = EventLog::new();
        log.append(make_event(100, "mission")).unwrap();
        log.append(make_event(200, "task")).unwrap();

        let json = log.to_json().unwrap();
        let restored = EventLog::from_json(&json).unwrap();
        assert_eq!(restored.len(), 2);
        assert_eq!(restored.last_sim_time(), SimTime::from_ms(200));
    }
}
