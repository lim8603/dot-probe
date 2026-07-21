//! `ControlProfile` trait — robot model abstraction (ADR-014, ADR-006 §3).
//!
//! A `ControlProfile` is the type-level abstraction of a robot model's plugin
//! set. `ControlRuntime<T: ControlProfile>` (defined elsewhere) uses this to
//! drive a unified state machine + motion control loop + safety logic +
//! device binding for any robot family — mobile, attachment, manipulator.
//!
//! Concrete profile implementations live in `bundles/robot-bundle-{model}/`
//! crates, each binding a specific combination of `Kinematics`, `Scanner`,
//! `Localization`, etc. plugins.
//!
//! Per ADR-013, this trait lives in its own `core/probe-profile/`
//! crate so that it follows the slot-unit rule and external implementers can
//! build custom robot model frameworks.

// ── ProfileFamily ──────────────────────────────────────────────────────

/// Robot model family — high-level classification used for diagnostics,
/// config matching, and runtime dispatch.
///
/// See ADR-006 §3 for the original `ControlRuntime<T>` design.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ProfileFamily {
    /// Mobile robot — kinematics + localization + navigation + perception.
    /// Uses `MobileProfile` bindings (ADR-006 §3).
    Mobile,
    /// Attachment actuator — direct PID control with sensor feedback.
    /// Uses `AttachmentProfile` bindings (ADR-006 §3).
    Attachment,
    /// Manipulator (cooperative robot arm) — joint-space kinematics.
    /// Uses `ManipulatorProfile` bindings (ADR-006 §3).
    Manipulator,
}

// ── ControlProfile trait ───────────────────────────────────────────────

/// Robot model profile — type-level abstraction of a robot's plugin set.
///
/// Each `robot-bundle-{model}/` crate implements this trait by binding
/// concrete plugin types (kinematics, scanner, localization, navigation,
/// perception, etc.) chosen for that robot model. `ControlRuntime<T>` then
/// drives the unified control loop using these bindings.
///
/// # Example
///
/// ```ignore
/// use probe_profile::{ControlProfile, ProfileFamily};
///
/// pub struct WarehouseAgvProfile;
///
/// impl ControlProfile for WarehouseAgvProfile {
///     fn name(&self) -> &str { "warehouse-agv-v1" }
///     fn family(&self) -> ProfileFamily { ProfileFamily::Mobile }
/// }
/// ```
pub trait ControlProfile: Send + Sync + 'static {
    /// Profile name for diagnostics, logging, and config matching.
    ///
    /// Convention: lowercase kebab-case matching the bundle's model
    /// identifier. Example: `"warehouse-agv-v1"`, `"pallet-jack-v2"`.
    fn name(&self) -> &str;

    /// Robot model family — see [`ProfileFamily`].
    fn family(&self) -> ProfileFamily;
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestMobileProfile;
    impl ControlProfile for TestMobileProfile {
        fn name(&self) -> &'static str {
            "test-mobile"
        }
        fn family(&self) -> ProfileFamily {
            ProfileFamily::Mobile
        }
    }

    struct TestAttachmentProfile;
    impl ControlProfile for TestAttachmentProfile {
        fn name(&self) -> &'static str {
            "test-attachment"
        }
        fn family(&self) -> ProfileFamily {
            ProfileFamily::Attachment
        }
    }

    #[test]
    fn mobile_profile() {
        let p = TestMobileProfile;
        assert_eq!(p.name(), "test-mobile");
        assert_eq!(p.family(), ProfileFamily::Mobile);
    }

    #[test]
    fn attachment_profile() {
        let p = TestAttachmentProfile;
        assert_eq!(p.name(), "test-attachment");
        assert_eq!(p.family(), ProfileFamily::Attachment);
    }

    #[test]
    fn family_distinct() {
        assert_ne!(ProfileFamily::Mobile, ProfileFamily::Attachment);
        assert_ne!(ProfileFamily::Attachment, ProfileFamily::Manipulator);
        assert_ne!(ProfileFamily::Mobile, ProfileFamily::Manipulator);
    }

    #[test]
    fn trait_object_safety() {
        let p: Box<dyn ControlProfile> = Box::new(TestMobileProfile);
        assert_eq!(p.name(), "test-mobile");
        assert_eq!(p.family(), ProfileFamily::Mobile);
    }
}
