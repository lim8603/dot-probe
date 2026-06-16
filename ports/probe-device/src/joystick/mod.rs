//! Joystick port — manual-control input device.
//!
//! Answers the system-level question **"what is the operator commanding
//! manually?"**
//!
//! Sources: USB HID gamepads, industrial wired pendants, serial joysticks.
//!
//! A joystick is polled on a dedicated RT thread (`JoystickThread`, 10 ms)
//! rather than a tokio task — manual driving is latency-sensitive. See
//! [`JoystickPort`] for the read contract, [`JoystickState`] for the raw
//! snapshot, and [`StubJoystick`] for the test driver.
//!
//! The state is **raw** (physical sticks/triggers/buttons) — mapping it onto
//! vehicle or attachment commands is the per-model `TeleopBinding` layer
//! (ADR-018).

pub mod port;
pub mod stub;
pub mod types;

pub use port::JoystickPort;
pub use stub::{StubJoystick, StubJoystickNone};
pub use types::{JoyButtons, JoyStick, JoyTriggers, JoystickCapability, JoystickState, button};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_info::DeviceInfo;
    use crate::driver::{Connectable, DeviceDriver};
    use crate::types::SensorStatus;

    // ── JoyStick ───────────────────────────────────────────

    #[test]
    #[allow(clippy::float_cmp)]
    // RATIONALE: bit-exact sentinel — `CENTER`'s `0.0` fields vs literal
    // `0.0`. No arithmetic; tolerance would only hide a wrong constant.
    fn stick_center_is_zero() {
        let c = JoyStick::CENTER;
        assert_eq!(c.x, 0.0);
        assert_eq!(c.y, 0.0);
        assert_eq!(JoyStick::default(), JoyStick::CENTER);
    }

    #[test]
    #[allow(clippy::float_cmp)]
    // RATIONALE: literal pass-through — `sanitized` clamps to exact bounds
    // or passes in-range literals through unchanged.
    fn stick_sanitized_clamps_and_maps_nonfinite() {
        let a = JoyStick::sanitized(2.0, -3.0);
        assert_eq!(a.x, 1.0);
        assert_eq!(a.y, -1.0);

        let b = JoyStick::sanitized(f64::NAN, f64::INFINITY);
        assert_eq!(b.x, 0.0);
        assert_eq!(b.y, 0.0);

        let c = JoyStick::sanitized(0.5, -0.25);
        assert_eq!(c.x, 0.5);
        assert_eq!(c.y, -0.25);
    }

    #[test]
    fn stick_magnitude() {
        let s = JoyStick::sanitized(0.3, 0.4);
        assert!((s.magnitude() - 0.5).abs() < 1e-9);
        assert!(JoyStick::CENTER.magnitude() < 1e-12);
    }

    // ── JoyTriggers ────────────────────────────────────────

    #[test]
    #[allow(clippy::float_cmp)]
    // RATIONALE: literal pass-through — triggers clamp to `[0, 1]` exact
    // bounds; negative and NaN collapse to `0.0`.
    fn triggers_sanitized_clamps_unipolar() {
        let t = JoyTriggers::sanitized(-0.5, 2.0);
        assert_eq!(t.left, 0.0);
        assert_eq!(t.right, 1.0);

        let n = JoyTriggers::sanitized(f64::NAN, 0.3);
        assert_eq!(n.left, 0.0);
        assert_eq!(n.right, 0.3);

        assert_eq!(JoyTriggers::default(), JoyTriggers::RELEASED);
    }

    // ── JoyButtons + standard layout ───────────────────────

    #[test]
    fn buttons_empty_and_press() {
        let b = JoyButtons::empty();
        assert!(b.is_empty());
        assert!(!b.is_pressed(button::SOUTH));

        let b = b.with(button::SOUTH).with(button::NORTH);
        assert!(b.is_pressed(button::SOUTH));
        assert!(b.is_pressed(button::NORTH));
        assert!(!b.is_pressed(button::EAST));
        assert!(!b.is_empty());
    }

    #[test]
    fn buttons_standard_indices_are_stable() {
        // Guard against accidental renumbering of the shared vocabulary.
        assert_eq!(button::SOUTH, 0);
        assert_eq!(button::RIGHT_BUMPER, 5);
        assert_eq!(button::START, 9);
        assert_eq!(button::DPAD_UP, 12);
        assert_eq!(button::GUIDE, 16);
    }

    #[test]
    fn buttons_out_of_range_index_is_ignored() {
        let b = JoyButtons::empty().with(40);
        assert!(b.is_empty());
        assert!(!b.is_pressed(40));
    }

    #[test]
    fn buttons_bits_roundtrip_and_ops() {
        let b = JoyButtons::from_bits(0b1010);
        assert_eq!(b.bits(), 0b1010);
        assert!(b.is_pressed(1));
        assert!(b.is_pressed(3));

        let union = JoyButtons::from_bits(0b0001) | JoyButtons::from_bits(0b0100);
        assert_eq!(union.bits(), 0b0101);
        let inter = JoyButtons::from_bits(0b0110) & JoyButtons::from_bits(0b0100);
        assert_eq!(inter.bits(), 0b0100);
    }

    // ── JoystickCapability ─────────────────────────────────

    #[test]
    fn capability_empty_and_all() {
        assert_eq!(JoystickCapability::empty().bits(), 0);

        let all = JoystickCapability::all();
        assert!(all.contains(JoystickCapability::ANALOG_STICKS));
        assert!(all.contains(JoystickCapability::ANALOG_TRIGGERS));
        assert!(all.contains(JoystickCapability::DEADMAN));
        assert!(all.contains(JoystickCapability::FORCE_FEEDBACK));
    }

    #[test]
    fn capability_bitops() {
        let caps = JoystickCapability::ANALOG_STICKS | JoystickCapability::DEADMAN;
        assert!(caps.contains(JoystickCapability::ANALOG_STICKS));
        assert!(caps.contains(JoystickCapability::DEADMAN));
        assert!(!caps.contains(JoystickCapability::ANALOG_TRIGGERS));
        assert!(caps.intersects(JoystickCapability::DEADMAN));

        let inverted = !JoystickCapability::ANALOG_STICKS;
        assert!(!inverted.contains(JoystickCapability::ANALOG_STICKS));
        assert!(inverted.contains(JoystickCapability::ANALOG_TRIGGERS));

        let without = JoystickCapability::all() - JoystickCapability::FORCE_FEEDBACK;
        assert!(without.contains(JoystickCapability::DEADMAN));
        assert!(!without.contains(JoystickCapability::FORCE_FEEDBACK));
    }

    // ── JoystickState ──────────────────────────────────────

    #[test]
    fn state_neutral_is_no_command() {
        let n = JoystickState::NEUTRAL;
        assert_eq!(n.left_stick, JoyStick::CENTER);
        assert_eq!(n.right_stick, JoyStick::CENTER);
        assert_eq!(n.triggers, JoyTriggers::RELEASED);
        assert!(n.buttons.is_empty());
        assert!(!n.deadman);
        assert_eq!(n.seq, 0);
        assert_eq!(JoystickState::default(), JoystickState::NEUTRAL);
    }

    // ── StubJoystick ───────────────────────────────────────

    #[test]
    fn stub_initial_state_is_disconnected_neutral() {
        let stub = StubJoystick::new("joy-1", JoystickCapability::all());
        assert_eq!(stub.device_id(), "joy-1");
        assert!(!stub.is_connected());
        assert_eq!(stub.latest_state(), JoystickState::NEUTRAL);
        assert_eq!(stub.health().status, SensorStatus::Error);
    }

    #[test]
    fn stub_read_requires_connection_and_bumps_seq() {
        let mut stub = StubJoystick::new("joy-1", JoystickCapability::all());
        assert!(stub.read().is_err());

        stub.connect(std::time::Duration::from_secs(1)).unwrap();
        stub.read().unwrap();
        assert_eq!(stub.latest_state().seq, 1);
        stub.read().unwrap();
        assert_eq!(stub.latest_state().seq, 2);
        assert_eq!(stub.health().status, SensorStatus::Ok);
    }

    #[test]
    #[allow(clippy::float_cmp)]
    // RATIONALE: literal pass-through — the stick literal set via `set_state`
    // is read straight back through `latest_state`.
    fn stub_set_state_preserves_seq_and_reports_inputs() {
        let mut stub = StubJoystick::new("joy-1", JoystickCapability::all());
        stub.connect(std::time::Duration::from_secs(1)).unwrap();
        stub.read().unwrap(); // seq = 1

        stub.set_state(JoystickState {
            left_stick: JoyStick::sanitized(0.5, -0.25),
            triggers: JoyTriggers::sanitized(0.0, 1.0),
            buttons: JoyButtons::empty().with(button::SOUTH),
            deadman: true,
            seq: 999, // ignored — running seq preserved
            ..JoystickState::NEUTRAL
        });
        let s = stub.latest_state();
        assert_eq!(s.left_stick.x, 0.5);
        assert_eq!(s.triggers.right, 1.0);
        assert!(s.deadman);
        assert!(s.buttons.is_pressed(button::SOUTH));
        assert_eq!(s.seq, 1);
    }

    #[test]
    fn stub_fail_read_models_unplugged() {
        let mut stub = StubJoystick::new("joy-1", JoystickCapability::all());
        stub.connect(std::time::Duration::from_secs(1)).unwrap();
        stub.set_fail_read(true);
        assert!(stub.read().is_err());
    }

    #[test]
    fn stub_reset_returns_to_neutral_disconnected() {
        let mut stub = StubJoystick::new("joy-1", JoystickCapability::all());
        stub.connect(std::time::Duration::from_secs(1)).unwrap();
        stub.read().unwrap();
        stub.set_deadman(true);

        stub.reset().unwrap();
        assert!(!stub.is_connected());
        assert_eq!(stub.latest_state(), JoystickState::NEUTRAL);
    }

    #[test]
    fn stub_none_is_always_neutral() {
        let mut none = StubJoystickNone::new("joy-none");
        assert_eq!(none.capabilities(), JoystickCapability::empty());
        none.connect(std::time::Duration::from_secs(1)).unwrap();
        none.read().unwrap();
        assert_eq!(none.latest_state(), JoystickState::NEUTRAL);
    }

    #[test]
    fn port_accessible_via_dyn() {
        let mut stub = StubJoystick::new("joy-1", JoystickCapability::DEADMAN);
        stub.connect(std::time::Duration::from_secs(1)).unwrap();
        let port: &dyn JoystickPort = &stub;
        assert_eq!(port.device_id(), "joy-1");
        assert!(port.capabilities().contains(JoystickCapability::DEADMAN));
    }
}
