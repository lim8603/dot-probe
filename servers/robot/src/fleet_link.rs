//! The robot's link to its fleet over conduit: what the robot announces about
//! itself, what its state frame reports, and the handover it takes.
//!
//! [`Link`] holds the decisions and does no I/O, so a test drives it with plain
//! messages; [`mqtt`] carries them over the fleet's broker.
//!
//! On every connection the robot announces this boot and reports its state. The
//! fleet answers each announcement with the whole handover for the boot it
//! names; the robot takes only the one for its own boot and reports that boot
//! back, which is how the fleet knows the handover arrived. Updates while the
//! robot runs are taken only from the fleet run of that handover and above the
//! generation the robot holds, by [`SyncOrder`]. See ADR-088.
//!
//! The state frame reports what holds, never a default: a fleet reads a mode,
//! battery or localization the frame leaves out as automatic, full and found.

pub mod mqtt;

use probe_fleet_interface::handover::SyncOrder;
use probe_fleet_interface_conduit::{CONTRACT_VERSION, init_from_pb, load_to_pb, pb, sync_from_pb};
use probe_robot::types::Pose;
use probe_robot::{ActiveAlarms, AlarmGrade, AlarmTable, RobotModeState};
use probe_runtime::control_thread::DutySample;
use probe_world::BundleRef;
use uuid::Uuid;

use crate::boot::Boot;
use crate::layout_store::LayoutStore;

/// Who the robot is to its fleet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    /// The robot's id in the fleet's roster; its broker tenant and topics follow
    /// from it.
    pub robot_id: Uuid,
    /// The robot model's name.
    pub model: String,
    /// What is actually fitted, by the fleet's capability names.
    pub capabilities: Vec<String>,
}

/// What the robot senses for one state frame.
#[derive(Debug, Clone, Copy)]
pub struct Observed<'a> {
    pub pose: Pose,
    pub duty: DutySample,
    pub alarms: &'a ActiveAlarms,
    /// The robot's own load sensor, or `None` when it has none.
    pub load: Option<bool>,
}

/// What became of a handover the fleet sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Handover {
    /// The handover of this boot, now taken.
    Taken,
    /// One for another boot of the robot: an old one, left.
    OtherBoot,
    /// One the robot cannot read, left.
    Unreadable(String),
}

/// The robot's side of the conversation with its fleet. See the module
/// documentation.
#[derive(Debug)]
pub struct Link {
    identity: Identity,
    boot: Boot,
    table: AlarmTable,
    /// The boot of the last handover taken.
    handover_boot: Option<String>,
    sync_order: SyncOrder,
    layouts: LayoutStore,
}

impl Link {
    /// The link of `identity` for this `boot`, grading alarms by `table`.
    #[must_use]
    pub fn new(identity: Identity, boot: Boot, table: AlarmTable) -> Self {
        Self {
            identity,
            boot,
            table,
            handover_boot: None,
            sync_order: SyncOrder::default(),
            layouts: LayoutStore::new(),
        }
    }

    #[must_use]
    pub fn robot_id(&self) -> Uuid {
        self.identity.robot_id
    }

    /// This boot, announced at `wall_ms` (Unix ms, UTC).
    #[must_use]
    pub fn announcement(&self, wall_ms: i64) -> pb::RobotAnnounce {
        pb::RobotAnnounce {
            robot_id: self.identity.robot_id.to_string(),
            boot_id: self.boot.id.to_string(),
            software_version: env!("CARGO_PKG_VERSION").to_owned(),
            contract_version: CONTRACT_VERSION,
            model: self.identity.model.clone(),
            capabilities: self.identity.capabilities.clone(),
            announced_at_ms: wall_ms,
        }
    }

    /// The state frame for what the robot senses, at `wall_ms` (Unix ms, UTC).
    #[must_use]
    pub fn state(&self, seen: &Observed<'_>, wall_ms: i64) -> pb::RobotState {
        pb::RobotState {
            robot_id: self.identity.robot_id.to_string(),
            x: seen.pose.x,
            y: seen.pose.y,
            theta: seen.pose.theta,
            executing_task: String::new(),
            executing_mission: String::new(),
            completed_tasks: Vec::new(),
            alarms: seen.alarms.iter().map(|code| self.alarm(code)).collect(),
            paused: false,
            load: load_to_pb(seen.load).into(),
            boot_id: self.boot.id.to_string(),
            handover_boot_id: self.handover_boot.clone().unwrap_or_default(),
            wall_clock_ms: Some(wall_ms),
            utc_offset_s: Some(self.boot.utc_offset.local_minus_utc()),
            mode: mode_to_pb(seen.duty.mode).into(),
            battery: seen.duty.battery.map(f64::from),
            localized: Some(seen.duty.localized),
            layout_active: Some(slot(self.layouts.active())),
            layout_ready: Some(slot(self.layouts.ready())),
        }
    }

    /// Takes the fleet's handover when it is for this boot.
    pub fn take_init(&mut self, init: &pb::InitRobot) -> Handover {
        let init = match init_from_pb(init) {
            Ok(init) => init,
            Err(e) => return Handover::Unreadable(e),
        };
        if init.boot_id != self.boot.id.to_string() {
            return Handover::OtherBoot;
        }
        self.sync_order.take_init(&init);
        self.handover_boot = Some(init.boot_id);
        Handover::Taken
    }

    /// Whether the fleet's update is to be applied: one the robot cannot read,
    /// one before this boot's handover, from another fleet run, or not above the
    /// generation held is left.
    pub fn take_sync(&mut self, sync: &pb::SyncRobot) -> bool {
        sync_from_pb(sync).is_ok_and(|sync| self.sync_order.take(&sync))
    }

    /// The alarm as the fleet reads it. An emergency stop is released by a person
    /// at the robot and a critical fault needs service, so both send a person;
    /// every lower grade clears once its cause does. See ADR-079.
    fn alarm(&self, code: probe_robot::AlarmCode) -> pb::Alarm {
        let grade = self.table.grade(code);
        let (grade_name, recovery) = match grade {
            AlarmGrade::Caution => ("Caution", "Auto"),
            AlarmGrade::Warning => ("Warning", "Auto"),
            AlarmGrade::Danger => ("Danger", "Auto"),
            AlarmGrade::Emergency => ("Emergency", "Manual"),
            AlarmGrade::Critical => ("Critical", "Manual"),
        };
        pb::Alarm {
            code: code.name().to_owned(),
            grade: grade_name.to_owned(),
            message: String::new(),
            recovery: recovery.to_owned(),
        }
    }
}

fn mode_to_pb(mode: RobotModeState) -> pb::OperatingMode {
    match mode {
        RobotModeState::Automatic => pb::OperatingMode::Automatic,
        RobotModeState::SemiAutomatic => pb::OperatingMode::SemiAutomatic,
        RobotModeState::Manual => pb::OperatingMode::Manual,
        RobotModeState::Maintenance => pb::OperatingMode::Maintenance,
        // Unknown, or a mode this build cannot name: not reported, which keeps the
        // robot out of work.
        _ => pb::OperatingMode::Unspecified,
    }
}

/// A layout slot as reported: present, and empty when the robot holds nothing
/// there.
fn slot(layout: Option<&BundleRef>) -> pb::LayoutSlot {
    pb::LayoutSlot {
        layout: layout.map(|l| pb::LayoutRef {
            map: l.map.clone(),
            hash: l.hash.clone(),
        }),
    }
}

#[cfg(test)]
mod tests;
