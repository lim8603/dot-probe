use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Unique event identifier (UUID v4).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EventId(pub Uuid);

impl EventId {
    /// Generate a new random event ID.
    #[must_use]
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for EventId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for EventId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Simulation time in milliseconds.
///
/// Must be monotonically increasing within an `EventLog`.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct SimTime(pub u64);

impl SimTime {
    #[must_use]
    pub const fn from_ms(ms: u64) -> Self {
        Self(ms)
    }

    #[must_use]
    pub const fn as_ms(self) -> u64 {
        self.0
    }

    #[must_use]
    #[allow(clippy::cast_precision_loss)] // Lossless up to 2^53 ms (~104 days). Beyond that, sub-ms precision is lost.
    pub fn as_secs_f64(self) -> f64 {
        self.0 as f64 / 1000.0
    }
}

impl std::fmt::Display for SimTime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}ms", self.0)
    }
}

/// Common envelope attached to every recorded event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventEnvelope {
    pub event_id: EventId,
    pub sim_time: SimTime,
    /// Correlation ID for request-response tracing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub correlation_id: Option<String>,
    /// Current world pack SHA-256 hash.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub world_pack_hash: Option<String>,
    /// Originating service/module name.
    pub producer: String,
    /// ISO 8601 UTC wall-time (logging only, not used for ordering).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<String>,
}

impl EventEnvelope {
    /// Create a minimal envelope.
    #[must_use]
    pub fn new(sim_time: SimTime, producer: impl Into<String>) -> Self {
        Self {
            event_id: EventId::new(),
            sim_time,
            correlation_id: None,
            world_pack_hash: None,
            producer: producer.into(),
            timestamp: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sim_time_ordering() {
        let a = SimTime::from_ms(100);
        let b = SimTime::from_ms(200);
        assert!(a < b);
        assert!((a.as_secs_f64() - 0.1).abs() < f64::EPSILON);
    }

    #[test]
    fn event_id_unique() {
        let a = EventId::new();
        let b = EventId::new();
        assert_ne!(a, b);
    }

    #[test]
    fn envelope_serde_roundtrip() {
        let env = EventEnvelope::new(SimTime::from_ms(1000), "test");
        let json = serde_json::to_string(&env).unwrap();
        let parsed: EventEnvelope = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.sim_time, SimTime::from_ms(1000));
        assert_eq!(parsed.producer, "test");
    }
}
