//! Common attachment Port contract.

use probe_device::DeviceInfo;

use crate::types::{AttachmentError, AttachmentState, AttachmentType, ControlMode};

/// Behaviour common to every attachment (conveyor, lift, gripper,
/// manipulator). Category-specific commands live on the sub-traits
/// ([`LiftPort`](crate::LiftPort), etc.); this is what infrastructure can use
/// through `&dyn AttachmentPort` without knowing the category.
///
/// Inherits [`DeviceInfo`] for identity / health, like the device Ports.
pub trait AttachmentPort: DeviceInfo {
    /// The attachment category.
    fn attachment_type(&self) -> AttachmentType;

    /// Coarse lifecycle state ([`AttachmentState`]).
    fn state(&self) -> AttachmentState;

    /// How this attachment is actuated ([`ControlMode`]).
    fn control_mode(&self) -> ControlMode;

    /// Stops any in-progress action and brings the attachment to a safe
    /// resting condition. Idempotent.
    ///
    /// # Errors
    /// Returns [`AttachmentError`] if the attachment cannot be brought to a
    /// safe state (hardware fault).
    fn cancel(&mut self) -> Result<(), AttachmentError>;
}
