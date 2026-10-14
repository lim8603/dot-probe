//! Lift / fork attachment Port.

use std::ops::{BitAnd, BitOr};

use probe_device::{DeviceInfo, SensorHealth, SensorStatus};

use crate::attachment::AttachmentPort;
use crate::types::{AttachmentError, AttachmentState, AttachmentType, ControlMode};

/// Lift motion command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LiftMotion {
    /// Hold position (no motion).
    #[default]
    Stop,
    /// Raise toward the up limit.
    Up,
    /// Lower toward the down limit.
    Down,
}

/// Capability flags for a [`LiftPort`] driver.
///
/// | Flag | Meaning |
/// |------|---------|
/// | `HEIGHT_FEEDBACK` | Reports a continuous height value |
/// | `INTERMEDIATE_STOP` | Can stop at arbitrary heights (vs. end-stops only) |
/// | `LOAD_DETECTION` | Senses a payload on the fork |
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LiftCapability(u8);

impl LiftCapability {
    /// Continuous height feedback available.
    pub const HEIGHT_FEEDBACK: Self = Self(1 << 0);
    /// Can stop at intermediate heights, not just the end-stops.
    pub const INTERMEDIATE_STOP: Self = Self(1 << 1);
    /// Senses a payload on the fork.
    pub const LOAD_DETECTION: Self = Self(1 << 2);
    /// What [`LiftPort::set_target`] needs.
    pub const TARGETS: Self = Self(Self::HEIGHT_FEEDBACK.0 | Self::INTERMEDIATE_STOP.0);

