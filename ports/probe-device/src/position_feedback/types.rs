//! Types for the Position Feedback port.
//!
//! [`PositionFeedbackCapability`] declares which features a position
//! feedback driver supports.

use std::ops::{BitAnd, BitOr, Not, Sub};

/// Capability flags for a
/// [`PositionFeedbackPort`](super::PositionFeedbackPort) driver.
///
/// | Flag | Meaning |
/// |------|---------|
/// | `ABSOLUTE` | Absolute position (valid immediately after power-on) |
/// | `MULTI_TURN` | Multi-turn rotation counting |
/// | `HOMING_REQUIRED` | Requires homing before `is_valid()` returns `true` |
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PositionFeedbackCapability(u16);

impl PositionFeedbackCapability {
    /// Absolute position sensor — valid immediately after power-on
    /// (vs. incremental which needs a reference).
    pub const ABSOLUTE: Self = Self(1 << 0);

    /// Multi-turn rotation counting (more than one full revolution).
    pub const MULTI_TURN: Self = Self(1 << 1);

    /// Homing/initialization required before `is_valid()` returns `true`.
    pub const HOMING_REQUIRED: Self = Self(1 << 2);

    /// Returns an empty capability set.
    #[must_use]
    pub const fn empty() -> Self {
        Self(0)
    }

    /// Returns the full capability set with all known flags set.
    #[must_use]
    pub const fn all() -> Self {
        Self(Self::ABSOLUTE.0 | Self::MULTI_TURN.0 | Self::HOMING_REQUIRED.0)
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

impl BitOr for PositionFeedbackCapability {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl BitAnd for PositionFeedbackCapability {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

impl Not for PositionFeedbackCapability {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0 & Self::all().0)
    }
}

impl Sub for PositionFeedbackCapability {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self(self.0 & !rhs.0)
    }
}
