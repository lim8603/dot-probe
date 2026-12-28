//! Error types for `probe-system`.

use thiserror::Error;

/// Top-level error returned by [`crate::SystemMonitorPort::snapshot`].
///
/// Per-field failures (e.g. one disk that cannot be read while CPU and memory
/// succeed) are represented as `None` inside [`crate::SystemSnapshot`], not as
/// `SystemError`. A `SystemError` means the whole snapshot could not be
/// produced.
#[derive(Debug, Error)]
pub enum SystemError {
    /// The backend could not be initialized (e.g. sysinfo failed to allocate
    /// its internal `System` handle).
    #[error("system monitor backend not initialized: {0}")]
    BackendInit(String),

    /// The backend refresh call itself failed before any field could be
    /// collected.
    #[error("system monitor refresh failed: {0}")]
    Refresh(String),
}
