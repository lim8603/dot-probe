//! IMU data types — capability flags + raw reading.
//!
//! TASK-081C (MS-010 Phase 1): extracted from the monolithic
//! `sensor.rs` into the `imu/` slot module to match the four-file
//! slot layout used by BMS / Contactor / Brake.

use crate::error::ValidationError;

/// IMU hardware capability flags.
///
/// Algorithms check capabilities at initialization to verify required
/// data is available. Use bitwise OR to combine: `GYROSCOPE | ACCELEROMETER`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ImuCapability(u8);

impl ImuCapability {
    /// 3-axis angular velocity (rad/s).
    pub const GYROSCOPE: Self = Self(0b0000_0001);
    /// 3-axis linear acceleration (m/s²).
    pub const ACCELEROMETER: Self = Self(0b0000_0010);
    /// 3-axis magnetic field (Tesla).
    pub const MAGNETOMETER: Self = Self(0b0000_0100);
    /// Fused orientation quaternion (AHRS output).
    pub const ORIENTATION: Self = Self(0b0000_1000);

    /// No capabilities.
    #[must_use]
    pub const fn empty() -> Self {
        Self(0)
    }

    /// All capabilities.
    #[must_use]
    pub const fn all() -> Self {
        Self(0b0000_1111)
    }

    /// Combine two capability sets.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Check if all bits in `other` are present in `self`.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    /// Check if any bits in `other` are present in `self`.
    #[must_use]
    pub const fn intersects(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }

    /// Raw bits value.
    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }
}

impl std::ops::BitOr for ImuCapability {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        self.union(rhs)
    }
}

impl std::ops::BitAnd for ImuCapability {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

impl std::ops::Not for ImuCapability {
    type Output = Self;
    /// Bitwise complement across the declared capability bits (not the
    /// full `u8`) — only flags defined in [`ImuCapability::all`] can flip.
    /// This avoids unused high bits leaking into equality comparisons.
    fn not(self) -> Self {
        Self((!self.0) & Self::all().0)
    }
}

impl std::ops::Sub for ImuCapability {
    type Output = Self;
    /// Set difference: `self − rhs = self ∩ ¬rhs`. Reads naturally at
    /// call sites: `ImuCapability::all() - ImuCapability::MAGNETOMETER`.
    fn sub(self, rhs: Self) -> Self {
        Self(self.0 & !rhs.0)
    }
}

/// IMU measurement — all fields are `Option` gated by [`ImuCapability`].
///
/// Drivers provide calibrated SI-unit data. Bias/scale compensation
/// is the driver's responsibility, not the consumer's.
///
/// # Capability contract
///
/// Every capability advertised by [`ImuPort::capabilities`] MUST correspond to
/// `Some(_)` on every reading. Consumers rely on this invariant: code like
/// `reading.angular_velocity.unwrap()` after checking `capabilities().contains(GYROSCOPE)`
/// must never panic. Use [`validate_for_capabilities`](Self::validate_for_capabilities)
/// on the driver side before publishing.
///
/// [`ImuPort::capabilities`]: crate::imu::ImuPort::capabilities
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImuData {
    /// 3-axis angular velocity in rad/s [`roll_rate`, `pitch_rate`, `yaw_rate`].
    pub angular_velocity: Option<[f64; 3]>,
    /// 3-axis linear acceleration in m/s² [ax, ay, az].
    pub linear_acceleration: Option<[f64; 3]>,
    /// 3-axis magnetic field in Tesla [mx, my, mz].
    pub magnetic_field: Option<[f64; 3]>,
    /// Fused orientation quaternion [w, x, y, z] (AHRS/INS output).
    pub orientation: Option<[f64; 4]>,
    /// Monotonic timestamp in milliseconds.
    pub timestamp_ms: u64,
}

impl ImuData {
    /// Verify that every field declared by `capabilities` is `Some`.
    ///
    /// Returns the first missing field as a [`ValidationError::MissingCapabilityField`].
    /// Fields NOT declared in `capabilities` are ignored regardless of whether
    /// they are `Some` or `None`.
    ///
    /// # Errors
    ///
    /// Returns [`ValidationError::MissingCapabilityField`] for the first
    /// capability flag whose corresponding optional field is `None`.
    pub fn validate_for_capabilities(
        &self,
        capabilities: ImuCapability,
    ) -> Result<(), ValidationError> {
        if capabilities.contains(ImuCapability::GYROSCOPE) && self.angular_velocity.is_none() {
            return Err(ValidationError::MissingCapabilityField {
                capability: "GYROSCOPE",
                field: "angular_velocity",
            });
        }
        if capabilities.contains(ImuCapability::ACCELEROMETER) && self.linear_acceleration.is_none()
        {
            return Err(ValidationError::MissingCapabilityField {
                capability: "ACCELEROMETER",
                field: "linear_acceleration",
            });
        }
        if capabilities.contains(ImuCapability::MAGNETOMETER) && self.magnetic_field.is_none() {
            return Err(ValidationError::MissingCapabilityField {
                capability: "MAGNETOMETER",
                field: "magnetic_field",
            });
        }
        if capabilities.contains(ImuCapability::ORIENTATION) && self.orientation.is_none() {
            return Err(ValidationError::MissingCapabilityField {
                capability: "ORIENTATION",
                field: "orientation",
            });
        }
        Ok(())
    }
}
