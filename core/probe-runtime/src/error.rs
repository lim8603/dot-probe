//! Runtime process errors.

use thiserror::Error;

/// Errors produced by the runtime process infrastructure.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum RuntimeError {
    #[error("thread '{name}' panicked: {message}")]
    ThreadPanic { name: String, message: String },

    /// Not produced yet: the supervisor shuts the process down on a stall
    /// instead of returning this.
    #[error("thread '{name}' missed heartbeat (last seen {last_seen_ms} ms ago)")]
    HeartbeatTimeout { name: String, last_seen_ms: u64 },

    #[error("channel closed: {0}")]
    ChannelClosed(String),

    #[error("robot error: {0}")]
    Robot(#[from] probe_robot::RobotError),

    /// A device could not be wired to the safety thread.
    #[error("device feed: {0}")]
    DeviceFeed(String),
}
