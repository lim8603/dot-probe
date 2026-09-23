//! Types for the Joystick port.
//!
//! [`JoystickState`] is the Copy snapshot of one manual-control input read:
//! the **raw** analog inputs of a standard gamepad ([`JoyStick`] ×2,
//! [`JoyTriggers`]), a [`JoyButtons`] bitset using the
//! [`button`] standard-layout indices, the deadman/enabling switch, and a
//! monotonic sequence number for liveness detection.
//!
//! # Raw, not vehicle-semantic (ADR-018)
//!
//! This port carries the **device truth** — physical sticks/triggers/buttons
//! — and knows nothing about kinematics or attachments. Mapping a stick axis
//! onto "drive forward" or a button onto "raise lift" is the job of the
//! per-model `TeleopBinding` config layer (ADR-018 ③), because that mapping
//! varies by kinematics type and mounted attachment. The driver
//! (ADR-018 ②) only normalizes vendor differences (Xbox/PS/…) and sign
//! conventions onto this representation.

use std::ops::{BitAnd, BitOr, Not, Sub};

/// Standard-gamepad button indices (SDL / W3C "Standard Gamepad" layout).
///
/// Xbox and `PlayStation` pads expose the **same logical indices** once the OS
/// HID layer normalizes them — only the physical labels differ
/// (A↔Cross, B↔Circle, …). Drivers map their physical buttons onto these
/// indices so consumers share one vocabulary.
pub mod button {
    /// Bottom face button — Xbox **A** / PS **Cross**.
    pub const SOUTH: u8 = 0;
    /// Right face button — Xbox **B** / PS **Circle**.
    pub const EAST: u8 = 1;
    /// Left face button — Xbox **X** / PS **Square**.
    pub const WEST: u8 = 2;
    /// Top face button — Xbox **Y** / PS **Triangle**.
    pub const NORTH: u8 = 3;
    /// Left shoulder — **LB** / **L1**.
    pub const LEFT_BUMPER: u8 = 4;
    /// Right shoulder — **RB** / **R1**.
    pub const RIGHT_BUMPER: u8 = 5;
    /// Left trigger as a digital press — **LT** / **L2**.
    pub const LEFT_TRIGGER: u8 = 6;
    /// Right trigger as a digital press — **RT** / **R2**.
    pub const RIGHT_TRIGGER: u8 = 7;
    /// Left menu button — Xbox **View/Back** / PS **Share**.
    pub const SELECT: u8 = 8;
    /// Right menu button — Xbox **Menu/Start** / PS **Options**.
    pub const START: u8 = 9;
    /// Left stick click — **L3**.
    pub const LEFT_STICK: u8 = 10;
    /// Right stick click — **R3**.
    pub const RIGHT_STICK: u8 = 11;
    /// D-pad up.
    pub const DPAD_UP: u8 = 12;
    /// D-pad down.
    pub const DPAD_DOWN: u8 = 13;
    /// D-pad left.
    pub const DPAD_LEFT: u8 = 14;
    /// D-pad right.
    pub const DPAD_RIGHT: u8 = 15;
    /// Center/guide button — Xbox **Guide** / PS **PS**.
    pub const GUIDE: u8 = 16;
}

/// A single analog stick, each axis normalized to `[-1.0, 1.0]`.
///
/// Convention (driver-normalized): `x` is `+` right, `y` is `+` up. Note the
/// driver flips the gamepad-native `+`down so the port presents the
/// math-positive `+`up.
///
/// `#[non_exhaustive]`: semver-stable ports API (ADR-019 §4) — construct via
/// [`sanitized`](Self::sanitized) / [`CENTER`](Self::CENTER).
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct JoyStick {
    /// Horizontal axis, `[-1, 1]` (`+` right).
    pub x: f64,
    /// Vertical axis, `[-1, 1]` (`+` up).
    pub y: f64,
}

impl JoyStick {
    /// Centered stick (no deflection).
    pub const CENTER: Self = Self { x: 0.0, y: 0.0 };

    /// Builds a stick from raw values, sanitizing each axis into `[-1, 1]`.
    ///
    /// `NaN` / infinite inputs collapse to `0.0` — a fail-safe so a glitched
    /// reading can never command full deflection.
    #[must_use]
    pub fn sanitized(x: f64, y: f64) -> Self {
        Self {
            x: sanitize_signed(x),
            y: sanitize_signed(y),
        }
    }

    /// Euclidean magnitude of the deflection (`0.0` at center). Useful for
    /// radial deadzone checks.
    #[must_use]
    pub fn magnitude(self) -> f64 {
        self.x.hypot(self.y)
    }
}

impl Default for JoyStick {
    fn default() -> Self {
        Self::CENTER
    }
}

/// The two analog triggers, each normalized to `[0.0, 1.0]`.
///
/// `#[non_exhaustive]`: semver-stable ports API (ADR-019 §4) — construct via
/// [`sanitized`](Self::sanitized) / [`RELEASED`](Self::RELEASED).
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct JoyTriggers {
    /// Left trigger pull, `[0, 1]` (`0` released, `1` fully pressed) — LT/L2.
    pub left: f64,
    /// Right trigger pull, `[0, 1]` — RT/R2.
    pub right: f64,
}

impl JoyTriggers {
    /// Both triggers released.
    pub const RELEASED: Self = Self {
        left: 0.0,
        right: 0.0,
    };

    /// Builds triggers from raw values, sanitizing each into `[0, 1]`.
    ///
    /// `NaN` / infinite inputs collapse to `0.0`.
    #[must_use]
    pub fn sanitized(left: f64, right: f64) -> Self {
        Self {
            left: sanitize_unsigned(left),
            right: sanitize_unsigned(right),
        }
    }
}

