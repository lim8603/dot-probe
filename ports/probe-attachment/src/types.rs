//! Common attachment types shared by all attachment Port traits.

use std::fmt;
use thiserror::Error;

/// The kind of attachment a Port represents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum AttachmentType {
    /// Vertical lift / fork.
    Lift,
    /// Load/unload conveyor.
    Conveyor,
    /// Gripper / clamp.
    Gripper,
    /// Cooperative manipulator (cobot).
    Manipulator,
}

impl fmt::Display for AttachmentType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Self::Lift => "Lift",
            Self::Conveyor => "Conveyor",
            Self::Gripper => "Gripper",
            Self::Manipulator => "Manipulator",
        };
        f.write_str(s)
    }
}

/// Coarse lifecycle state of an attachment.
///
/// Fine-grained completion (e.g. "lift fully up") is exposed per-port via
/// dedicated query methods; this enum is the common summary the runtime and
/// fleet telemetry consume.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum AttachmentState {
    /// At rest, no action in progress.
    #[default]
    Idle,
    /// Executing a motion / action.
    Working,
    /// Actively holding a load against gravity / force (e.g. lift raised, grip
    /// closed). Distinct from `Idle` because releasing requires a command.
    Holding,
    /// Faulted — requires intervention / reset.
    Error,
}

impl fmt::Display for AttachmentState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Self::Idle => "Idle",
            Self::Working => "Working",
            Self::Holding => "Holding",
            Self::Error => "Error",
        };
        f.write_str(s)
    }
}

/// How the attachment is actuated (ADR-006 §1.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ControlMode {
    /// The robot software drives the actuator directly — needs a sub
    /// `ControlRuntime` (state machine + motion + safety). Set by TASK-085.
    Direct,
    /// A command is delegated to the attachment's own controller.
    Command,
}

impl fmt::Display for ControlMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Self::Direct => "Direct",
            Self::Command => "Command",
        };
        f.write_str(s)
    }
}

/// Error returned by an attachment command.
///
/// `#[non_exhaustive]`: ports are semver-stable API (ADR-019 §4) — new
/// failure modes must not be breaking (TASK-152 ② unified on `thiserror`;
/// the display strings are unchanged).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum AttachmentError {
    /// The attachment is not in a state that permits the command (e.g. not
    /// homed, not connected).
    #[error("attachment not ready")]
    NotReady,
    /// A previous action is still in progress.
    #[error("attachment busy")]
    Busy,
    /// A target value is out of the attachment's range.
    #[error("target out of range")]
    OutOfRange,
    /// The attachment does not support this command (capability absent).
    #[error("command not supported")]
    Unsupported,
    /// A safety interlock blocked the command, with an operator message.
    #[error("interlocked: {0}")]
    Interlocked(String),
    /// Hardware / transport fault.
    #[error("hardware fault: {0}")]
    Hardware(String),
}
