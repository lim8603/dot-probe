use thiserror::Error;

/// Errors produced by the event system.
#[derive(Debug, Error)]
pub enum EventError {
    #[error("sim_time {new} is not monotonically increasing (last: {last})")]
    NonMonotonicTime { last: u64, new: u64 },

    #[error("event not found: {0}")]
    EventNotFound(String),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}
