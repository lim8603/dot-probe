//! `TeleopBinding` — per-model manual-input binding (ADR-018 ③).
//!
//! This is the layer that "changed every time" in the field: the mapping of a
//! raw [`JoystickState`] onto vehicle drive + attachment commands varies by
//! **kinematics type** (differential has no lateral axis; omni does;
//! ackermann steers) and by **mounted attachment** (a lift needs raise/lower
//! buttons, a conveyor needs run buttons). So the binding is *data*
//! ([`TeleopBinding`], deserialized from a `ModelConfig.toml` section), not
//! code — adding a robot model means a new toml, not a recompile.
//!
//! The raw [`JoystickPort`](probe_device::JoystickPort) (ADR-018 ①) and the
//! gilrs gamepad driver (ADR-018 ②) stay universal; only this layer is
//! per-model.
//!
//! # Scope
//!
//! This module turns a [`JoystickState`] into a normalized [`TeleopCommand`]
//! (drive components in `[-1, 1]` + triggered attachment actions). Converting
//! the normalized drive into actual velocities (via the kinematics model and
//! configured max speeds) and arbitrating auto-vs-manual is the control
//! integration that consumes this — intentionally downstream.

use probe_device::JoystickState;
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
    /// Run a conveyor forward (load).
    ConveyorForward,
    /// Run a conveyor in reverse (unload).
    ConveyorReverse,
    /// Model-defined action identified by label.
    Custom(String),
}

/// Maps a held button (standard index, see [`probe_device::button`]) to an
/// attachment action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ButtonAction {
    /// Standard button index that triggers the action while held.
    pub button: u8,
    /// The action to emit.
    pub action: AttachmentAction,
}

/// A complete per-model manual-input binding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TeleopBinding {
    /// Vehicle kinematics class.
    pub kinematics: KinematicsKind,
    /// Drive-component bindings.
    #[serde(default)]
    pub drive: DriveBinding,
    /// Button → attachment-action bindings.
    #[serde(default)]
    pub buttons: Vec<ButtonAction>,
}

impl TeleopBinding {
    /// A common differential preset: left-stick-up drives forward, right
    /// stick turns. No lateral.
    #[must_use]
    pub fn differential_default() -> Self {
        Self {
            kinematics: KinematicsKind::Differential,
            drive: DriveBinding {
                longitudinal: Some(AxisBinding::direct(AxisSource::LeftStickY)),
                lateral: None,
                yaw: Some(AxisBinding::direct(AxisSource::RightStickX)),
                throttle: None,
            },
            buttons: Vec::new(),
        }
    }

    /// A common omni preset: left stick translates (x = lateral, y =
    /// longitudinal), right stick x rotates.
    #[must_use]
    pub fn omni_default() -> Self {
        Self {
            kinematics: KinematicsKind::Omni,
            drive: DriveBinding {
                longitudinal: Some(AxisBinding::direct(AxisSource::LeftStickY)),
                lateral: Some(AxisBinding::direct(AxisSource::LeftStickX)),
                yaw: Some(AxisBinding::direct(AxisSource::RightStickX)),
                throttle: None,
            },
            buttons: Vec::new(),
        }
    }

