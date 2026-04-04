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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_all_variants() {
        assert_eq!(ClockError::Paused.to_string(), "clock is paused");
        assert_eq!(ClockError::AlreadyRunning.to_string(), "clock is already running");
        assert_eq!(
            ClockError::InvalidRate(-1.0).to_string(),
            "invalid rate: -1 (must be > 0)"
        );
        assert_eq!(
            ClockError::WallTimeForbidden.to_string(),
            "wall-time reference forbidden at determinism level 0"
        );
    }
}
