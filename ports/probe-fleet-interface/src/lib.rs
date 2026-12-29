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
pub mod pair_settings;
pub mod policy;
pub mod pose;
pub mod robot_settings;
pub mod scan;
pub mod self_check;
pub mod state;
pub mod stop;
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
    ALARM_REFUSAL_PREFIX, AnnouncedDrive, AnnouncedLimits, BUSY, BundleNotice, CANCELLED,
    CHARGE_ENDED, CHARGE_STOPPED, CONTRACT_VERSION, DRIVE_SETTINGS_REFUSED, DeviationLimits,
    DriveSettings, EMERGENCY_STOP, FAULT, HANDSHAKE, HandoverReport, INITIALIZING, InitCurrent,
    InitRobot, Kinematics, LAYOUT_MISMATCH, LayoutRef, LayoutSlot, NO_HANDOVER, NOT_AUTOMATIC,
    PATH_DROPPED, PATH_FAILED, PATH_REFUSED, REJOIN_MAX_OFF_AXIS_RAD, REJOIN_NEEDS_TURN,
    REJOIN_OUT_OF_REACH, REJOIN_REACH_M, ROUTE_DIFFERS, ROUTE_UNKNOWN, ReclaimAction,
    ReclaimVerdict, RobotAnnounce, RobotSettings, SyncOrder, SyncRobot, SyncScope, TAKEN_OVER,
    alarm_refusal, route_hash,
};
pub use link_report::{LinkMedium, LinkSample};
pub use pose::{PoseAnswer, PoseGiven, PoseOff, PoseReceipt, PoseRefusal, PoseRefused};
pub use robot_settings::{
    ModelSettings, RobotSettingsReport, SettingRefused, SettingWait, SettingWaiting,
};
pub use scan::{
    MAX_PAYLOAD_ID_CHARS, ScanMoment, ScanReport, ScanRequest, ScanSource, payload_identifier,
};
pub use self_check::{CheckItem, CheckOccasion, CheckStep, CheckStepState, SelfCheck};
pub use state::{
    AlarmCategory, AlarmGrade, AlarmRecovery, EmergencyStopRelease, HeldRoute, HeldRouteReport,
    ReleaseHeld, ReportedAlarm, RobotFaultState, RobotModeState, RobotRunState, RobotStateUpdated,
    RobotTaskEvent, SlotLoad, SpeedCapHeld,
};
pub use stop::{ReleaseAnswer, ReleaseReceipt, StopKeeps};
pub use system_reset::{SystemResetRefusal, SystemResetRefusalReason};
pub use types::{
    AboardPayload, AdapterAck, Capabilities, CapabilityId, HOST_EXTRA_KEY, Interrupt, LoadAboard,
    SlotsAboard, TaskBinding, TaskSpec, capability,
};
