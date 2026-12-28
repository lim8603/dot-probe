use thiserror::Error;

/// Errors produced by the event system.
#[derive(Debug, Error)]
pub enum EventError {
    #[error("sim_time {new} is not monotonically increasing (last: {last})")]
    NonMonotonicTime { last: u64, new: u64 },

    #[error("event not found: {0}")]
    EventNotFound(String),

    #[error("invalid time range: from ({from}) > to ({to})")]
    InvalidRange { from: u64, to: u64 },

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_all_variants() {
        let err = EventError::NonMonotonicTime {
            last: 200,
            new: 100,
        };
        assert_eq!(
            err.to_string(),
            "sim_time 100 is not monotonically increasing (last: 200)"
        );

        let err = EventError::EventNotFound("E-001".into());
        assert_eq!(err.to_string(), "event not found: E-001");
    }

    #[test]
    fn from_serde_json_error() {
        let json_err = serde_json::from_str::<serde_json::Value>("BAD").unwrap_err();
        let event_err = EventError::from(json_err);
        assert!(matches!(event_err, EventError::Json(_)));
    }
}
