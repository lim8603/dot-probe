//! Pure gamepad → [`JoystickState`] mapping.
//!
//! Kept independent of the gilrs *runtime* so it is unit-testable without a
//! physical gamepad: the gilrs `Gamepad` is abstracted behind
//! [`GamepadReader`], which tests implement with a mock. The mapping uses
//! gilrs's [`Button`]/[`Axis`] enums (the standard SDL layout that gilrs
//! already normalizes Xbox/PlayStation/… onto) and translates them to the
//! port's standard button indices ([`probe_device::button`]).

use gilrs::{Axis, Button};
use probe_device::{JoyButtons, JoyStick, JoyTriggers, JoystickState, button};

/// Per-model gamepad driver configuration.
///
/// Note: this is *device-level* config (deadzone, which physical buttons
/// count as "operator engaged"). The *semantic* binding (which axis drives
/// what, drive-vs-attachment modes) is the separate `TeleopBinding` layer
/// in `probe-runtime`.
#[derive(Debug, Clone, PartialEq)]
pub struct GamepadConfig {
    /// Deadzone applied to each stick axis independently, `[0, 1)`. Inputs below
    /// this magnitude read as `0.0`; above it they rescale to the full range.
    pub deadzone: f64,
    /// Standard button indices (see [`probe_device::button`]) that count as an
    /// enabling / deadman switch. [`JoystickState::deadman`] is set when **any**
    /// of these is held, so the `JoystickThread` keeps the state alive while
    /// the operator holds either the drive- or attachment-enable. The fine
    /// drive-vs-attachment mode logic lives in `TeleopBinding`.
    pub enable_buttons: Vec<u8>,
}

impl Default for GamepadConfig {
    fn default() -> Self {
        Self {
            deadzone: 0.10,
            // L1 (drive enable) + R1 (attachment enable) — ISO 3691-4
            // hold-to-run; releasing both neutralizes (deadman = false).
            enable_buttons: vec![button::LEFT_BUMPER, button::RIGHT_BUMPER],
        }
    }
}

/// All gilrs buttons this driver maps, paired with the standard index.
const BUTTON_MAP: &[(Button, u8)] = &[
    (Button::South, button::SOUTH),
    (Button::East, button::EAST),
    (Button::West, button::WEST),
    (Button::North, button::NORTH),
    (Button::LeftTrigger, button::LEFT_BUMPER),
    (Button::RightTrigger, button::RIGHT_BUMPER),
    (Button::LeftTrigger2, button::LEFT_TRIGGER),
    (Button::RightTrigger2, button::RIGHT_TRIGGER),
    (Button::Select, button::SELECT),
    (Button::Start, button::START),
    (Button::LeftThumb, button::LEFT_STICK),
    (Button::RightThumb, button::RIGHT_STICK),
    (Button::DPadUp, button::DPAD_UP),
    (Button::DPadDown, button::DPAD_DOWN),
    (Button::DPadLeft, button::DPAD_LEFT),
    (Button::DPadRight, button::DPAD_RIGHT),
    (Button::Mode, button::GUIDE),
];

/// Maps a gilrs [`Button`] onto the port's standard button index.
///
/// Returns `None` for buttons outside the standard layout (`C`, `Z`,
/// `Unknown`).
#[must_use]
pub fn map_button(b: Button) -> Option<u8> {
    BUTTON_MAP
        .iter()
        .find_map(|&(gb, idx)| (gb == b).then_some(idx))
}

/// Applies a deadzone to a bipolar axis and rescales the remainder so output
/// is continuous from `0.0` at the deadzone edge to `±1.0` at full throw.
#[must_use]
pub fn apply_deadzone(v: f64, deadzone: f64) -> f64 {
    let dz = deadzone.clamp(0.0, 0.999);
    let mag = v.abs();
    if mag <= dz {
        0.0
    } else {
        let scaled = (mag - dz) / (1.0 - dz);
        v.signum() * scaled.clamp(0.0, 1.0)
    }
}

/// Abstraction over a connected gamepad's current state, so the mapping is
/// testable without the gilrs runtime.
pub trait GamepadReader {
    /// Current value of an analog axis (sticks: `[-1, 1]`, `+`up/right).
    fn axis(&self, axis: Axis) -> f64;
    /// Whether a digital button is currently pressed.
    fn pressed(&self, button: Button) -> bool;
    /// Analog value of an (assumed trigger) button, `[0, 1]`.
    fn trigger_value(&self, button: Button) -> f64;
}

