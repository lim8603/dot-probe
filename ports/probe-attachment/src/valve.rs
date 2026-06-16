//! Proportional valve controller Port (Layer 2 actuator).
//!
//! The low-level actuator behind a Direct-control hydraulic attachment (e.g. a
//! hydraulic [`LiftPort`](crate::LiftPort) implementation). A proportional
//! valve is driven by a solenoid **current** that maps to a flow/opening
//! setpoint; pressure and current feedback monitor the actuation. CAN-based
//! drivers (e.g. HAWE) live under `plugins/devices/attachments/`.
//!
//! This is ADR-012 **Layer 2** (hardware detail): it is *used inside* an
//! attachment driver, not exposed to the fleet/teleop layers, which see only
//! the Layer-1 behavioural [`LiftPort`].

use std::ops::{BitAnd, BitOr};

use probe_device::{DeviceInfo, SensorHealth, SensorStatus};

use crate::types::AttachmentError;

/// Capability flags for a [`ValveControllerPort`] driver.
///
/// | Flag | Meaning |
/// |------|---------|
/// | `CURRENT_FEEDBACK` | Reports measured solenoid current |
/// | `PRESSURE_FEEDBACK` | Reports measured hydraulic pressure |
/// | `BIDIRECTIONAL` | Accepts signed setpoints (`[-1, 1]`) for two directions |
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ValveControllerCapability(u8);

impl ValveControllerCapability {
    /// Measured solenoid current feedback available.
    pub const CURRENT_FEEDBACK: Self = Self(1 << 0);
    /// Measured hydraulic pressure feedback available.
    pub const PRESSURE_FEEDBACK: Self = Self(1 << 1);
    /// Accepts signed setpoints (`[-1, 1]`) — drives two directions from one
    /// port. Without it, setpoints are unipolar `[0, 1]`.
    pub const BIDIRECTIONAL: Self = Self(1 << 2);

    /// Empty capability set.
    #[must_use]
    pub const fn empty() -> Self {
        Self(0)
    }
    /// Full capability set.
    #[must_use]
    pub const fn all() -> Self {
        Self(Self::CURRENT_FEEDBACK.0 | Self::PRESSURE_FEEDBACK.0 | Self::BIDIRECTIONAL.0)
    }
    /// Returns `true` if `self` contains all flags in `other`.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }
    /// Raw bits.
    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }
}

impl BitOr for ValveControllerCapability {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}
impl BitAnd for ValveControllerCapability {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

/// Proportional valve controller (Layer 2 actuator).
pub trait ValveControllerPort: DeviceInfo {
    /// Declared capabilities.
    fn capabilities(&self) -> ValveControllerCapability;

    /// Commands a proportional setpoint. Unipolar `[0, 1]` for opening, or
    /// signed `[-1, 1]` when [`BIDIRECTIONAL`](ValveControllerCapability::BIDIRECTIONAL)
    /// (sign selects direction). The driver maps this onto the solenoid
    /// current range.
    ///
    /// # Errors
    /// Returns [`AttachmentError::OutOfRange`] for a non-finite setpoint, or
    /// [`AttachmentError`] on a hardware fault. Finite values outside the
    /// valid range are clamped, not rejected.
    fn set_setpoint(&mut self, setpoint: f64) -> Result<(), AttachmentError>;

    /// The last commanded setpoint (clamped to the valid range).
    fn setpoint(&self) -> f64;

    /// Measured solenoid current in amperes, when
    /// [`CURRENT_FEEDBACK`](ValveControllerCapability::CURRENT_FEEDBACK) is
    /// supported; otherwise `None`.
    fn measured_current_a(&self) -> Option<f64>;

    /// Measured hydraulic pressure in bar, when
    /// [`PRESSURE_FEEDBACK`](ValveControllerCapability::PRESSURE_FEEDBACK) is
    /// supported; otherwise `None`.
    fn pressure_bar(&self) -> Option<f64>;
}

/// Test stub for [`ValveControllerPort`].
#[derive(Debug)]
pub struct StubValveController {
    id: String,
    capabilities: ValveControllerCapability,
    setpoint: f64,
    current_a: f64,
    pressure_bar: f64,
    faulted: bool,
}

impl StubValveController {
    /// New closed valve, zero feedback.
    #[must_use]
    pub fn new(id: impl Into<String>, capabilities: ValveControllerCapability) -> Self {
        Self {
            id: id.into(),
            capabilities,
            setpoint: 0.0,
            current_a: 0.0,
            pressure_bar: 0.0,
            faulted: false,
        }
    }

    /// Injects feedback values (test helper).
    pub fn set_feedback(&mut self, current_a: f64, pressure_bar: f64) {
        self.current_a = current_a;
        self.pressure_bar = pressure_bar;
    }

