//! `TeleopBinding` — per-model manual-input binding. See ADR-018.
//!
//! The mapping of a raw [`JoystickState`] onto vehicle drive + attachment
//! commands changes from model to model: it varies by
//! **kinematics type** (differential has no lateral axis; omni does;
//! ackermann steers) and by **mounted attachment** (a lift needs raise/lower
//! buttons, a conveyor needs run buttons). So the binding is *data*
//! ([`TeleopBinding`], deserialized from a `ModelConfig.toml` section), not
//! code — adding a robot model means a new toml, not a recompile.
//!
//! # Safety model — 2-mode mutually-exclusive hold-to-run
//!
//! Mirrors the field convention (ISO 3691-4 hold-to-run + ISO 12100 risk
//! reduction): two enabling buttons select mutually-exclusive modes.
//!
//! - **Drive** — `drive_enable` (default L1 / left bumper) held **and**
//!   `attachment_enable` **not** held. Sticks drive the robot; no attachment
//!   actions.
//! - **Attachment** — `attachment_enable` (default R1 / right bumper) held.
//!   Buttons drive attachments; the robot does not move.
//! - **Idle** — neither held ⇒ [`TeleopCommand::NEUTRAL`].
//!
//! Drive and attachment can never be active at once. A [`TeleopInterlock`]
//! can further veto drive or individual attachment actions (e.g. "lift not up
//! yet"): [`AttachmentInterlock`](crate::teleop_interlock::AttachmentInterlock)
//! binds the conditions to attachment state, and [`PermissiveInterlock`]
//! vetoes nothing.
//!
//! Converting the normalized drive into actual velocities (kinematics model +
//! max speeds) and arbitrating auto-vs-manual is the control integration that
//! consumes this — intentionally downstream.

use probe_device::{JoystickState, button};
use serde::{Deserialize, Serialize};

/// Vehicle kinematics class — selects which drive components are meaningful.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KinematicsKind {
    /// Differential / skid steer — longitudinal + yaw; **no lateral**.
    Differential,
    /// Omni / mecanum — longitudinal + lateral + yaw.
    Omni,
    /// Ackermann / car-like — longitudinal + steer (carried on yaw); no lateral.
    Ackermann,
}

impl KinematicsKind {
    /// Whether this kinematics can command a lateral (strafe) velocity.
    #[must_use]
    pub fn has_lateral(self) -> bool {
        matches!(self, Self::Omni)
    }
}

/// The active teleop mode resolved from the enabling buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TeleopMode {
    /// Neither enable held — no command.
    #[default]
    Idle,
    /// Drive-enable held (and attachment-enable not) — sticks move the robot.
    Drive,
    /// Attachment-enable held — buttons operate attachments; robot held.
    Attachment,
}

/// A raw axis of the gamepad that a drive component can be bound to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AxisSource {
    /// Left stick horizontal.
    LeftStickX,
    /// Left stick vertical.
    LeftStickY,
    /// Right stick horizontal.
    RightStickX,
    /// Right stick vertical.
    RightStickY,
    /// Left trigger (`[0, 1]`).
    LeftTrigger,
    /// Right trigger (`[0, 1]`).
    RightTrigger,
}

/// Binds one drive component to a raw axis, with scale and inversion.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AxisBinding {
    /// Which raw axis drives this component.
    pub source: AxisSource,
    /// Multiplier applied after reading the axis (e.g. `0.5` to halve).
    #[serde(default = "one")]
    pub scale: f64,
    /// Flip the sign (e.g. so stick-up is forward).
    #[serde(default)]
    pub invert: bool,
}

fn one() -> f64 {
    1.0
}

impl AxisBinding {
    /// A 1:1, non-inverted binding to `source`.
    #[must_use]
    pub fn direct(source: AxisSource) -> Self {
        Self {
            source,
            scale: 1.0,
            invert: false,
        }
    }

    /// A 1:1 binding to `source` with the sign inverted.
    #[must_use]
    pub fn inverted(source: AxisSource) -> Self {
        Self {
            source,
            scale: 1.0,
            invert: true,
        }
    }

