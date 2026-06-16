//! Gripper / clamp attachment Port.

use std::ops::{BitAnd, BitOr};

use probe_device::{DeviceInfo, SensorHealth, SensorStatus};

use crate::attachment::AttachmentPort;
use crate::types::{AttachmentError, AttachmentState, AttachmentType, ControlMode};

/// Gripper motion command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GripMotion {
    /// Hold current position.
    #[default]
    Stop,
    /// Close / grip.
    Grip,
    /// Open / release.
    Release,
}

/// Capability flags for a [`GripperPort`] driver.
///
/// | Flag | Meaning |
/// |------|---------|
/// | `GRIP_DETECTION` | Reports grip/release confirmation |
/// | `FORCE_CONTROL` | Supports controlled grip force |
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GripperCapability(u8);

impl GripperCapability {
    /// Grip / release confirmation sensing available.
    pub const GRIP_DETECTION: Self = Self(1 << 0);
    /// Controlled grip force supported.
    pub const FORCE_CONTROL: Self = Self(1 << 1);

    /// Empty capability set.
    #[must_use]
    pub const fn empty() -> Self {
        Self(0)
    }
    /// Full capability set.
    #[must_use]
    pub const fn all() -> Self {
        Self(Self::GRIP_DETECTION.0 | Self::FORCE_CONTROL.0)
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

impl BitOr for GripperCapability {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}
impl BitAnd for GripperCapability {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

/// Gripper / clamp attachment.
///
/// Provides grip/release plus the **interlock signals**
/// ([`is_gripped`](GripperPort::is_gripped) /
/// [`is_released`](GripperPort::is_released)) consumed by safety checks (e.g.
/// "load must be gripped before driving").
pub trait GripperPort: AttachmentPort {
    /// Declared capabilities.
    fn capabilities(&self) -> GripperCapability;

    /// Commands a gripper motion.
    ///
    /// # Errors
    /// Returns [`AttachmentError`] if the motion cannot be started.
    fn set_motion(&mut self, motion: GripMotion) -> Result<(), AttachmentError>;

    /// `true` when the gripper has confirmed a closed grip. Always `false`
    /// without [`GRIP_DETECTION`](GripperCapability::GRIP_DETECTION).
    fn is_gripped(&self) -> bool;

    /// `true` when the gripper has confirmed fully released.
    fn is_released(&self) -> bool;
}

/// Test stub for [`GripperPort`].
#[derive(Debug)]
pub struct StubGripper {
    id: String,
    capabilities: GripperCapability,
    state: AttachmentState,
    motion: GripMotion,
    gripped: bool,
    released: bool,
}

impl StubGripper {
    /// New released, idle gripper.
    #[must_use]
    pub fn new(id: impl Into<String>, capabilities: GripperCapability) -> Self {
        Self {
            id: id.into(),
            capabilities,
            state: AttachmentState::Idle,
            motion: GripMotion::Stop,
            gripped: false,
            released: true,
        }
    }

    /// Sets the grip/release confirmation sensors (test helper).
    pub fn set_sensors(&mut self, gripped: bool, released: bool) {
        self.gripped = gripped;
        self.released = released;
    }

    /// The last commanded motion (test helper).
    #[must_use]
    pub fn motion(&self) -> GripMotion {
        self.motion
    }
}

impl DeviceInfo for StubGripper {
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

impl AttachmentPort for StubGripper {
    fn attachment_type(&self) -> AttachmentType {
        AttachmentType::Gripper
    }
    fn state(&self) -> AttachmentState {
        self.state
    }
    fn control_mode(&self) -> ControlMode {
        ControlMode::Direct
    }
    fn cancel(&mut self) -> Result<(), AttachmentError> {
        self.motion = GripMotion::Stop;
        // Stopping holds the current grip — Holding if gripped, else Idle.
        self.state = if self.gripped {
            AttachmentState::Holding
        } else {
            AttachmentState::Idle
        };
        Ok(())
    }
}

impl GripperPort for StubGripper {
    fn capabilities(&self) -> GripperCapability {
        self.capabilities
    }
    fn set_motion(&mut self, motion: GripMotion) -> Result<(), AttachmentError> {
        self.motion = motion;
        self.state = match motion {
            GripMotion::Stop if self.gripped => AttachmentState::Holding,
            GripMotion::Stop => AttachmentState::Idle,
            GripMotion::Grip | GripMotion::Release => AttachmentState::Working,
        };
        Ok(())
    }
    fn is_gripped(&self) -> bool {
        self.capabilities
            .contains(GripperCapability::GRIP_DETECTION)
            && self.gripped
    }
    fn is_released(&self) -> bool {
        self.capabilities
            .contains(GripperCapability::GRIP_DETECTION)
            && self.released
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grip_sets_working_then_holding_on_stop() {
        let mut g = StubGripper::new("grip-1", GripperCapability::GRIP_DETECTION);
        g.set_motion(GripMotion::Grip).unwrap();
        assert_eq!(g.state(), AttachmentState::Working);
        g.set_sensors(true, false);
        g.cancel().unwrap();
        assert_eq!(g.state(), AttachmentState::Holding);
        assert!(g.is_gripped());
        assert!(!g.is_released());
    }

    #[test]
    fn grip_detection_gated_by_capability() {
        let mut g = StubGripper::new("g", GripperCapability::empty());
        g.set_sensors(true, false);
        assert!(!g.is_gripped()); // no GRIP_DETECTION
    }

    #[test]
    fn accessible_via_dyn() {
        let g = StubGripper::new("grip-1", GripperCapability::all());
        let port: &dyn AttachmentPort = &g;
        assert_eq!(port.attachment_type(), AttachmentType::Gripper);
    }
}
