//! The handover between a fleet and a robot: what the robot announces about
//! itself, what the fleet hands it for that boot, and what changes while it runs.
//! See ADR-088.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// The reason a robot refuses a dispatch planned on a layout other than the one
/// it has switched on, or naming a route node its layout lacks (ADR-087).
pub const LAYOUT_MISMATCH: &str = "layout_mismatch";

/// A layout bundle by name: the map it draws and the SHA-256 (hex) of its bytes.
/// See ADR-087.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutRef {
    pub map: String,
    pub hash: String,
}

/// A layout slot as the robot reports it: the slot is reported, and `layout` is
/// `None` when the robot has nothing there. An unreported slot is `None` one level
/// up, so "not told" never reads as "none".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LayoutSlot {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<LayoutRef>,
}

/// Where to fetch a bundle and what it must hash to. See ADR-087.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BundleNotice {
    /// What the bundle is: `layout`.
    pub kind: String,
    pub map: String,
    /// SHA-256 of the bytes, hex.
    pub hash: String,
    /// Bytes.
    pub size: u64,
    pub url: String,
}

/// What a robot tells about itself whenever it connects and after it boots: the
/// facts that do not change while it runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RobotAnnounce {
    pub robot_id: Uuid,
    /// A new value each boot.
    pub boot_id: String,
    pub software_version: String,
    /// The conduit contract version it speaks.
    pub contract_version: u32,
    pub model: String,
    /// What is actually fitted.
    pub capabilities: Vec<String>,
    /// Its wall clock when it announced, Unix ms, UTC.
    pub announced_at_ms: i64,
}

/// What becomes of a task a robot said it holds when it came back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReclaimAction {
    /// Carry on.
    Continue,
    /// Drop it.
    Cancel,
    /// Stand still: a person decides, the payload may be aboard.
    Hold,
}

/// The fleet's word on one task a robot holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReclaimVerdict {
    pub task_id: Uuid,
    pub action: ReclaimAction,
}

/// The fleet's handover for one boot of a robot. The robot takes the one whose
/// `boot_id` is its own and reports that boot back in its state frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InitRobot {
    pub robot_id: Uuid,
    pub boot_id: String,
    /// The fleet run that answers; it changes when the fleet restarts or its
    /// standby takes over.
    pub fleet_epoch: String,
    pub reclaim: Vec<ReclaimVerdict>,
    /// The layout to switch on once the robot holds no work.
    pub layout_current: Option<BundleNotice>,
    /// A layout to fetch and verify, not to switch on yet.
    pub layout_next: Option<BundleNotice>,
    /// The fleet's emergency stop latch stands.
    pub emergency_stop: bool,
    /// The fleet holds the robot for traffic.
    pub paused: bool,
    /// The fleet's wall clock, Unix ms, UTC.
    pub fleet_clock_ms: i64,
    /// Why the fleet gives the robot no work, as reason codes; empty = ready.
    pub not_ready: Vec<String>,
}

/// One scope of what changes while a robot runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "scope", rename_all = "snake_case")]
pub enum SyncScope {
    Layout {
        current: Option<BundleNotice>,
        next: Option<BundleNotice>,
    },
}

/// One scope, whole. The same hash as the last one of the scope = nothing to do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncRobot {
    pub robot_id: Uuid,
    pub hash: String,
    pub scope: SyncScope,
}

/// The robot's side of the handover as its state frame reports it. Every field is
/// `None` on a robot that does not report it: one that does not announce itself.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct HandoverReport {
    /// This boot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boot_id: Option<String>,
    /// The boot of the last handover the robot took; equal to `boot_id` once this
    /// boot's handover is in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handover_boot_id: Option<String>,
    /// Its wall clock, Unix ms, UTC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wall_clock_ms: Option<i64>,
    /// The local offset from UTC it uses now, seconds east.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub utc_offset_s: Option<i32>,
    /// The layout switched on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_active: Option<LayoutSlot>,
    /// The layout received and verified, not switched on yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_ready: Option<LayoutSlot>,
}