    /// Samples the bound axis from `state`, applying invert and scale, and
    /// clamps the result to `[-1, 1]`.
    #[must_use]
    pub fn sample(&self, state: &JoystickState) -> f64 {
        let raw = match self.source {
            AxisSource::LeftStickX => state.left_stick.x,
            AxisSource::LeftStickY => state.left_stick.y,
            AxisSource::RightStickX => state.right_stick.x,
            AxisSource::RightStickY => state.right_stick.y,
            AxisSource::LeftTrigger => state.triggers.left,
            AxisSource::RightTrigger => state.triggers.right,
        };
        let sign = if self.invert { -1.0 } else { 1.0 };
        (raw * self.scale * sign).clamp(-1.0, 1.0)
    }
}

/// Drive-component bindings. `lateral` is honoured only when the kinematics
/// [`has_lateral`](KinematicsKind::has_lateral).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct DriveBinding {
    /// Forward / reverse.
    #[serde(default)]
    pub longitudinal: Option<AxisBinding>,
    /// Strafe (omni only).
    #[serde(default)]
    pub lateral: Option<AxisBinding>,
    /// Yaw rate (or steer angle for ackermann).
    #[serde(default)]
    pub yaw: Option<AxisBinding>,
    /// Speed scaling / lift rate.
    #[serde(default)]
    pub throttle: Option<AxisBinding>,
}

/// An attachment action a button can trigger while held.
///
/// The mounted attachment defines which actions are meaningful;
/// [`Custom`](AttachmentAction::Custom) carries a model-specific label.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttachmentAction {
    /// Raise a lift / fork.
    LiftUp,
    /// Lower a lift / fork.
    LiftDown,
    /// Move a lift / fork to a height and hold it there, in mm above its down
    /// end-stop.
    LiftTo { height_mm: i32 },
    /// Run a conveyor forward (load).
    ConveyorForward,
    /// Run a conveyor in reverse (unload).
    ConveyorReverse,
    /// Grip / clamp.
    Grip,
    /// Release a grip / clamp.
    Release,
    /// Model-defined action identified by label.
    Custom(String),
}

/// Maps a held button (standard index, see [`probe_device::button`]) to an
/// attachment action. Honoured only in [`TeleopMode::Attachment`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ButtonAction {
    /// Standard button index that triggers the action while held.
    pub button: u8,
    /// The action to emit.
    pub action: AttachmentAction,
}

fn default_drive_enable() -> u8 {
    button::LEFT_BUMPER
}

fn default_attachment_enable() -> u8 {
    button::RIGHT_BUMPER
}

/// A complete per-model manual-input binding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TeleopBinding {
    /// Vehicle kinematics class.
    pub kinematics: KinematicsKind,
    /// Button held to enable **drive** (default L1 / left bumper). Drive is
    /// active only when this is held **and** `attachment_enable` is not.
    #[serde(default = "default_drive_enable")]
    pub drive_enable: u8,
    /// Button held to enable **attachment** control (default R1 / right
    /// bumper). Takes priority over drive when both are held.
    #[serde(default = "default_attachment_enable")]
    pub attachment_enable: u8,
    /// Drive-component bindings.
    #[serde(default)]
    pub drive: DriveBinding,
    /// Button → attachment-action bindings.
    #[serde(default)]
    pub buttons: Vec<ButtonAction>,
}

impl TeleopBinding {
    /// A common differential preset: hold L1 + left-stick-up drives forward,
    /// right stick turns (inverted so stick-right = clockwise). No lateral.
    #[must_use]
    pub fn differential_default() -> Self {
        Self {
            kinematics: KinematicsKind::Differential,
            drive_enable: button::LEFT_BUMPER,
            attachment_enable: button::RIGHT_BUMPER,
            drive: DriveBinding {
                longitudinal: Some(AxisBinding::direct(AxisSource::LeftStickY)),
                lateral: None,
                yaw: Some(AxisBinding::inverted(AxisSource::RightStickX)),
                throttle: None,
            },
            buttons: Vec::new(),
        }
    }

    /// A common omni preset: left stick translates (x = lateral, y =
    /// longitudinal), right stick x rotates (inverted).
    #[must_use]
    pub fn omni_default() -> Self {
        Self {
            kinematics: KinematicsKind::Omni,
            drive_enable: button::LEFT_BUMPER,
            attachment_enable: button::RIGHT_BUMPER,
            drive: DriveBinding {
                longitudinal: Some(AxisBinding::direct(AxisSource::LeftStickY)),
                lateral: Some(AxisBinding::direct(AxisSource::LeftStickX)),
                yaw: Some(AxisBinding::inverted(AxisSource::RightStickX)),
                throttle: None,
            },
            buttons: Vec::new(),
        }
    }

