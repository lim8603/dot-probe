//! Conveyor (load/unload) attachment Port.

use std::ops::{BitAnd, BitOr};

use probe_device::{DeviceInfo, SensorHealth, SensorStatus};

use crate::attachment::AttachmentPort;
use crate::types::{AttachmentError, AttachmentState, AttachmentType, ControlMode};

/// Conveyor motion command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConveyorMotion {
    /// Stopped.
    #[default]
    Stop,
    /// Run forward (load).
    Forward,
    /// Run in reverse (unload).
    Reverse,
}

/// Capability flags for a [`ConveyorPort`] driver.
///
/// | Flag | Meaning |
/// |------|---------|
/// | `LOAD_DETECTION` | Reports whether a load is present |
/// | `VARIABLE_SPEED` | Supports variable belt speed |
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ConveyorCapability(u8);

impl ConveyorCapability {
    /// Load-presence detection available.
    pub const LOAD_DETECTION: Self = Self(1 << 0);
    /// Variable belt speed supported.
    pub const VARIABLE_SPEED: Self = Self(1 << 1);

    /// Empty capability set.
    #[must_use]
    pub const fn empty() -> Self {
        Self(0)
    }
    /// Full capability set.
    #[must_use]
    pub const fn all() -> Self {
        Self(Self::LOAD_DETECTION.0 | Self::VARIABLE_SPEED.0)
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

impl BitOr for ConveyorCapability {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}
impl BitAnd for ConveyorCapability {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

/// Load/unload conveyor attachment.
pub trait ConveyorPort: AttachmentPort {
    /// Declared capabilities.
    fn capabilities(&self) -> ConveyorCapability;

    /// Commands a conveyor motion.
    ///
    /// # Errors
    /// Returns [`AttachmentError`] if the motion cannot be started.
    fn set_motion(&mut self, motion: ConveyorMotion) -> Result<(), AttachmentError>;

    /// `true` when a load is detected on the conveyor (the interlock signal
    /// for "is the carrier loaded"). Always `false` without
    /// [`LOAD_DETECTION`](ConveyorCapability::LOAD_DETECTION).
    fn is_loaded(&self) -> bool;
}

/// Test stub for [`ConveyorPort`].
#[derive(Debug)]
pub struct StubConveyor {
    id: String,
    capabilities: ConveyorCapability,
    state: AttachmentState,
    motion: ConveyorMotion,
    loaded: bool,
}

impl StubConveyor {
    /// New stopped, empty conveyor.
    #[must_use]
    pub fn new(id: impl Into<String>, capabilities: ConveyorCapability) -> Self {
        Self {
            id: id.into(),
            capabilities,
            state: AttachmentState::Idle,
            motion: ConveyorMotion::Stop,
            loaded: false,
        }
    }

    /// Sets the load-presence flag (test helper).
    pub fn set_loaded(&mut self, loaded: bool) {
        self.loaded = loaded;
    }

    /// The last commanded motion (test helper).
    #[must_use]
    pub fn motion(&self) -> ConveyorMotion {
        self.motion
    }
}

impl DeviceInfo for StubConveyor {
    fn device_id(&self) -> &str {
        &self.id
    }
    fn update_rate_hz(&self) -> f64 {
        50.0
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

impl AttachmentPort for StubConveyor {
    fn attachment_type(&self) -> AttachmentType {
        AttachmentType::Conveyor
    }
    fn state(&self) -> AttachmentState {
        self.state
    }
    fn control_mode(&self) -> ControlMode {
        ControlMode::Direct
    }
    fn cancel(&mut self) -> Result<(), AttachmentError> {
        self.motion = ConveyorMotion::Stop;
        self.state = AttachmentState::Idle;
        Ok(())
    }
}

impl ConveyorPort for StubConveyor {
    fn capabilities(&self) -> ConveyorCapability {
        self.capabilities
    }
    fn set_motion(&mut self, motion: ConveyorMotion) -> Result<(), AttachmentError> {
        self.motion = motion;
        self.state = match motion {
            ConveyorMotion::Stop => AttachmentState::Idle,
            ConveyorMotion::Forward | ConveyorMotion::Reverse => AttachmentState::Working,
        };
        Ok(())
    }
    fn is_loaded(&self) -> bool {
        self.capabilities
            .contains(ConveyorCapability::LOAD_DETECTION)
            && self.loaded
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motion_updates_state() {
        let mut c = StubConveyor::new("conv-1", ConveyorCapability::all());
        c.set_motion(ConveyorMotion::Forward).unwrap();
        assert_eq!(c.motion(), ConveyorMotion::Forward);
        assert_eq!(c.state(), AttachmentState::Working);
        c.cancel().unwrap();
        assert_eq!(c.state(), AttachmentState::Idle);
    }

    #[test]
    fn load_detection_gated_by_capability() {
        let mut without = StubConveyor::new("c", ConveyorCapability::empty());
        without.set_loaded(true);
        assert!(!without.is_loaded());

        let mut with = StubConveyor::new("c", ConveyorCapability::LOAD_DETECTION);
        with.set_loaded(true);
        assert!(with.is_loaded());
    }

    #[test]
    fn accessible_via_dyn() {
        let c = StubConveyor::new("conv-1", ConveyorCapability::all());
        let port: &dyn AttachmentPort = &c;
        assert_eq!(port.attachment_type(), AttachmentType::Conveyor);
    }
}