impl Default for JoyTriggers {
    fn default() -> Self {
        Self::RELEASED
    }
}

/// Clamp a bipolar axis to `[-1, 1]`, mapping `NaN` / infinite to `0.0`.
fn sanitize_signed(v: f64) -> f64 {
    if v.is_nan() || v.is_infinite() {
        0.0
    } else {
        v.clamp(-1.0, 1.0)
    }
}

/// Clamp a unipolar axis to `[0, 1]`, mapping `NaN` / infinite to `0.0`.
fn sanitize_unsigned(v: f64) -> f64 {
    if v.is_nan() || v.is_infinite() {
        0.0
    } else {
        v.clamp(0.0, 1.0)
    }
}

/// Bitset of joystick button states (pressed = bit set).
///
/// Indexed `0..32`; the [`button`] module names the standard-gamepad indices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct JoyButtons(u32);

impl JoyButtons {
    /// Returns an empty set (no buttons pressed).
    #[must_use]
    pub const fn empty() -> Self {
        Self(0)
    }

    /// Builds a set from a raw bit mask.
    #[must_use]
    pub const fn from_bits(bits: u32) -> Self {
        Self(bits)
    }

    /// Returns the raw bit mask.
    #[must_use]
    pub const fn bits(self) -> u32 {
        self.0
    }

    /// Returns `true` if the button at `index` (`0..32`) is pressed.
    ///
    /// Indices `>= 32` always return `false`. Pair with the [`button`]
    /// constants, e.g. `buttons.is_pressed(button::RIGHT_BUMPER)`.
    #[must_use]
    pub const fn is_pressed(self, index: u8) -> bool {
        if index >= 32 {
            return false;
        }
        (self.0 & (1u32 << index)) != 0
    }

    /// Returns a copy with the button at `index` (`0..32`) pressed.
    ///
    /// Indices `>= 32` are ignored.
    #[must_use]
    pub const fn with(self, index: u8) -> Self {
        if index >= 32 {
            return self;
        }
        Self(self.0 | (1u32 << index))
    }

    /// Returns `true` when no button is pressed.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

impl BitOr for JoyButtons {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl BitAnd for JoyButtons {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

/// Capability flags for a [`JoystickPort`](super::JoystickPort) driver.
///
/// | Flag | Meaning |
/// |------|---------|
/// | `ANALOG_STICKS` | Reports continuous `[-1, 1]` stick axes |
/// | `ANALOG_TRIGGERS` | Reports continuous `[0, 1]` trigger axes |
/// | `DEADMAN` | Has (or maps) a deadman / enabling switch |
/// | `FORCE_FEEDBACK` | Supports force-feedback output (not used yet) |
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct JoystickCapability(u16);

impl JoystickCapability {
    /// Continuous analog stick axes.
    pub const ANALOG_STICKS: Self = Self(1 << 0);

    /// Continuous analog trigger axes.
    pub const ANALOG_TRIGGERS: Self = Self(1 << 1);

    /// Deadman / enabling switch present (or mapped from a button).
    pub const DEADMAN: Self = Self(1 << 2);

    /// Force-feedback output supported (reserved — not used yet).
    pub const FORCE_FEEDBACK: Self = Self(1 << 3);

    /// Returns an empty capability set.
    #[must_use]
    pub const fn empty() -> Self {
        Self(0)
    }

    /// Returns the full capability set with all known flags set.
    #[must_use]
    pub const fn all() -> Self {
        Self(
            Self::ANALOG_STICKS.0
                | Self::ANALOG_TRIGGERS.0
                | Self::DEADMAN.0
                | Self::FORCE_FEEDBACK.0,
        )
    }

    /// Returns `true` if `self` contains all flags in `other`.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    /// Returns `true` if `self` and `other` share at least one flag.
    #[must_use]
    pub const fn intersects(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }

    /// Returns the union of `self` and `other`.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Returns the raw bit representation.
    #[must_use]
    pub const fn bits(self) -> u16 {
        self.0
    }
}

impl BitOr for JoystickCapability {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl BitAnd for JoystickCapability {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

impl Not for JoystickCapability {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0 & Self::all().0)
    }
}

impl Sub for JoystickCapability {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self(self.0 & !rhs.0)
    }
}

/// Copy snapshot of one manual-control input read.
///
/// Produced by [`JoystickPort::latest_state`](super::JoystickPort::latest_state)
/// and republished — possibly forced to [`NEUTRAL`](JoystickState::NEUTRAL) —
/// by the runtime `JoystickThread` according to the staleness / deadman
/// fail-safe policy.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JoystickState {
    /// Left analog stick.
    pub left_stick: JoyStick,
    /// Right analog stick.
    pub right_stick: JoyStick,
    /// Analog triggers.
    pub triggers: JoyTriggers,
    /// Button bitset (see [`button`] for standard indices).
    pub buttons: JoyButtons,
    /// Deadman / enabling switch engaged. When `false`, the input must be
    /// treated as no-command regardless of stick/trigger values.
    pub deadman: bool,
    /// Monotonic sequence number, incremented by the driver on each fresh
    /// read. Lets consumers detect a stalled input even without a clock.
    pub seq: u64,
}

impl JoystickState {
    /// No command: centered sticks, released triggers, no buttons, deadman
    /// released, `seq = 0`.
    pub const NEUTRAL: Self = Self {
        left_stick: JoyStick::CENTER,
        right_stick: JoyStick::CENTER,
        triggers: JoyTriggers::RELEASED,
        buttons: JoyButtons::empty(),
        deadman: false,
        seq: 0,
    };
}

impl Default for JoystickState {
    fn default() -> Self {
        Self::NEUTRAL
    }
}