    /// Resolves the active mode from the enabling buttons.
    ///
    /// Attachment takes priority: holding the attachment-enable disables
    /// drive even if the drive-enable is also held (matching `L1 && !R1`).
    #[must_use]
    pub fn mode(&self, state: &JoystickState) -> TeleopMode {
        if state.buttons.is_pressed(self.attachment_enable) {
            TeleopMode::Attachment
        } else if state.buttons.is_pressed(self.drive_enable) {
            TeleopMode::Drive
        } else {
            TeleopMode::Idle
        }
    }

    /// Maps a raw [`JoystickState`] onto a normalized [`TeleopCommand`] with a
    /// permissive interlock. See [`apply_with_interlock`](Self::apply_with_interlock).
    #[must_use]
    pub fn apply(&self, state: &JoystickState) -> TeleopCommand {
        self.apply_with_interlock(state, &PermissiveInterlock)
    }

    /// Maps a raw [`JoystickState`] onto a normalized [`TeleopCommand`],
    /// consulting `interlock` to veto drive or individual attachment actions.
    ///
    /// - [`Idle`](TeleopMode::Idle) → [`TeleopCommand::NEUTRAL`].
    /// - [`Drive`](TeleopMode::Drive) → sticks drive; `lateral` forced to
    ///   `0.0` for non-omni kinematics. If the interlock denies drive, the
    ///   drive is zeroed and the reason is reported in `blocked`.
    /// - [`Attachment`](TeleopMode::Attachment) → robot held (zero drive);
    ///   each held button emits its action unless the interlock denies it.
    #[must_use]
    pub fn apply_with_interlock(
        &self,
        state: &JoystickState,
        interlock: &dyn TeleopInterlock,
    ) -> TeleopCommand {
        match self.mode(state) {
            TeleopMode::Idle => TeleopCommand::NEUTRAL,
            TeleopMode::Drive => {
                if let Err(reason) = interlock.drive_permitted() {
                    return TeleopCommand {
                        drive: DriveCommand::ZERO,
                        actions: Vec::new(),
                        active: true,
                        mode: TeleopMode::Drive,
                        blocked: Some(reason),
                    };
                }
                let sample = |b: &Option<AxisBinding>| b.as_ref().map_or(0.0, |b| b.sample(state));
                let lateral = if self.kinematics.has_lateral() {
                    sample(&self.drive.lateral)
                } else {
                    0.0
                };
                TeleopCommand {
                    drive: DriveCommand {
                        longitudinal: sample(&self.drive.longitudinal),
                        lateral,
                        yaw: sample(&self.drive.yaw),
                        throttle: sample(&self.drive.throttle),
                    },
                    actions: Vec::new(),
                    active: true,
                    mode: TeleopMode::Drive,
                    blocked: None,
                }
            }
            TeleopMode::Attachment => {
                let mut actions = Vec::new();
                let mut blocked = None;
                for ba in &self.buttons {
                    if state.buttons.is_pressed(ba.button) {
                        match interlock.action_permitted(&ba.action) {
                            Ok(()) => actions.push(ba.action.clone()),
                            Err(reason) => {
                                if blocked.is_none() {
                                    blocked = Some(reason);
                                }
                            }
                        }
                    }
                }
                TeleopCommand {
                    drive: DriveCommand::ZERO,
                    actions,
                    active: true,
                    mode: TeleopMode::Attachment,
                    blocked,
                }
            }
        }
    }
}

/// Safety interlock consulted by [`TeleopBinding::apply_with_interlock`].
///
/// Concrete implementations bind to attachment / model state — e.g.
/// forbidding drive until a lift is fully up or a
/// gripper has gripped, matching field load-handling practice. `Err(reason)`
/// vetoes with an operator-facing message.
pub trait TeleopInterlock {
    /// Whether the robot is permitted to drive right now.
    ///
    /// # Errors
    /// `Err(reason)` blocks drive (drive is zeroed) and surfaces `reason`.
    fn drive_permitted(&self) -> Result<(), String>;

    /// Whether a specific attachment action is permitted right now.
    ///
    /// # Errors
    /// `Err(reason)` skips this action and surfaces `reason`.
    fn action_permitted(&self, action: &AttachmentAction) -> Result<(), String>;
}

/// Interlock that permits everything — for robots with no attachment state
/// to bind conditions to.
#[derive(Debug, Clone, Copy, Default)]
pub struct PermissiveInterlock;

