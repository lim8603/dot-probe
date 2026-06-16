//! Joystick port — manual-control input device.
//!
//! Answers the system-level question **"what is the operator commanding
//! manually?"**
//!
//! Sources: USB HID gamepads, industrial wired pendants, serial joysticks.
//!
//! A joystick is polled on a dedicated RT thread (`JoystickThread`, 10 ms)
//! rather than a tokio task — manual driving is latency-sensitive. See
//! [`JoystickPort`] for the read contract, [`JoystickState`] for the
//! snapshot, and [`StubJoystick`] for the test driver.

pub mod port;
pub mod stub;
pub mod types;

pub use port::JoystickPort;
pub use stub::{StubJoystick, StubJoystickNone};
pub use types::{JoyAxes, JoyButtons, JoystickCapability, JoystickState};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_info::DeviceInfo;
    use crate::driver::{Connectable, DeviceDriver};
    use crate::types::SensorStatus;

    // ── JoyAxes ────────────────────────────────────────────

    #[test]
    #[allow(clippy::float_cmp)]
    // RATIONALE: bit-exact sentinel — comparing the `NEUTRAL` constant's
    // `0.0` fields against the literal `0.0`. No arithmetic; tolerance would
    // only hide a constant defined wrong.
    fn axes_neutral_is_zero() {
        let n = JoyAxes::NEUTRAL;
        assert_eq!(n.longitudinal, 0.0);
        assert_eq!(n.lateral, 0.0);
        assert_eq!(n.yaw, 0.0);
        assert_eq!(n.throttle, 0.0);
        assert_eq!(JoyAxes::default(), JoyAxes::NEUTRAL);
    }

    #[test]
    #[allow(clippy::float_cmp)]
    // RATIONALE: literal pass-through — `sanitized` clamps to exact
    // boundaries (`1.0` / `-1.0`) or passes in-range literals through
    // unchanged, so byte-exact equality is the correct assertion.
    fn axes_sanitized_clamps_range() {
        let a = JoyAxes::sanitized(2.0, -3.0, 0.5, -0.5);
        assert_eq!(a.longitudinal, 1.0);
        assert_eq!(a.lateral, -1.0);
        assert_eq!(a.yaw, 0.5);
        assert_eq!(a.throttle, -0.5);
    }

    #[test]
    #[allow(clippy::float_cmp)]
    // RATIONALE: bit-exact sentinel — verifies NaN/Inf collapse to exactly
    // `0.0` and an in-range literal passes through unchanged.
    fn axes_sanitized_maps_nan_and_inf_to_zero() {
        let a = JoyAxes::sanitized(f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.3);
        assert_eq!(a.longitudinal, 0.0);
        assert_eq!(a.lateral, 0.0);
        assert_eq!(a.yaw, 0.0);
        assert_eq!(a.throttle, 0.3);
    }

    // ── JoyButtons ─────────────────────────────────────────

    #[test]
    fn buttons_empty_and_press() {
        let b = JoyButtons::empty();
        assert!(b.is_empty());
        assert!(!b.is_pressed(0));

        let b = b.with(0).with(3);
        assert!(b.is_pressed(0));
        assert!(b.is_pressed(3));
        assert!(!b.is_pressed(1));
        assert!(!b.is_empty());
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
        assert!(all.contains(JoystickCapability::ANALOG_AXES));
        assert!(all.contains(JoystickCapability::THROTTLE));
        assert!(all.contains(JoystickCapability::DEADMAN));
        assert!(all.contains(JoystickCapability::FORCE_FEEDBACK));
    }

    #[test]
    fn capability_bitops() {
        let caps = JoystickCapability::ANALOG_AXES | JoystickCapability::DEADMAN;
        assert!(caps.contains(JoystickCapability::ANALOG_AXES));
        assert!(caps.contains(JoystickCapability::DEADMAN));
        assert!(!caps.contains(JoystickCapability::THROTTLE));
        assert!(caps.intersects(JoystickCapability::DEADMAN));

        let inverted = !JoystickCapability::ANALOG_AXES;
        assert!(!inverted.contains(JoystickCapability::ANALOG_AXES));
        assert!(inverted.contains(JoystickCapability::THROTTLE));

        let without = JoystickCapability::all() - JoystickCapability::FORCE_FEEDBACK;
        assert!(without.contains(JoystickCapability::DEADMAN));
        assert!(!without.contains(JoystickCapability::FORCE_FEEDBACK));
    }

    // ── JoystickState ──────────────────────────────────────

    #[test]
    fn state_neutral_is_no_command() {
        let n = JoystickState::NEUTRAL;
        assert_eq!(n.axes, JoyAxes::NEUTRAL);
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
    // RATIONALE: literal pass-through — the axis literal set via `set_state`
    // is read straight back through `latest_state`; byte-exact equality is
    // the intended check.
    fn stub_set_state_preserves_seq_and_reports_axes() {
        let mut stub = StubJoystick::new("joy-1", JoystickCapability::all());
        stub.connect(std::time::Duration::from_secs(1)).unwrap();
        stub.read().unwrap(); // seq = 1

        stub.set_state(JoystickState {
            axes: JoyAxes::sanitized(0.5, 0.0, -0.25, 1.0),
            buttons: JoyButtons::empty().with(2),
            deadman: true,
            seq: 999, // ignored — running seq preserved
        });
        let s = stub.latest_state();
        assert_eq!(s.axes.longitudinal, 0.5);
        assert!(s.deadman);
        assert!(s.buttons.is_pressed(2));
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
