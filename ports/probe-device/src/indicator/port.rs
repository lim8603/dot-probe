//! Layer 1 behavioral port: Indicator.
//!
//! Answers the system-level question **"what should the robot display?"**
//!
//! This is the only Layer 1 **output (command) port** — all other Layer 1
//! ports are input (query) ports.
//!
//! Safety, robot-process, and fleet-management code set the mode; drivers
//! (tower lamp controllers, buzzer drivers, display controllers) translate
//! it to hardware.

use super::types::{IndicatorCapability, IndicatorMode};
use crate::device_info::DeviceInfo;

/// Layer 1 behavioral port for indicator output.
///
/// # Contract
///
/// - `set_mode(mode)` sets the desired display mode. The driver translates
///   the semantic mode to hardware-specific output (e.g., `Emergency` →
///   red lamp blinking + continuous buzzer).
/// - `current_mode()` returns the actual hardware display mode, which may
///   differ from the last `set_mode()` during transitions.
/// - `set_mode` takes `&mut self`: the driver belongs to its device thread,
///   which stages the mode for the cycle's next write. Other threads reach the
///   indicator through that thread, so a driver keeps no lock of its own.
///
/// # Capability gating
///
/// | Capability | Gates |
/// |------------|-------|
/// | `LAMP` | Visual indicator output |
/// | `BUZZER` | Audible indicator output |
/// | `DISPLAY` | Text/graphic display output |
pub trait IndicatorPort: DeviceInfo {
    /// Returns the capability flags declared by this driver.
    fn capabilities(&self) -> IndicatorCapability;

    /// Sets the desired display mode.
    ///
    /// The driver translates the semantic [`IndicatorMode`] to
    /// hardware-specific output. Calling with the same mode is idempotent.
    fn set_mode(&mut self, mode: IndicatorMode);

    /// Returns the current display mode as reported by the hardware.
    ///
    /// May differ from the last `set_mode()` during transitions.
    fn current_mode(&self) -> IndicatorMode;
}
