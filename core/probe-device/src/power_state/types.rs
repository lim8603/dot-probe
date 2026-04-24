//! Types for the Power State port.
//!
//! [`PowerStateCapability`] declares which features a power state driver
//! supports. Consumers check these flags to determine whether `soc()`,
//! `is_charging()`, and `can_operate()` return measured values or
//! conservative defaults.

use std::ops::{BitAnd, BitOr, Not, Sub};

/// Capability flags for a
/// [`PowerStatePort`](super::PowerStatePort) driver.
///
/// | Flag | Gates |
/// |------|-------|
/// | `SOC_REPORTING` | `soc()` returns a measured value |
/// | `CHARGING_DETECTION` | `is_charging()` returns a measured value |
/// | `TEMPERATURE_AWARE` | `can_operate()` factors in thermal state |
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PowerStateCapability(u16);

impl PowerStateCapability {
    /// State-of-charge reporting — `soc()` returns a measured value (not
    /// a conservative default).
    pub const SOC_REPORTING: Self = Self(1 << 0);

    /// Charging detection — `is_charging()` returns a measured value.
    pub const CHARGING_DETECTION: Self = Self(1 << 1);

    /// Temperature-aware operation readiness — `can_operate()` factors in
    /// thermal state (links to TASK-125 thermal safety grade).
    pub const TEMPERATURE_AWARE: Self = Self(1 << 2);

    /// Returns an empty capability set.
    #[must_use]
    pub const fn empty() -> Self {
        Self(0)
    }

    /// Returns the full capability set with all known flags set.
    #[must_use]
    pub const fn all() -> Self {
        Self(Self::SOC_REPORTING.0 | Self::CHARGING_DETECTION.0 | Self::TEMPERATURE_AWARE.0)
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

impl BitOr for PowerStateCapability {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl BitAnd for PowerStateCapability {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

impl Not for PowerStateCapability {
    type Output = Self;
    fn not(self) -> Self {
        Self(!self.0 & Self::all().0)
    }
}

impl Sub for PowerStateCapability {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self(self.0 & !rhs.0)
    }
}