impl TeleopInterlock for PermissiveInterlock {
    fn drive_permitted(&self) -> Result<(), String> {
        Ok(())
    }
    fn action_permitted(&self, _action: &AttachmentAction) -> Result<(), String> {
        Ok(())
    }
}

/// Normalized drive command, each component in `[-1, 1]`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DriveCommand {
    /// Forward / reverse, `+` forward.
    pub longitudinal: f64,
    /// Strafe, `+` left (always `0.0` for non-omni kinematics).
    pub lateral: f64,
    /// Yaw rate / steer, `+` counter-clockwise.
    pub yaw: f64,
    /// Throttle / speed scaling.
    pub throttle: f64,
}

impl DriveCommand {
    /// All components zero.
    pub const ZERO: Self = Self {
        longitudinal: 0.0,
        lateral: 0.0,
        yaw: 0.0,
        throttle: 0.0,
    };
}

/// The output of a [`TeleopBinding`]: the active mode, a drive command, any
/// triggered attachment actions, and an optional interlock-veto reason.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TeleopCommand {
    /// Normalized drive command (zero outside [`TeleopMode::Drive`]).
    pub drive: DriveCommand,
    /// Attachment actions triggered this cycle (only in attachment mode).
    pub actions: Vec<AttachmentAction>,
    /// `true` when an enabling button was held (drive or attachment).
    pub active: bool,
    /// The resolved mode.
    pub mode: TeleopMode,
    /// Operator-facing reason when the interlock vetoed drive / an action.
    pub blocked: Option<String>,
}

