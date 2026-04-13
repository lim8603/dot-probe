use crate::error::EventError;
use crate::event::ProbeEvent;
use crate::types::SimTime;

/// In-memory append-only event log.
///
/// Enforces monotonically increasing `sim_time`. File/DB persistence
/// is handled at the server level (TASK-028).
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

    /// Events within a sim time range (inclusive).
    #[must_use]
    pub fn events_in_range(&self, from: SimTime, to: SimTime) -> Vec<&ProbeEvent> {
        self.events
            .iter()
            .filter(|e| {
                let t = e.sim_time();
                t >= from && t <= to
            })
            .collect()
    }

    /// Events matching a specific type name (JSON `type` tag).
    #[must_use]
    pub fn events_by_type(&self, type_name: &str) -> Vec<&ProbeEvent> {
        self.events
            .iter()
            .filter(|e| event_type_name(e) == type_name)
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

/// Extract the discriminant name from a `ProbeEvent`.
fn event_type_name(event: &ProbeEvent) -> &'static str {
    match event {
        ProbeEvent::SimulationStarted { .. } => "SimulationStarted",
        ProbeEvent::SimulationStopped { .. } => "SimulationStopped",
        ProbeEvent::MissionStarted { .. } => "MissionStarted",
        ProbeEvent::MissionCompleted { .. } => "MissionCompleted",
        ProbeEvent::MissionFailed { .. } => "MissionFailed",
        ProbeEvent::TaskStarted { .. } => "TaskStarted",
        ProbeEvent::TaskCompleted { .. } => "TaskCompleted",
        ProbeEvent::TaskFailed { .. } => "TaskFailed",
        ProbeEvent::RobotStateUpdated { .. } => "RobotStateUpdated",
        ProbeEvent::InstructionDownloaded { .. } => "InstructionDownloaded",
        ProbeEvent::InstructionStepReported { .. } => "InstructionStepReported",
        ProbeEvent::ZoneEntryGranted { .. } => "ZoneEntryGranted",
        ProbeEvent::ZoneEntryDenied { .. } => "ZoneEntryDenied",
        ProbeEvent::EmergencyTriggered { .. } => "EmergencyTriggered",
        ProbeEvent::AlarmRaised { .. } => "AlarmRaised",
        ProbeEvent::AlarmCleared { .. } => "AlarmCleared",
        ProbeEvent::WorldStateChanged { .. } => "WorldStateChanged",
        ProbeEvent::OrderReceived { .. } => "OrderReceived",
        ProbeEvent::OrderCompleted { .. } => "OrderCompleted",
        ProbeEvent::OrderFailed { .. } => "OrderFailed",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::EventEnvelope;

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

        let range = log.events_in_range(SimTime::from_ms(150), SimTime::from_ms(250));
        assert_eq!(range.len(), 1);
        assert_eq!(range[0].sim_time().as_ms(), 200);
    }

    #[test]
    fn events_by_type() {
        let mut log = EventLog::new();
        log.append(make_event(100, "mission")).unwrap();
        log.append(make_event(200, "task")).unwrap();
        log.append(make_event(300, "mission")).unwrap();

        // Only 1 MissionStarted at t=100, the t=300 is also "mission" helper → MissionStarted.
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
        let range = log.events_in_range(SimTime::from_ms(300), SimTime::from_ms(400));
        assert!(range.is_empty());
    }

    #[test]
    fn events_in_range_boundary_inclusive() {
        let mut log = EventLog::new();
        log.append(make_event(100, "mission")).unwrap();
        log.append(make_event(200, "task")).unwrap();
        log.append(make_event(300, "world")).unwrap();
        // Boundary values should be included.
        let range = log.events_in_range(SimTime::from_ms(100), SimTime::from_ms(300));
        assert_eq!(range.len(), 3);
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
