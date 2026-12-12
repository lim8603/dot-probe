//! `FleetInterfacePort` Port Trait, `Capabilities`, and `TaskSpec`.
//!
//! This crate defines the **Port** (Hexagonal Architecture) through which
//! the core domain interacts with robot adapters. Adapter implementations
//! live under `plugins/adapters/interfaces/` (`probe-fleet-interface-stub`,
//! `probe-fleet-interface-vda5050`, `probe-fleet-interface-conduit`).

pub mod adapter;
pub mod counters;
pub mod drive_report;
pub mod equipment;
pub mod error;
pub mod handover;
pub mod link_report;
pub mod policy;
pub mod self_check;
pub mod state;
pub mod system_reset;
pub mod types;

pub use adapter::{CountersReceipt, DispatchReceipt, FleetInterfacePort};
pub use counters::{
    CounterRowKind, CountersAnswer, CountersCommand, CountersTarget, RobotCounters,
};
pub use drive_report::{DriveLimitsReport, LimitSource, ReportedLimit};
pub use equipment::{
    ContactOffset, DockTolerance, DoorFailure, DoorLeftOpen, DoorPass, DoorPlace, EquipmentStep,
    HandshakeCause, HandshakeFailure, PayloadHolder, TransferDirection, TransferPhase,
    dock_refusal,
};
pub use error::AdapterError;
pub use handover::{
    ACCEPTED_CONTRACTS, ALARM_REFUSAL_PREFIX, AnnouncedDrive, AnnouncedLimits, BUSY, BundleNotice,
    CANCELLED, CHARGE_STOPPED, CONTRACT_VERSION, DOORS_CONTRACT, DeviationLimits, DriveSettings,
    EMERGENCY_STOP, FAULT, HANDSHAKE, HandoverReport, INITIALIZING, InitCurrent, InitRobot,
    Kinematics, LAYOUT_MISMATCH, LINK_CONTRACT, LayoutRef, LayoutSlot, NO_HANDOVER, NOT_AUTOMATIC,
    PATH_DROPPED, PATH_FAILED, PATH_REFUSED, REJOIN_CONTRACT, REJOIN_MAX_OFF_AXIS_RAD,
    REJOIN_NEEDS_TURN, REJOIN_OUT_OF_REACH, REJOIN_REACH_M, ROUTE_WINDOW_CONTRACT, ReclaimAction,
    ReclaimVerdict, RobotAnnounce, RobotSettings, SPEED_CAP_CONTRACT, SyncOrder, SyncRobot,
    SyncScope, alarm_refusal,
};
pub use link_report::{LinkMedium, LinkSample};
pub use self_check::{CheckItem, CheckOccasion, CheckStep, CheckStepState, SelfCheck};
pub use state::{
    AlarmCategory, AlarmGrade, AlarmRecovery, EmergencyStopRelease, ReportedAlarm, RobotFaultState,
    RobotModeState, RobotRunState, RobotStateUpdated, RobotTaskEvent, SpeedCapHeld,
};
pub use system_reset::{SystemResetRefusal, SystemResetRefusalReason};
pub use types::{
    AdapterAck, Capabilities, CapabilityId, HOST_EXTRA_KEY, Interrupt, LoadAboard, TaskBinding,
    TaskSpec, capability,
};