    /// Maps a raw [`JoystickState`] onto a normalized [`TeleopCommand`].
    ///
    /// Returns [`TeleopCommand::NEUTRAL`] (inactive, zero drive, no actions)
    /// whenever the deadman switch is released — defense in depth alongside
    /// the `JoystickThread` fail-safe. The `lateral` component is forced to
    /// `0.0` for kinematics without lateral capability, regardless of binding.
    #[must_use]
    pub fn apply(&self, state: &JoystickState) -> TeleopCommand {
        if !state.deadman {
            return TeleopCommand::NEUTRAL;
        }

        let sample = |b: &Option<AxisBinding>| b.as_ref().map_or(0.0, |b| b.sample(state));
        let lateral = if self.kinematics.has_lateral() {
            sample(&self.drive.lateral)
        } else {
            0.0
        };

        let drive = DriveCommand {
            longitudinal: sample(&self.drive.longitudinal),
            lateral,
            yaw: sample(&self.drive.yaw),
            throttle: sample(&self.drive.throttle),
        };

        let actions = self
            .buttons
            .iter()
            .filter(|ba| state.buttons.is_pressed(ba.button))
            .map(|ba| ba.action.clone())
            .collect();

        TeleopCommand {
            drive,
            actions,
            active: true,
        }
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

/// The output of a [`TeleopBinding`]: a drive command plus any triggered
/// attachment actions.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TeleopCommand {
    /// Normalized drive command.
    pub drive: DriveCommand,
    /// Attachment actions triggered this cycle (buttons held).
    pub actions: Vec<AttachmentAction>,
    /// `true` only when the deadman switch was engaged.
    pub active: bool,
}

impl TeleopCommand {
    /// No command — zero drive, no actions, inactive. The fail-safe value.
    pub const NEUTRAL: Self = Self {
        drive: DriveCommand::ZERO,
        actions: Vec::new(),
        active: false,
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_device::{JoyStick, JoystickState, button};

    fn engaged(left: JoyStick, right: JoyStick) -> JoystickState {
        JoystickState {
            left_stick: left,
            right_stick: right,
            deadman: true,
            ..JoystickState::NEUTRAL
        }
    }

    #[test]
    fn deadman_released_is_neutral() {
        let binding = TeleopBinding::differential_default();
        let mut state = engaged(JoyStick::sanitized(0.0, 1.0), JoyStick::sanitized(1.0, 0.0));
        state.deadman = false;
        let cmd = binding.apply(&state);
        assert_eq!(cmd, TeleopCommand::NEUTRAL);
        assert!(!cmd.active);
    }

    #[test]
    fn differential_uses_longitudinal_and_yaw_no_lateral() {
        let binding = TeleopBinding::differential_default();
        // Left stick full up, right stick full right.
        let state = engaged(JoyStick::sanitized(0.4, 1.0), JoyStick::sanitized(1.0, 0.0));
        let cmd = binding.apply(&state);
        assert!(cmd.active);
        assert!((cmd.drive.longitudinal - 1.0).abs() < 1e-9); // left_stick.y
        assert!((cmd.drive.yaw - 1.0).abs() < 1e-9); // right_stick.x
        // Differential ignores lateral even though left_stick.x = 0.4.
        assert!(cmd.drive.lateral.abs() < 1e-12);
    }

    #[test]
    fn omni_honours_lateral() {
        let binding = TeleopBinding::omni_default();
        let state = engaged(
            JoyStick::sanitized(0.4, 1.0),
            JoyStick::sanitized(-0.5, 0.0),
        );
        let cmd = binding.apply(&state);
        assert!((cmd.drive.longitudinal - 1.0).abs() < 1e-9);
        assert!((cmd.drive.lateral - 0.4).abs() < 1e-9); // left_stick.x honoured
        assert!((cmd.drive.yaw + 0.5).abs() < 1e-9);
    }

    #[test]
    fn axis_binding_invert_and_scale() {
        let binding = TeleopBinding {
            kinematics: KinematicsKind::Differential,
            drive: DriveBinding {
                longitudinal: Some(AxisBinding {
                    source: AxisSource::LeftStickY,
                    scale: 0.5,
                    invert: true,
                }),
                ..DriveBinding::default()
            },
            buttons: Vec::new(),
        };
        let state = engaged(JoyStick::sanitized(0.0, 1.0), JoyStick::CENTER);
        let cmd = binding.apply(&state);
        // 1.0 * 0.5 * (-1) = -0.5
        assert!((cmd.drive.longitudinal + 0.5).abs() < 1e-9);
    }

    #[test]
    fn button_actions_trigger_while_held() {
        let binding = TeleopBinding {
            kinematics: KinematicsKind::Differential,
            drive: DriveBinding::default(),
            buttons: vec![
                ButtonAction {
                    button: button::DPAD_UP,
                    action: AttachmentAction::LiftUp,
                },
                ButtonAction {
                    button: button::DPAD_DOWN,
                    action: AttachmentAction::LiftDown,
                },
            ],
        };
        let mut state = engaged(JoyStick::CENTER, JoyStick::CENTER);
        state.buttons = state.buttons.with(button::DPAD_UP);
        let cmd = binding.apply(&state);
        assert_eq!(cmd.actions, vec![AttachmentAction::LiftUp]);
    }

    #[test]
    fn deserializes_from_toml() {
        let toml = r#"
            kinematics = "omni"

            [drive.longitudinal]
            source = "left_stick_y"

            [drive.lateral]
            source = "left_stick_x"
            scale = 0.8

            [drive.yaw]
            source = "right_stick_x"
            invert = true

            [[buttons]]
            button = 12
            action = "lift_up"
        "#;
        let binding: TeleopBinding = toml::from_str(toml).expect("parse");
        assert_eq!(binding.kinematics, KinematicsKind::Omni);
        assert_eq!(
            binding.drive.lateral.unwrap().source,
            AxisSource::LeftStickX
        );
        assert!((binding.drive.lateral.unwrap().scale - 0.8).abs() < 1e-9);
        assert!(binding.drive.yaw.unwrap().invert);
        assert_eq!(binding.buttons.len(), 1);
        assert_eq!(binding.buttons[0].action, AttachmentAction::LiftUp);
    }
}
