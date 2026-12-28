//! Manipulator (cobot) attachment Port.
//!
//! A cooperating manipulator is typically **Command-controlled**: the robot
//! delegates to the manipulator's own controller (UR / Doosan SDK) rather than
//! driving joints directly. This Port is the minimal command surface (run a
//! named program, query running state); joint-level control and cooperative
//! kinematics are not specified yet. Cobots that move with the base as one
//! kinematic body are out of scope here; they fold into the `KinematicsModel`
//! (ADR-006 §2.3).

use std::ops::{BitAnd, BitOr};

use probe_device::{DeviceInfo, SensorHealth, SensorStatus};

use crate::attachment::AttachmentPort;
use crate::types::{AttachmentError, AttachmentState, AttachmentType, ControlMode};

/// Capability flags for a [`ManipulatorPort`] driver.
///
/// | Flag | Meaning |
/// |------|---------|
/// | `PROGRAM_EXECUTION` | Can run named controller programs |
/// | `JOINT_FEEDBACK` | Reports joint positions (reserved; no method reads it yet) |
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ManipulatorCapability(u8);

impl ManipulatorCapability {
    /// Can run named controller programs.
    pub const PROGRAM_EXECUTION: Self = Self(1 << 0);
    /// Reports joint feedback (reserved; no method reads it yet).
    pub const JOINT_FEEDBACK: Self = Self(1 << 1);

    /// Empty capability set.
    #[must_use]
    pub const fn empty() -> Self {
        Self(0)
    }
    /// Full capability set.
    #[must_use]
    pub const fn all() -> Self {
        Self(Self::PROGRAM_EXECUTION.0 | Self::JOINT_FEEDBACK.0)
    }
    /// Returns `true` if `self` contains all flags in `other`.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }
    /// Raw bits.
    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }
}

impl BitOr for ManipulatorCapability {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}
impl BitAnd for ManipulatorCapability {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

/// Cooperative manipulator attachment (Command-controlled).
pub trait ManipulatorPort: AttachmentPort {
    /// Declared capabilities.
    fn capabilities(&self) -> ManipulatorCapability;

    /// Starts a named program on the manipulator's controller.
    ///
    /// # Errors
    /// Returns [`AttachmentError`] if the program cannot be started (busy,
    /// unsupported, hardware fault).
    fn run_program(&mut self, program: &str) -> Result<(), AttachmentError>;

    /// `true` while a program is executing.
    fn is_program_running(&self) -> bool;
}

/// Test stub for [`ManipulatorPort`].
#[derive(Debug)]
pub struct StubManipulator {
    id: String,
    capabilities: ManipulatorCapability,
    state: AttachmentState,
    running: Option<String>,
}

impl StubManipulator {
    /// New idle manipulator.
    #[must_use]
    pub fn new(id: impl Into<String>, capabilities: ManipulatorCapability) -> Self {
        Self {
            id: id.into(),
            capabilities,
            state: AttachmentState::Idle,
            running: None,
        }
    }

    /// The currently running program, if any (test helper).
    #[must_use]
    pub fn running_program(&self) -> Option<&str> {
        self.running.as_deref()
    }
}

impl DeviceInfo for StubManipulator {
    fn device_id(&self) -> &str {
        &self.id
    }
    fn update_rate_hz(&self) -> f64 {
        20.0
    }
    fn health(&self) -> SensorHealth {
        SensorHealth {
            status: if self.state == AttachmentState::Error {
                SensorStatus::Error
            } else {
                SensorStatus::Ok
            },
            last_update_ms: 0,
            error_count: 0,
        }
    }
}

impl AttachmentPort for StubManipulator {
    fn attachment_type(&self) -> AttachmentType {
        AttachmentType::Manipulator
    }
    fn state(&self) -> AttachmentState {
        self.state
    }
    fn control_mode(&self) -> ControlMode {
        ControlMode::Command
    }
    fn cancel(&mut self) -> Result<(), AttachmentError> {
        self.running = None;
        self.state = AttachmentState::Idle;
        Ok(())
    }
}

impl ManipulatorPort for StubManipulator {
    fn capabilities(&self) -> ManipulatorCapability {
        self.capabilities
    }
    fn run_program(&mut self, program: &str) -> Result<(), AttachmentError> {
        if !self
            .capabilities
            .contains(ManipulatorCapability::PROGRAM_EXECUTION)
        {
            return Err(AttachmentError::Unsupported);
        }
        if self.running.is_some() {
            return Err(AttachmentError::Busy);
        }
        self.running = Some(program.to_owned());
        self.state = AttachmentState::Working;
        Ok(())
    }
    fn is_program_running(&self) -> bool {
        self.running.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_program_requires_capability() {
        let mut m = StubManipulator::new("cobot-1", ManipulatorCapability::empty());
        assert_eq!(m.run_program("pick"), Err(AttachmentError::Unsupported));
    }

    #[test]
    fn run_then_busy_then_cancel() {
        let mut m = StubManipulator::new("cobot-1", ManipulatorCapability::PROGRAM_EXECUTION);
        m.run_program("pick").unwrap();
        assert!(m.is_program_running());
        assert_eq!(m.running_program(), Some("pick"));
        assert_eq!(m.state(), AttachmentState::Working);
        assert_eq!(m.run_program("place"), Err(AttachmentError::Busy));

        m.cancel().unwrap();
        assert!(!m.is_program_running());
        assert_eq!(m.state(), AttachmentState::Idle);
    }

    #[test]
    fn manipulator_is_command_controlled() {
        let m = StubManipulator::new("cobot-1", ManipulatorCapability::all());
        let port: &dyn AttachmentPort = &m;
        assert_eq!(port.control_mode(), ControlMode::Command);
        assert_eq!(port.attachment_type(), AttachmentType::Manipulator);
    }
}
