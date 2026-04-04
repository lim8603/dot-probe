use thiserror::Error;

/// Errors produced by the clock system.
#[derive(Debug, Error)]
pub enum ClockError {
    #[error("clock is paused")]
    Paused,

    #[error("clock is already running")]
    AlreadyRunning,

    #[error("invalid rate: {0} (must be > 0)")]
    InvalidRate(f64),

    #[error("wall-time reference forbidden at determinism level 0")]
    WallTimeForbidden,
}
