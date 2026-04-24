//! Layer 1 behavioral port: Position Feedback.
//!
//! Answers the system-level question **"what is the position/angle?"**
//!
//! Sources: absolute encoders (SSI/BiSS), inclinometers, linear encoders.
//!
//! Consumer: attachment position control, tilt monitoring, homing
//! sequencing.

use super::types::PositionFeedbackCapability;
use crate::device_info::DeviceInfo;

/// Layer 1 behavioral port for position/angle feedback.
///
/// # Contract
///
/// - `position()` returns the current scalar value (radians for rotary,
///   meters for linear). The driver documents the unit and axis.
/// - `is_valid()` returns `true` when the position value can be trusted.
///   Returns `false` when the sensor needs homing/initialization
///   ([`HOMING_REQUIRED`](PositionFeedbackCapability::HOMING_REQUIRED))
///   or when the reading is otherwise unreliable.
///
/// # Capability gating
///
/// | Capability | Meaning |
/// |------------|---------|
/// | `ABSOLUTE` | Position valid immediately after power-on |
/// | `MULTI_TURN` | Tracks multiple full rotations |
/// | `HOMING_REQUIRED` | `is_valid()` starts `false` until homed |
pub trait PositionFeedbackPort: DeviceInfo {
    /// Returns the capability flags declared by this driver.
    fn capabilities(&self) -> PositionFeedbackCapability;

    /// Returns the current position value.
    ///
    /// Unit depends on the sensor type: radians for rotary encoders,
    /// meters for linear encoders. The driver documents the convention.
    ///
    /// Only meaningful when [`is_valid()`](PositionFeedbackPort::is_valid)
    /// returns `true`.
    fn position(&self) -> f64;

    /// Returns `true` when the position value can be trusted.
    ///
    /// `false` indicates the sensor needs initialization (homing) or the
    /// reading is otherwise unreliable (e.g., encoder fault).
    fn is_valid(&self) -> bool;
}