    /// Forces commands to fail with a hardware fault (test helper).
    pub fn set_faulted(&mut self, faulted: bool) {
        self.faulted = faulted;
    }

    /// The lower bound of the valid setpoint range for this stub.
    fn min_setpoint(&self) -> f64 {
        if self
            .capabilities
            .contains(ValveControllerCapability::BIDIRECTIONAL)
        {
            -1.0
        } else {
            0.0
        }
    }
}

impl DeviceInfo for StubValveController {
    fn device_id(&self) -> &str {
        &self.id
    }
    fn update_rate_hz(&self) -> f64 {
        100.0
    }
    fn health(&self) -> SensorHealth {
        SensorHealth {
            status: if self.faulted {
                SensorStatus::Error
            } else {
                SensorStatus::Ok
            },
            last_update_ms: 0,
            error_count: 0,
        }
    }
}

impl ValveControllerPort for StubValveController {
    fn capabilities(&self) -> ValveControllerCapability {
        self.capabilities
    }
    fn set_setpoint(&mut self, setpoint: f64) -> Result<(), AttachmentError> {
        if !setpoint.is_finite() {
            return Err(AttachmentError::OutOfRange);
        }
        if self.faulted {
            return Err(AttachmentError::Hardware("valve fault".into()));
        }
        self.setpoint = setpoint.clamp(self.min_setpoint(), 1.0);
        Ok(())
    }
    fn setpoint(&self) -> f64 {
        self.setpoint
    }
    fn measured_current_a(&self) -> Option<f64> {
        if self
            .capabilities
            .contains(ValveControllerCapability::CURRENT_FEEDBACK)
        {
            Some(self.current_a)
        } else {
            None
        }
    }
    fn pressure_bar(&self) -> Option<f64> {
        if self
            .capabilities
            .contains(ValveControllerCapability::PRESSURE_FEEDBACK)
        {
            Some(self.pressure_bar)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capability_ops() {
        let caps = ValveControllerCapability::CURRENT_FEEDBACK
            | ValveControllerCapability::PRESSURE_FEEDBACK;
        assert!(caps.contains(ValveControllerCapability::CURRENT_FEEDBACK));
        assert!(!caps.contains(ValveControllerCapability::BIDIRECTIONAL));
    }

    #[test]
    #[allow(clippy::float_cmp)]
    // RATIONALE: literal pass-through / clamp to exact bounds — setpoint is
    // stored verbatim or clamped to an exact `0.0`/`1.0`/`-1.0` boundary.
    fn unipolar_setpoint_clamps_to_0_1() {
        let mut v = StubValveController::new("valve-1", ValveControllerCapability::empty());
        v.set_setpoint(0.5).unwrap();
        assert_eq!(v.setpoint(), 0.5);
        v.set_setpoint(2.0).unwrap();
        assert_eq!(v.setpoint(), 1.0);
        v.set_setpoint(-0.5).unwrap(); // unipolar -> clamps to 0
        assert_eq!(v.setpoint(), 0.0);
    }

    #[test]
    #[allow(clippy::float_cmp)]
    // RATIONALE: clamp to exact bidirectional bound `-1.0`.
    fn bidirectional_setpoint_allows_negative() {
        let mut v = StubValveController::new("valve-1", ValveControllerCapability::BIDIRECTIONAL);
        v.set_setpoint(-0.5).unwrap();
        assert_eq!(v.setpoint(), -0.5);
        v.set_setpoint(-2.0).unwrap();
        assert_eq!(v.setpoint(), -1.0);
    }

    #[test]
    fn non_finite_setpoint_rejected() {
        let mut v = StubValveController::new("valve-1", ValveControllerCapability::all());
        assert_eq!(v.set_setpoint(f64::NAN), Err(AttachmentError::OutOfRange));
        assert_eq!(
            v.set_setpoint(f64::INFINITY),
            Err(AttachmentError::OutOfRange)
        );
    }

    #[test]
    fn feedback_gated_by_capability() {
        let mut none = StubValveController::new("v", ValveControllerCapability::empty());
        none.set_feedback(1.2, 50.0);
        assert_eq!(none.measured_current_a(), None);
        assert_eq!(none.pressure_bar(), None);

        let mut full = StubValveController::new("v", ValveControllerCapability::all());
        full.set_feedback(1.2, 50.0);
        assert_eq!(full.measured_current_a(), Some(1.2));
        assert_eq!(full.pressure_bar(), Some(50.0));
    }

    #[test]
    fn fault_blocks_command_and_marks_health() {
        let mut v = StubValveController::new("valve-1", ValveControllerCapability::all());
        v.set_faulted(true);
        assert!(matches!(
            v.set_setpoint(0.5),
            Err(AttachmentError::Hardware(_))
        ));
        assert_eq!(v.health().status, SensorStatus::Error);
    }
}