/// Builds a raw [`JoystickState`] snapshot from the current gamepad state.
///
/// `seq` is the monotonic sequence number to stamp (the driver passes the
/// next value each read).
#[must_use]
pub fn build_state(reader: &impl GamepadReader, config: &GamepadConfig, seq: u64) -> JoystickState {
    let dz = config.deadzone;
    let left_stick = JoyStick::sanitized(
        apply_deadzone(reader.axis(Axis::LeftStickX), dz),
        apply_deadzone(reader.axis(Axis::LeftStickY), dz),
    );
    let right_stick = JoyStick::sanitized(
        apply_deadzone(reader.axis(Axis::RightStickX), dz),
        apply_deadzone(reader.axis(Axis::RightStickY), dz),
    );
    let triggers = JoyTriggers::sanitized(
        reader.trigger_value(Button::LeftTrigger2),
        reader.trigger_value(Button::RightTrigger2),
    );

    let mut buttons = JoyButtons::empty();
    for &(gb, idx) in BUTTON_MAP {
        if reader.pressed(gb) {
            buttons = buttons.with(idx);
        }
    }
    // Deadman engaged when any configured enable button is held.
    let deadman = config.enable_buttons.iter().any(|&i| buttons.is_pressed(i));

    JoystickState {
        left_stick,
        right_stick,
        triggers,
        buttons,
        deadman,
        seq,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};

    #[test]
    fn maps_standard_buttons_and_skips_unknown() {
        assert_eq!(map_button(Button::South), Some(button::SOUTH));
        assert_eq!(map_button(Button::RightTrigger), Some(button::RIGHT_BUMPER));
        assert_eq!(map_button(Button::Mode), Some(button::GUIDE));
        assert_eq!(map_button(Button::DPadLeft), Some(button::DPAD_LEFT));
        assert_eq!(map_button(Button::Unknown), None);
        assert_eq!(map_button(Button::C), None);
    }

    #[test]
    fn deadzone_zeroes_small_inputs_and_rescales() {
        // Below deadzone -> 0.
        assert!(apply_deadzone(0.05, 0.10).abs() < 1e-12);
        // At the edge -> 0.
        assert!(apply_deadzone(0.10, 0.10).abs() < 1e-12);
        // Full throw -> full output regardless of deadzone.
        assert!((apply_deadzone(1.0, 0.10) - 1.0).abs() < 1e-9);
        assert!((apply_deadzone(-1.0, 0.10) + 1.0).abs() < 1e-9);
        // Halfway past the deadzone rescales continuously.
        let mid = apply_deadzone(0.55, 0.10);
        assert!(mid > 0.0 && mid < 1.0);
    }

    /// Mock reader driven by maps.
    struct MockPad {
        axes: HashMap<&'static str, f64>,
        pressed: HashSet<u8>,
        triggers: HashMap<u8, f64>,
    }

    impl MockPad {
        fn new() -> Self {
            Self {
                axes: HashMap::new(),
                pressed: HashSet::new(),
                triggers: HashMap::new(),
            }
        }
        fn axis_key(axis: Axis) -> &'static str {
            match axis {
                Axis::LeftStickX => "lx",
                Axis::LeftStickY => "ly",
                Axis::RightStickX => "rx",
                Axis::RightStickY => "ry",
                _ => "other",
            }
        }
    }

    impl GamepadReader for MockPad {
        fn axis(&self, axis: Axis) -> f64 {
            self.axes.get(Self::axis_key(axis)).copied().unwrap_or(0.0)
        }
        fn pressed(&self, b: Button) -> bool {
            map_button(b).is_some_and(|i| self.pressed.contains(&i))
        }
        fn trigger_value(&self, b: Button) -> f64 {
            map_button(b)
                .and_then(|i| self.triggers.get(&i).copied())
                .unwrap_or(0.0)
        }
    }

    #[test]
    fn build_state_applies_deadzone_and_maps_buttons() {
        let mut pad = MockPad::new();
        pad.axes.insert("lx", 0.5);
        pad.axes.insert("ly", 0.05); // within deadzone -> 0
        pad.axes.insert("rx", -1.0);
        pad.pressed.insert(button::SOUTH);
        pad.triggers.insert(button::RIGHT_TRIGGER, 0.8);

        let config = GamepadConfig {
            deadzone: 0.10,
            enable_buttons: vec![button::LEFT_BUMPER, button::RIGHT_BUMPER],
        };
        let s = build_state(&pad, &config, 7);

        assert!(s.left_stick.x > 0.0); // 0.5 survives deadzone
        assert!(s.left_stick.y.abs() < 1e-12); // 0.05 zeroed
        assert!((s.right_stick.x + 1.0).abs() < 1e-9);
        assert!((s.triggers.right - 0.8).abs() < 1e-9);
        assert!(s.buttons.is_pressed(button::SOUTH));
        assert!(!s.deadman); // enable button not held
        assert_eq!(s.seq, 7);
    }

    #[test]
    fn deadman_follows_enable_button() {
        let mut pad = MockPad::new();
        let config = GamepadConfig {
            deadzone: 0.10,
            enable_buttons: vec![button::LEFT_BUMPER, button::RIGHT_BUMPER],
        };
        // Enable button maps from Button::RightTrigger.
        pad.pressed.insert(button::RIGHT_BUMPER);
        let s = build_state(&pad, &config, 1);
        assert!(s.deadman);

        pad.pressed.remove(&button::RIGHT_BUMPER);
        let s = build_state(&pad, &config, 2);
        assert!(!s.deadman);
    }
}