    /// Empty capability set.
    #[must_use]
    pub const fn empty() -> Self {
        Self(0)
    }
    /// Full capability set.
    #[must_use]
    pub const fn all() -> Self {
        Self(Self::HEIGHT_FEEDBACK.0 | Self::INTERMEDIATE_STOP.0 | Self::LOAD_DETECTION.0)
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

impl BitOr for LiftCapability {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}
impl BitAnd for LiftCapability {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

/// Vertical lift / fork attachment.
///
/// Provides the up/down motion plus the **interlock signals**
/// ([`is_up_complete`](LiftPort::is_up_complete) /
/// [`is_down_complete`](LiftPort::is_down_complete)) that teleop / autonomy
/// safety checks consume before allowing the robot to drive.
pub trait LiftPort: AttachmentPort {
    /// Declared capabilities.
    fn capabilities(&self) -> LiftCapability;

    /// Commands a lift motion.
    ///
    /// # Errors
    /// Returns [`AttachmentError`] if the motion cannot be started (not ready,
    /// interlocked, hardware fault).
    fn set_motion(&mut self, motion: LiftMotion) -> Result<(), AttachmentError>;

    /// Moves the lift to `height_m` above its down end-stop and holds it there.
    ///
    /// Only a lift with [`TARGETS`](LiftCapability::TARGETS), both
    /// [`HEIGHT_FEEDBACK`](LiftCapability::HEIGHT_FEEDBACK) and
    /// [`INTERMEDIATE_STOP`](LiftCapability::INTERMEDIATE_STOP), can: one that
    /// stops at its end-stops alone, or cannot say where it is, never knows it
    /// arrived.
    ///
    /// # Errors
    /// [`AttachmentError::Unsupported`] for a lift that cannot, or as
    /// [`set_motion`](LiftPort::set_motion).
    fn set_target(&mut self, height_m: f64) -> Result<(), AttachmentError> {
        let _ = height_m;
        Err(AttachmentError::Unsupported)
    }

    /// `true` when the lift has reached the fully-raised position.
    fn is_up_complete(&self) -> bool;

    /// `true` when the lift has reached the fully-lowered position.
    fn is_down_complete(&self) -> bool;

    /// Current height in meters, when [`HEIGHT_FEEDBACK`](LiftCapability::HEIGHT_FEEDBACK)
    /// is supported; otherwise `None`.
    fn height(&self) -> Option<f64>;

    /// `true` when a payload is sensed on the fork. Always `false` without
    /// [`LOAD_DETECTION`](LiftCapability::LOAD_DETECTION).
    fn is_loaded(&self) -> bool {
        false
    }
}

/// Test stub for [`LiftPort`].
#[derive(Debug)]
pub struct StubLift {
    id: String,
    capabilities: LiftCapability,
    control_mode: ControlMode,
    state: AttachmentState,
    motion: LiftMotion,
    up_complete: bool,
    down_complete: bool,
    height: Option<f64>,
    target: Option<f64>,
}

impl StubLift {
    /// New stub at the down end-stop, idle.
    #[must_use]
    pub fn new(id: impl Into<String>, capabilities: LiftCapability) -> Self {
        Self {
            id: id.into(),
            capabilities,
            control_mode: ControlMode::Direct,
            state: AttachmentState::Idle,
            motion: LiftMotion::Stop,
            up_complete: false,
            down_complete: true,
            height: None,
            target: None,
        }
    }

    /// The last commanded target height in m (test helper).
    #[must_use]
    pub fn target(&self) -> Option<f64> {
        self.target
    }

    /// Sets the end-stop sensor flags (test helper).
    pub fn set_end_stops(&mut self, up_complete: bool, down_complete: bool) {
        self.up_complete = up_complete;
        self.down_complete = down_complete;
    }

    /// Overrides the reported state (test helper).
    pub fn set_state(&mut self, state: AttachmentState) {
        self.state = state;
    }

    /// The last commanded motion (test helper).
    #[must_use]
    pub fn motion(&self) -> LiftMotion {
        self.motion
    }
}

impl DeviceInfo for StubLift {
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

impl AttachmentPort for StubLift {
    fn attachment_type(&self) -> AttachmentType {
        AttachmentType::Lift
    }
    fn state(&self) -> AttachmentState {
        self.state
    }
    fn control_mode(&self) -> ControlMode {
        self.control_mode
    }
    fn cancel(&mut self) -> Result<(), AttachmentError> {
        self.motion = LiftMotion::Stop;
        self.state = AttachmentState::Idle;
        Ok(())
    }
}

impl LiftPort for StubLift {
    fn capabilities(&self) -> LiftCapability {
        self.capabilities
    }
    fn set_motion(&mut self, motion: LiftMotion) -> Result<(), AttachmentError> {
        self.motion = motion;
        self.state = match motion {
            LiftMotion::Stop => AttachmentState::Idle,
            LiftMotion::Up | LiftMotion::Down => AttachmentState::Working,
        };
        self.target = None;
        Ok(())
    }
    fn set_target(&mut self, height_m: f64) -> Result<(), AttachmentError> {
        if !self.capabilities.contains(LiftCapability::TARGETS) {
            return Err(AttachmentError::Unsupported);
        }
        self.target = Some(height_m);
        self.state = AttachmentState::Working;
        Ok(())
    }
    fn is_up_complete(&self) -> bool {
        self.up_complete
    }
    fn is_down_complete(&self) -> bool {
        self.down_complete
    }
    fn height(&self) -> Option<f64> {
        if self.capabilities.contains(LiftCapability::HEIGHT_FEEDBACK) {
            self.height
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capability_ops() {
        let caps = LiftCapability::HEIGHT_FEEDBACK | LiftCapability::INTERMEDIATE_STOP;
        assert!(caps.contains(LiftCapability::HEIGHT_FEEDBACK));
        assert_eq!(caps, LiftCapability::TARGETS);
        assert_eq!(caps | LiftCapability::LOAD_DETECTION, LiftCapability::all());
        assert!(!LiftCapability::empty().contains(LiftCapability::HEIGHT_FEEDBACK));
    }

    #[test]
    fn stub_motion_updates_state() {
        let mut lift = StubLift::new("lift-1", LiftCapability::empty());
        assert_eq!(lift.attachment_type(), AttachmentType::Lift);
        assert_eq!(lift.state(), AttachmentState::Idle);
        assert!(lift.is_down_complete());

        lift.set_motion(LiftMotion::Up).unwrap();
        assert_eq!(lift.motion(), LiftMotion::Up);
        assert_eq!(lift.state(), AttachmentState::Working);

        lift.cancel().unwrap();
        assert_eq!(lift.motion(), LiftMotion::Stop);
        assert_eq!(lift.state(), AttachmentState::Idle);
    }

    #[test]
    fn height_gated_by_capability() {
        let lift = StubLift::new("lift-1", LiftCapability::empty());
        assert_eq!(lift.height(), None);

        let mut lift2 = StubLift::new("lift-2", LiftCapability::HEIGHT_FEEDBACK);
        lift2.height = Some(0.5);
        assert_eq!(lift2.height(), Some(0.5));
    }

    #[test]
    fn a_target_needs_feedback_and_intermediate_stops() {
        let mut ends_only = StubLift::new("lift-1", LiftCapability::HEIGHT_FEEDBACK);
        assert_eq!(ends_only.set_target(0.3), Err(AttachmentError::Unsupported));
        assert_eq!(ends_only.target(), None);

        let mut lift = StubLift::new("lift-2", LiftCapability::all());
        lift.set_target(0.3).unwrap();
        assert_eq!(lift.target(), Some(0.3));
        assert_eq!(lift.state(), AttachmentState::Working);
        lift.set_motion(LiftMotion::Down).unwrap();
        assert_eq!(lift.target(), None, "a motion replaces the target");
    }

    #[test]
    fn end_stop_interlock_signals() {
        let mut lift = StubLift::new("lift-1", LiftCapability::empty());
        lift.set_end_stops(true, false);
        assert!(lift.is_up_complete());
        assert!(!lift.is_down_complete());
    }

    #[test]
    fn accessible_via_dyn_attachment_port() {
        let lift = StubLift::new("lift-1", LiftCapability::all());
        let port: &dyn AttachmentPort = &lift;
        assert_eq!(port.attachment_type(), AttachmentType::Lift);
        assert_eq!(port.control_mode(), ControlMode::Direct);
        assert_eq!(port.device_id(), "lift-1");
    }
}
