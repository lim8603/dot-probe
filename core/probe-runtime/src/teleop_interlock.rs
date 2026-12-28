//! `AttachmentInterlock` — concrete [`TeleopInterlock`] over attachment state.
//!
//! Encodes the field / ISO safety interlock rules as a [`TeleopInterlock`]
//! driven by an [`AttachmentSnapshot`]. The snapshot is built from the
//! attachment ports' queries (`probe_attachment::{LiftPort, GripperPort,
//! ConveyorPort}` — `is_up_complete` / `is_gripped` / `is_loaded`), so the
//! rules do not depend on which attachment types are mounted. See ADR-018.

use crate::teleop::{AttachmentAction, TeleopInterlock};

/// Snapshot of the attachment safety state relevant to teleop interlocks.
///
/// Built per tick from attachment port queries.
// RATIONALE: each bool is an independent safety sensor signal (port-load /
// carrier-load / lift-up / lift-down / grip) read from a distinct attachment Port
// query — this is a flat sensor snapshot DTO, not state that should be an enum.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AttachmentSnapshot {
    /// The carrier is at a transfer port with a load settled on it — the
    /// condition under which the load must be secured before driving.
    pub at_port_with_load: bool,
    /// Whether the robot's own load sensor reads a payload on the carrier; `None`
    /// where it cannot tell, its data not fresh, or the attachment has none.
    pub loaded: Option<bool>,
    /// The lift has reached the fully-raised position.
    pub lift_up_complete: bool,
    /// The lift has reached the fully-lowered position.
    pub lift_down_complete: bool,
    /// The gripper has confirmed a closed grip on the load.
    pub gripped: bool,
    /// The lift's height above its down end-stop in mm, when it reports one.
    pub lift_height_mm: Option<i32>,
}

/// [`TeleopInterlock`] enforcing the load-handling safety rules.
///
/// Rules (field load-handling practice):
/// - **Drive**: when at a port with a settled load, the lift must be fully up
///   and the gripper gripped before the robot may move.
/// - **Lift action**: lift up/down is blocked while the gripper is gripped
///   (release first) — prevents tearing a held load.
#[derive(Debug, Clone, Copy, Default)]
pub struct AttachmentInterlock {
    snapshot: AttachmentSnapshot,
}

impl AttachmentInterlock {
    /// Builds an interlock over the given snapshot.
    #[must_use]
    pub fn new(snapshot: AttachmentSnapshot) -> Self {
        Self { snapshot }
    }
}

impl TeleopInterlock for AttachmentInterlock {
    fn drive_permitted(&self) -> Result<(), String> {
        if self.snapshot.at_port_with_load {
            if !self.snapshot.lift_up_complete {
                return Err("Lift Up not complete — raise the lift before moving".into());
            }
            if !self.snapshot.gripped {
                return Err("Gripper not gripped — grip the load before moving".into());
            }
        }
        Ok(())
    }

    fn action_permitted(&self, action: &AttachmentAction) -> Result<(), String> {
        match action {
            AttachmentAction::LiftUp
            | AttachmentAction::LiftDown
            | AttachmentAction::LiftTo { .. }
                if self.snapshot.gripped =>
            {
                Err("Gripper gripped — release before lift control".into())
            }
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::teleop::{AttachmentAction, TeleopBinding};
    use probe_device::{JoyStick, JoystickState, button};

    fn drive_state() -> JoystickState {
        JoystickState {
            left_stick: JoyStick::sanitized(0.0, 1.0),
            buttons: probe_device::JoyButtons::empty().with(button::LEFT_BUMPER),
            deadman: true,
            ..JoystickState::NEUTRAL
        }
    }

    #[test]
    fn drive_free_when_not_at_port() {
        let il = AttachmentInterlock::new(AttachmentSnapshot::default());
        assert!(il.drive_permitted().is_ok());
    }

    #[test]
    fn drive_blocked_until_lift_up_then_grip() {
        // At port with load, nothing secured -> blocked on lift.
        let mut snap = AttachmentSnapshot {
            at_port_with_load: true,
            ..AttachmentSnapshot::default()
        };
        let il = AttachmentInterlock::new(snap);
        assert!(
            il.drive_permitted()
                .unwrap_err()
                .contains("Lift Up not complete")
        );

        // Lift up but not gripped -> blocked on grip.
        snap.lift_up_complete = true;
        let il = AttachmentInterlock::new(snap);
        assert!(il.drive_permitted().unwrap_err().contains("not gripped"));

        // Lift up + gripped -> permitted.
        snap.gripped = true;
        let il = AttachmentInterlock::new(snap);
        assert!(il.drive_permitted().is_ok());
    }

    #[test]
    fn lift_action_blocked_while_gripped() {
        let il = AttachmentInterlock::new(AttachmentSnapshot {
            gripped: true,
            ..AttachmentSnapshot::default()
        });
        assert!(il.action_permitted(&AttachmentAction::LiftUp).is_err());
        assert!(il.action_permitted(&AttachmentAction::LiftDown).is_err());
        assert!(
            il.action_permitted(&AttachmentAction::LiftTo { height_mm: 300 })
                .is_err()
        );
        // Non-lift actions are fine.
        assert!(il.action_permitted(&AttachmentAction::Release).is_ok());
    }

    #[test]
    fn integrates_with_teleop_binding_drive_veto() {
        // A drive command at a port with an unsecured load is zeroed with a
        // reason, end to end through TeleopBinding.
        let binding = TeleopBinding::differential_default();
        let il = AttachmentInterlock::new(AttachmentSnapshot {
            at_port_with_load: true,
            ..AttachmentSnapshot::default()
        });
        let cmd = binding.apply_with_interlock(&drive_state(), &il);
        assert_eq!(cmd.drive, crate::teleop::DriveCommand::ZERO);
        assert!(cmd.blocked.is_some());
    }
}
