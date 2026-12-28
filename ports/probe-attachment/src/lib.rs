//! Attachment Port trait contracts. See ADR-006 §1.3 and ADR-016.
//!
//! Attachments are sub-systems mounted on a mobile base: conveyors, lifts and
//! forks, grippers, cooperative manipulators. They are a distinct domain from
//! sensor and actuator *devices* ([`probe_device`]): each has its own lifecycle
//! ([`AttachmentState`]), and Direct-control attachments run under their own
//! sub-runtime (`AttachmentRuntime` in `probe-runtime`).
//!
//! # Layering
//!
//! ```text
//! AttachmentPort           (common: type / state / control_mode / cancel)
//!   ├── LiftPort           (up / down + is_up_complete / is_down_complete)
//!   ├── ConveyorPort       (forward / reverse + is_loaded)
//!   ├── GripperPort        (grip / release + is_gripped / is_released)
//!   └── ManipulatorPort    (run_program; Command control only, no joint surface yet)
//!
//! ValveControllerPort      (Layer 2 actuator used inside a Direct-control driver)
//! ```
//!
//! Each Port inherits [`probe_device::DeviceInfo`] for identity and health. The
//! `is_*` query methods are the **safety interlock signals** consumed by teleop
//! and autonomy before allowing the robot to drive (ISO 3691-4 / 12100).
//! Concrete hardware drivers live under `plugins/devices/attachments/`; this
//! crate holds contracts and stubs only.

pub mod attachment;
pub mod conveyor;
pub mod gripper;
pub mod lift;
pub mod manipulator;
pub mod types;
pub mod valve;

pub use attachment::AttachmentPort;
pub use conveyor::{ConveyorCapability, ConveyorMotion, ConveyorPort, StubConveyor};
pub use gripper::{GripMotion, GripperCapability, GripperPort, StubGripper};
pub use lift::{LiftCapability, LiftMotion, LiftPort, StubLift};
pub use manipulator::{ManipulatorCapability, ManipulatorPort, StubManipulator};
pub use types::{AttachmentError, AttachmentState, AttachmentType, ControlMode};
pub use valve::{StubValveController, ValveControllerCapability, ValveControllerPort};
