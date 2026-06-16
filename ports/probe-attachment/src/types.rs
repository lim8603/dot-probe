//! Common attachment types shared by all attachment Port traits.

use std::fmt;

/// The kind of attachment a Port represents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttachmentError {
    /// The attachment is not in a state that permits the command (e.g. not
    /// homed, not connected).
    NotReady,
    /// A previous action is still in progress.
    Busy,
    /// A target value is out of the attachment's range.
    OutOfRange,
    /// The attachment does not support this command (capability absent).
    Unsupported,
    /// A safety interlock blocked the command, with an operator message.
    Interlocked(String),
    /// Hardware / transport fault.
    Hardware(String),
}

impl fmt::Display for AttachmentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotReady => write!(f, "attachment not ready"),
            Self::Busy => write!(f, "attachment busy"),
            Self::OutOfRange => write!(f, "target out of range"),
            Self::Unsupported => write!(f, "command not supported"),
            Self::Interlocked(msg) => write!(f, "interlocked: {msg}"),
            Self::Hardware(msg) => write!(f, "hardware fault: {msg}"),
        }
    }
}

impl std::error::Error for AttachmentError {}
