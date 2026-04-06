//! Runtime process errors.

use thiserror::Error;

/// Errors produced by the runtime process infrastructure.
#[derive(Debug, Error)]
pub enum RuntimeError {
    #[error("thread '{name}' panicked: {message}")]
    ThreadPanic { name: String, message: String },

    #[error("thread '{name}' missed heartbeat (last seen {last_seen_ms} ms ago)")]
    HeartbeatTimeout { name: String, last_seen_ms: u64 },

    #[error("process already running")]
    AlreadyRunning,

    #[error("process not running")]
    NotRunning,

    #[error("shutdown timeout after {0} ms")]
    ShutdownTimeout(u64),

    #[error("channel closed: {0}")]
    ChannelClosed(String),

    #[error("robot error: {0}")]
    Robot(#[from] probe_robot::RobotError),
}