impl TeleopCommand {
    /// No command — idle, zero drive, no actions. The fail-safe value.
    pub const NEUTRAL: Self = Self {
        drive: DriveCommand::ZERO,
        actions: Vec::new(),
        active: false,
        mode: TeleopMode::Idle,
        blocked: None,
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_device::{JoyStick, JoystickState, button};

    /// State with the drive-enable (L1) held + sticks set.
    fn drive_held(left: JoyStick, right: JoyStick) -> JoystickState {
        JoystickState {
            left_stick: left,
            right_stick: right,
            buttons: probe_device::JoyButtons::empty().with(button::LEFT_BUMPER),
            deadman: true,
            ..JoystickState::NEUTRAL
        }
    }

    /// State with the attachment-enable (R1) held + given extra buttons.
    fn attach_held(extra: &[u8]) -> JoystickState {
        let mut buttons = probe_device::JoyButtons::empty().with(button::RIGHT_BUMPER);
        for &b in extra {
            buttons = buttons.with(b);
        }
        JoystickState {
            buttons,
            deadman: true,
            ..JoystickState::NEUTRAL
        }
    }

    #[test]
    fn no_enable_is_idle_neutral() {
        let binding = TeleopBinding::differential_default();
        let state = JoystickState {
            left_stick: JoyStick::sanitized(0.0, 1.0),
            ..JoystickState::NEUTRAL
        };
        let cmd = binding.apply(&state);
        assert_eq!(cmd.mode, TeleopMode::Idle);
        assert_eq!(cmd, TeleopCommand::NEUTRAL);
    }

    #[test]
    fn drive_requires_drive_enable_and_excludes_attachment() {
        let binding = TeleopBinding::differential_default();

        // L1 held, R1 not -> Drive.
        let s = drive_held(JoyStick::sanitized(0.0, 1.0), JoyStick::sanitized(1.0, 0.0));
        let cmd = binding.apply(&s);
        assert_eq!(cmd.mode, TeleopMode::Drive);
        assert!((cmd.drive.longitudinal - 1.0).abs() < 1e-9);
        // yaw inverted: right_stick.x = 1.0 -> yaw = -1.0
        assert!((cmd.drive.yaw + 1.0).abs() < 1e-9);

        // Both L1 and R1 held -> Attachment (drive disabled), zero drive.
        let mut both = s;
        both.buttons = both.buttons.with(button::RIGHT_BUMPER);
        let cmd2 = binding.apply(&both);
        assert_eq!(cmd2.mode, TeleopMode::Attachment);
        assert_eq!(cmd2.drive, DriveCommand::ZERO);
    }

    #[test]
    fn differential_ignores_lateral_omni_honours_it() {
        let diff = TeleopBinding::differential_default();
        let s = drive_held(JoyStick::sanitized(0.4, 1.0), JoyStick::CENTER);
        assert!(diff.apply(&s).drive.lateral.abs() < 1e-12);

        let omni = TeleopBinding::omni_default();
        let cmd = omni.apply(&s);
        assert!((cmd.drive.lateral - 0.4).abs() < 1e-9);
    }

    #[test]
    fn attachment_actions_only_in_attachment_mode() {
        let binding = TeleopBinding {
            buttons: vec![
                ButtonAction {
                    button: button::NORTH,
                    action: AttachmentAction::LiftUp,
                },
                ButtonAction {
                    button: button::SOUTH,
                    action: AttachmentAction::LiftDown,
                },
            ],
            ..TeleopBinding::differential_default()
        };

        // In drive mode, pressing the lift button does NOT trigger it.
        let mut s = drive_held(JoyStick::CENTER, JoyStick::CENTER);
        s.buttons = s.buttons.with(button::NORTH);
        assert!(binding.apply(&s).actions.is_empty());

        // R1 + North -> LiftUp, robot held.
        let a = attach_held(&[button::NORTH]);
        let cmd = binding.apply(&a);
        assert_eq!(cmd.mode, TeleopMode::Attachment);
        assert_eq!(cmd.actions, vec![AttachmentAction::LiftUp]);
        assert_eq!(cmd.drive, DriveCommand::ZERO);
    }

    /// Interlock that blocks drive and the `LiftUp` action.
    struct BlockingInterlock;
    impl TeleopInterlock for BlockingInterlock {
        fn drive_permitted(&self) -> Result<(), String> {
            Err("lift not up".into())
        }
        fn action_permitted(&self, action: &AttachmentAction) -> Result<(), String> {
            if *action == AttachmentAction::LiftUp {
                Err("gripper gripped".into())
            } else {
                Ok(())
            }
        }
    }

    #[test]
    fn interlock_vetoes_drive_with_reason() {
        let binding = TeleopBinding::differential_default();
        let s = drive_held(JoyStick::sanitized(0.0, 1.0), JoyStick::CENTER);
        let cmd = binding.apply_with_interlock(&s, &BlockingInterlock);
        assert_eq!(cmd.mode, TeleopMode::Drive);
        assert_eq!(cmd.drive, DriveCommand::ZERO); // blocked
        assert_eq!(cmd.blocked.as_deref(), Some("lift not up"));
    }

    #[test]
    fn interlock_skips_denied_action_keeps_allowed() {
        let binding = TeleopBinding {
            buttons: vec![
                ButtonAction {
                    button: button::NORTH,
                    action: AttachmentAction::LiftUp,
                },
                ButtonAction {
                    button: button::WEST,
                    action: AttachmentAction::Grip,
                },
            ],
            ..TeleopBinding::differential_default()
        };
        let a = attach_held(&[button::NORTH, button::WEST]);
        let cmd = binding.apply_with_interlock(&a, &BlockingInterlock);
        // LiftUp denied, Grip allowed.
        assert_eq!(cmd.actions, vec![AttachmentAction::Grip]);
        assert_eq!(cmd.blocked.as_deref(), Some("gripper gripped"));
    }

    #[test]
    fn deserializes_from_toml_with_enable_buttons() {
        let toml = r#"
            kinematics = "omni"
            drive_enable = 4
            attachment_enable = 5

            [drive.longitudinal]
            source = "left_stick_y"

            [drive.lateral]
            source = "left_stick_x"
            scale = 0.8

            [[buttons]]
            button = 3
            action = "lift_up"
        "#;
        let binding: TeleopBinding = toml::from_str(toml).expect("parse");
        assert_eq!(binding.kinematics, KinematicsKind::Omni);
        assert_eq!(binding.drive_enable, button::LEFT_BUMPER);
        assert_eq!(binding.attachment_enable, button::RIGHT_BUMPER);
        assert!((binding.drive.lateral.unwrap().scale - 0.8).abs() < 1e-9);
        assert_eq!(binding.buttons[0].action, AttachmentAction::LiftUp);
    }

    #[test]
    fn toml_defaults_enable_buttons_when_omitted() {
        let toml = r#"kinematics = "differential""#;
        let binding: TeleopBinding = toml::from_str(toml).expect("parse");
        assert_eq!(binding.drive_enable, button::LEFT_BUMPER);
        assert_eq!(binding.attachment_enable, button::RIGHT_BUMPER);
    }
}
