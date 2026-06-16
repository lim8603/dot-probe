//! Types for the Joystick port.
//!
//! [`JoystickState`] is the Copy snapshot of a manual-control input read:
//! analog [`JoyAxes`], a [`JoyButtons`] bitset, the deadman/enabling
//! switch, and a monotonic sequence number for liveness detection.
//! [`JoystickCapability`] declares which features a driver supports.

use std::ops::{BitAnd, BitOr, Not, Sub};

/// Analog joystick axes, each normalized to `[-1.0, 1.0]`.
///
/// Fixed-field (not a `Vec`) so the whole state stays `Copy` and cheap to
/// publish on the RT hot path. The driver maps its physical sticks onto
/// these four logical axes.
///
/// | Axis | Meaning (mobile base) | Sign convention |
/// |------|-----------------------|-----------------|
/// | `longitudinal` | forward / reverse drive | `+` forward |
/// | `lateral` | strafe (omni/mecanum) | `+` left |
/// | `yaw` | rotate in place | `+` counter-clockwise |
/// | `throttle` | speed scaling / lift rate | `+` up / faster |
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JoyAxes {
    /// Forward / reverse drive command, `[-1, 1]` (`+` forward).
    pub longitudinal: f64,
    /// Lateral strafe command, `[-1, 1]` (`+` left).
    pub lateral: f64,
    /// Yaw rotation command, `[-1, 1]` (`+` counter-clockwise).
    pub yaw: f64,
    /// Throttle / speed-scaling command, `[-1, 1]` (`+` faster).
    pub throttle: f64,
}

impl JoyAxes {
    /// All axes centered (no command).
    pub const NEUTRAL: Self = Self {
        longitudinal: 0.0,
        lateral: 0.0,
        yaw: 0.0,
        throttle: 0.0,
    };

    /// Builds axes from raw values, sanitizing each into `[-1, 1]`.
    ///
    /// `NaN` / infinite inputs collapse to `0.0` (neutral) — a fail-safe
    /// so a glitched analog reading can never command full deflection.
    #[must_use]
    pub fn sanitized(longitudinal: f64, lateral: f64, yaw: f64, throttle: f64) -> Self {
        Self {
            longitudinal: sanitize_axis(longitudinal),
            lateral: sanitize_axis(lateral),
            yaw: sanitize_axis(yaw),
            throttle: sanitize_axis(throttle),
        }
    }
}

impl Default for JoyAxes {
    fn default() -> Self {
        Self::NEUTRAL
    }
}

/// Clamp one axis to `[-1, 1]`, mapping `NaN` / infinite to `0.0`.
fn sanitize_axis(v: f64) -> f64 {
    if v.is_nan() || v.is_infinite() {
        0.0
    } else {
        v.clamp(-1.0, 1.0)
    }
}

/// Bitset of joystick button states (pressed = bit set).
///
/// Button meaning is device-specific, so this is an opaque 32-bit set
/// indexed `0..32` rather than a fixed enum. Consumers that care about a
/// particular button agree on its index with the driver out-of-band.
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
    /// Indices `>= 32` always return `false`.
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
/// | `ANALOG_AXES` | Reports continuous `[-1, 1]` axes (vs. digital only) |
/// | `THROTTLE` | Has a dedicated throttle / speed-scaling axis |
/// | `DEADMAN` | Has a hardware deadman / enabling switch |
/// | `FORCE_FEEDBACK` | Supports force-feedback output (not used yet) |
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct JoystickCapability(u16);

impl JoystickCapability {
    /// Continuous analog axes (vs. digital D-pad only).
    pub const ANALOG_AXES: Self = Self(1 << 0);

    /// Dedicated throttle / speed-scaling axis present.
    pub const THROTTLE: Self = Self(1 << 1);

    /// Hardware deadman / enabling switch present.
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
        Self(Self::ANALOG_AXES.0 | Self::THROTTLE.0 | Self::DEADMAN.0 | Self::FORCE_FEEDBACK.0)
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
    /// Analog axis commands.
    pub axes: JoyAxes,
    /// Button bitset.
    pub buttons: JoyButtons,
    /// Deadman / enabling switch engaged. When `false`, the input must be
    /// treated as no-command regardless of axis values.
    pub deadman: bool,
    /// Monotonic sequence number, incremented by the driver on each fresh
    /// read. Lets consumers detect a stalled input even without a clock.
    pub seq: u64,
}

impl JoystickState {
    /// No command: centered axes, no buttons, deadman released, `seq = 0`.
    pub const NEUTRAL: Self = Self {
        axes: JoyAxes::NEUTRAL,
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
