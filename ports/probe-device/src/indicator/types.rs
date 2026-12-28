//! Types for the Indicator port.
//!
//! [`IndicatorMode`] represents a semantic display state that consumers
//! set and drivers translate to hardware (tower lamp colors, buzzer
//! patterns, display messages, etc.).
//!
//! [`IndicatorCapability`] declares which output hardware a driver supports.

use std::fmt;
use std::ops::{BitAnd, BitOr, Not, Sub};

// ── IndicatorMode ──────────────────────────────────────────

/// Semantic display mode for indicators (tower lamps, buzzers, displays).
///
/// Consumers set the desired mode via
/// [`IndicatorPort::set_mode`](super::IndicatorPort::set_mode).
/// Drivers translate to hardware-specific output (e.g., `Warning` →
/// amber lamp blinking + short buzzer).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IndicatorMode {
    /// All indicators off.
    Off,
    /// Normal idle — ready for tasks.
    Idle,
    /// Task in progress.
    Active,
    /// Caution — reduced speed, obstacle nearby, etc.
    Warning,
    /// Fault detected — requires attention.
    Error,
    /// Emergency stop active.
    Emergency,
    /// Charging in progress.
    Charging,
    /// The robot is about to drive off after a long standstill: the warning that
    /// holds it still for a moment first.
    StartWarning,
    /// The reset button has been held past the long press: letting it go now asks for
    /// a system reset.
    ResetArmed,
    /// A system reset asked for at the robot was refused.
    ResetRefused,
    /// Application-defined mode (0–255).
    Custom(u8),
}

impl fmt::Display for IndicatorMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Off => write!(f, "Off"),
            Self::Idle => write!(f, "Idle"),
            Self::Active => write!(f, "Active"),
            Self::Warning => write!(f, "Warning"),
            Self::Error => write!(f, "Error"),
            Self::Emergency => write!(f, "Emergency"),
            Self::Charging => write!(f, "Charging"),
            Self::StartWarning => write!(f, "StartWarning"),
            Self::ResetArmed => write!(f, "ResetArmed"),
            Self::ResetRefused => write!(f, "ResetRefused"),
            Self::Custom(idx) => write!(f, "Custom({idx})"),
        }
    }
}

// ── IndicatorCapability ────────────────────────────────────

/// Capability flags for an
/// [`IndicatorPort`](super::IndicatorPort) driver.
///
/// Declares which output hardware types the device supports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IndicatorCapability(u16);

impl IndicatorCapability {
    /// Tower lamp / signal light.
    pub const LAMP: Self = Self(1 << 0);

    /// Buzzer / audible alarm.
    pub const BUZZER: Self = Self(1 << 1);

    /// Text/graphic display.
    pub const DISPLAY: Self = Self(1 << 2);

    /// Returns an empty capability set.
    #[must_use]
    pub const fn empty() -> Self {
        Self(0)
    }

    /// Returns the full capability set with all known flags set.
    #[must_use]
    pub const fn all() -> Self {
        Self(Self::LAMP.0 | Self::BUZZER.0 | Self::DISPLAY.0)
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

impl BitOr for IndicatorCapability {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl BitAnd for IndicatorCapability {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

impl Not for IndicatorCapability {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0 & Self::all().0)
    }
}

impl Sub for IndicatorCapability {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self(self.0 & !rhs.0)
    }
}
