//! The handover on the wire: the robot's announcement, the fleet's `InitRobot`
//! and `SyncRobot`, and the handover facts of the state frame, both ways. See
//! ADR-088.

use probe_fleet_interface::handover::{
    AnnouncedDrive, BundleNotice, DeviationLimits, HandoverReport, InitRobot, Kinematics,
    LayoutRef, LayoutSlot, ReclaimAction, ReclaimVerdict, RobotAnnounce, RobotSettings, SyncRobot,
    SyncScope,
};
use probe_fleet_interface::state::{RobotModeState, RobotRunState};
use uuid::Uuid;

use crate::pb;

pub use probe_fleet_interface::handover::CONTRACT_VERSION;

#[must_use]
pub fn layout_to_pb(layout: &LayoutRef) -> pb::LayoutRef {
    pb::LayoutRef {
        map: layout.map.clone(),
        hash: layout.hash.clone(),
    }
}

/// `None` for an empty reference: a sender that names no layout.
#[must_use]
pub fn layout_from_pb(layout: &pb::LayoutRef) -> Option<LayoutRef> {
    (!layout.hash.is_empty()).then(|| LayoutRef {
        map: layout.map.clone(),
        hash: layout.hash.clone(),
    })
}

#[must_use]
pub fn slot_to_pb(slot: &LayoutSlot) -> pb::LayoutSlot {
    pb::LayoutSlot {
        layout: slot.layout.as_ref().map(layout_to_pb),
    }
}

fn slot_from_pb(slot: &pb::LayoutSlot) -> LayoutSlot {
    LayoutSlot {
        layout: slot.layout.as_ref().and_then(layout_from_pb),
    }
}

fn notice_to_pb(notice: &BundleNotice) -> pb::BundleNotice {
    pb::BundleNotice {
        kind: notice.kind.clone(),
        map: notice.map.clone(),
        hash: notice.hash.clone(),
        size: notice.size,
        url: notice.url.clone(),
    }
}

fn notice_from_pb(notice: &pb::BundleNotice) -> BundleNotice {
    BundleNotice {
        kind: notice.kind.clone(),
        map: notice.map.clone(),
        hash: notice.hash.clone(),
        size: notice.size,
        url: notice.url.clone(),
    }
}

#[must_use]
pub fn settings_to_pb(settings: &RobotSettings) -> pb::RobotSettings {
    pb::RobotSettings {
        deviation: settings.deviation.map(|d| pb::DeviationLimits {
            path_mm: d.path_mm,
            heading_mrad: d.heading_mrad,
        }),
    }
}

/// Limits with a zero read as not set: a robot does not watch against a zero.
#[must_use]
pub fn settings_from_pb(settings: &pb::RobotSettings) -> RobotSettings {
    RobotSettings {
        deviation: settings
            .deviation
            .filter(|d| d.path_mm > 0 && d.heading_mrad > 0)
            .map(|d| DeviationLimits {
                path_mm: d.path_mm,
                heading_mrad: d.heading_mrad,
            }),
    }
}

#[must_use]
pub fn mode_to_pb(mode: RobotModeState) -> pb::OperatingMode {
    match mode {
        RobotModeState::Automatic => pb::OperatingMode::Automatic,
        RobotModeState::SemiAutomatic => pb::OperatingMode::SemiAutomatic,
        RobotModeState::Manual => pb::OperatingMode::Manual,
        RobotModeState::Maintenance => pb::OperatingMode::Maintenance,
        _ => pb::OperatingMode::Unspecified,
    }
}

/// `None` when the frame does not say: the reader keeps its own default.
#[must_use]
pub fn mode_from_pb(mode: i32) -> Option<RobotModeState> {
    match pb::OperatingMode::try_from(mode) {
        Ok(pb::OperatingMode::Automatic) => Some(RobotModeState::Automatic),
        Ok(pb::OperatingMode::SemiAutomatic) => Some(RobotModeState::SemiAutomatic),
        Ok(pb::OperatingMode::Manual) => Some(RobotModeState::Manual),
        Ok(pb::OperatingMode::Maintenance) => Some(RobotModeState::Maintenance),
        Ok(pb::OperatingMode::Unspecified) | Err(_) => None,
    }
}

#[must_use]
pub fn run_state_to_pb(run: RobotRunState) -> pb::RunState {
    match run {
        RobotRunState::Initializing => pb::RunState::Initializing,
        RobotRunState::Idle => pb::RunState::Idle,
        RobotRunState::Navigating => pb::RunState::Navigating,
        RobotRunState::Working => pb::RunState::Working,
        _ => pb::RunState::Unspecified,
    }
}

/// `None` when the frame does not say: the reader judges from what else it holds.
#[must_use]
pub fn run_state_from_pb(run: i32) -> Option<RobotRunState> {
    match pb::RunState::try_from(run) {
        Ok(pb::RunState::Initializing) => Some(RobotRunState::Initializing),
        Ok(pb::RunState::Idle) => Some(RobotRunState::Idle),
        Ok(pb::RunState::Navigating) => Some(RobotRunState::Navigating),
        Ok(pb::RunState::Working) => Some(RobotRunState::Working),
        Ok(pb::RunState::Unspecified) | Err(_) => None,
    }
}

/// The handover facts a state frame carries.
#[must_use]
pub fn report_from_pb(msg: &pb::RobotState) -> HandoverReport {
    let text = |s: &str| (!s.is_empty()).then(|| s.to_owned());
    HandoverReport {
        boot_id: text(&msg.boot_id),
        handover_boot_id: text(&msg.handover_boot_id),
        wall_clock_ms: msg.wall_clock_ms,
        utc_offset_s: msg.utc_offset_s,
        layout_active: msg.layout_active.as_ref().map(slot_from_pb),
        layout_ready: msg.layout_ready.as_ref().map(slot_from_pb),
        robot_settings_hash: msg.robot_settings_hash.clone(),
    }
}

#[must_use]
pub fn announce_to_pb(announce: &RobotAnnounce) -> pb::RobotAnnounce {
    pb::RobotAnnounce {
        robot_id: announce.robot_id.to_string(),
        boot_id: announce.boot_id.clone(),
        software_version: announce.software_version.clone(),
        contract_version: announce.contract_version,
        model: announce.model.clone(),
        capabilities: announce.capabilities.clone(),
        announced_at_ms: announce.announced_at_ms,
        drive: announce.drive.as_ref().map(|drive| pb::AnnouncedDrive {
            kinematics: match drive.kinematics {
                Kinematics::Differential => pb::Kinematics::Differential,
                Kinematics::Mecanum => pb::Kinematics::Mecanum,
                Kinematics::SingleSteer => pb::Kinematics::SingleSteer,
                Kinematics::DoubleSteer => pb::Kinematics::DoubleSteer,
            } as i32,
            transfer_sides_mrad: drive.transfer_sides_mrad.clone(),
            depart_mrad: drive.depart_mrad,
            follows_curves: drive.follows_curves,
            joins_links: drive.joins_links,
        }),
    }
}

/// `None` for a drive that names no kinematics this build knows: the fleet
/// then judges no dock for the robot, as for one that announced none.
fn drive_from_pb(drive: &pb::AnnouncedDrive) -> Option<AnnouncedDrive> {
    let kinematics = match pb::Kinematics::try_from(drive.kinematics).ok()? {
        pb::Kinematics::Unspecified => return None,
        pb::Kinematics::Differential => Kinematics::Differential,
        pb::Kinematics::Mecanum => Kinematics::Mecanum,
        pb::Kinematics::SingleSteer => Kinematics::SingleSteer,
        pb::Kinematics::DoubleSteer => Kinematics::DoubleSteer,
    };
    Some(AnnouncedDrive {
        kinematics,
        transfer_sides_mrad: drive.transfer_sides_mrad.clone(),
        depart_mrad: drive.depart_mrad,
        follows_curves: drive.follows_curves,
        joins_links: drive.joins_links,
    })
}

/// `None` for an announcement that names no robot or no boot: nothing to hand
/// over to.
#[must_use]
pub fn announce_from_pb(msg: &pb::RobotAnnounce) -> Option<RobotAnnounce> {
    let robot_id = Uuid::parse_str(&msg.robot_id).ok()?;
    (!msg.boot_id.is_empty()).then(|| RobotAnnounce {
        robot_id,
        boot_id: msg.boot_id.clone(),
        software_version: msg.software_version.clone(),
        contract_version: msg.contract_version,
        model: msg.model.clone(),
        capabilities: msg.capabilities.clone(),
        announced_at_ms: msg.announced_at_ms,
        drive: msg.drive.as_ref().and_then(drive_from_pb),
    })
}

#[must_use]
pub fn init_to_pb(init: &InitRobot) -> pb::InitRobot {
    pb::InitRobot {
        robot_id: init.robot_id.to_string(),
        boot_id: init.boot_id.clone(),
        fleet_epoch: init.fleet_epoch.clone(),
        reclaim: init
            .reclaim
            .iter()
            .map(|v| pb::ReclaimVerdict {
                task_id: v.task_id.to_string(),
                action: match v.action {
                    ReclaimAction::Continue => pb::ReclaimAction::Continue,
                    ReclaimAction::Cancel => pb::ReclaimAction::Cancel,
                    ReclaimAction::Hold => pb::ReclaimAction::Hold,
                }
                .into(),
            })
            .collect(),
        layout_current: init.layout_current.as_ref().map(notice_to_pb),
        layout_next: init.layout_next.as_ref().map(notice_to_pb),
        emergency_stop: init.emergency_stop,
        paused: init.paused,
        fleet_clock_ms: init.fleet_clock_ms,
        not_ready: init.not_ready.clone(),
        layout_generation: init.layout_generation,
        robot_settings: init.robot_settings.as_ref().map(settings_to_pb),
        robot_settings_generation: init.robot_settings_generation,
    }
}

/// A robot's reading of a handover.
///
/// # Errors
/// Why it cannot be taken: no robot or boot, or a verdict the robot cannot read.
/// A robot does not guess what to do with work it holds.
pub fn init_from_pb(msg: &pb::InitRobot) -> Result<InitRobot, String> {
    let robot_id = Uuid::parse_str(&msg.robot_id).map_err(|e| format!("init.robot_id: {e}"))?;
    if msg.boot_id.is_empty() {
        return Err("init.boot_id: the boot the handover is for is not given".to_owned());
    }
    let reclaim = msg
        .reclaim
        .iter()
        .map(|v| {
            let task_id =
                Uuid::parse_str(&v.task_id).map_err(|e| format!("init.reclaim.task_id: {e}"))?;
            let action = match pb::ReclaimAction::try_from(v.action) {
                Ok(pb::ReclaimAction::Continue) => ReclaimAction::Continue,
                Ok(pb::ReclaimAction::Cancel) => ReclaimAction::Cancel,
                Ok(pb::ReclaimAction::Hold) => ReclaimAction::Hold,
                Ok(pb::ReclaimAction::Unspecified) | Err(_) => {
                    return Err(format!("init.reclaim: no action for task {task_id}"));
                }
            };
            Ok(ReclaimVerdict { task_id, action })
        })
        .collect::<Result<_, String>>()?;
    Ok(InitRobot {
        robot_id,
        boot_id: msg.boot_id.clone(),
        fleet_epoch: msg.fleet_epoch.clone(),
        reclaim,
        layout_current: msg.layout_current.as_ref().map(notice_from_pb),
        layout_next: msg.layout_next.as_ref().map(notice_from_pb),
        emergency_stop: msg.emergency_stop,
        paused: msg.paused,
        fleet_clock_ms: msg.fleet_clock_ms,
        not_ready: msg.not_ready.clone(),
        layout_generation: msg.layout_generation,
        robot_settings: msg.robot_settings.as_ref().map(settings_from_pb),
        robot_settings_generation: msg.robot_settings_generation,
    })
}

#[must_use]
pub fn sync_to_pb(sync: &SyncRobot) -> pb::SyncRobot {
    pb::SyncRobot {
        robot_id: sync.robot_id.to_string(),
        hash: sync.hash.clone(),
        scope: Some(match &sync.scope {
            SyncScope::Layout { current, next } => pb::sync_robot::Scope::Layout(pb::LayoutSync {
                current: current.as_ref().map(notice_to_pb),
                next: next.as_ref().map(notice_to_pb),
            }),
            SyncScope::RobotSettings { settings } => {
                pb::sync_robot::Scope::RobotSettings(settings_to_pb(settings))
            }
        }),
        fleet_epoch: sync.fleet_epoch.clone(),
        generation: sync.generation,
    }
}

/// A robot's reading of one sync scope.
///
/// # Errors
/// No robot, or a scope this robot does not know: it ignores what it cannot read
/// rather than act on half of it.
pub fn sync_from_pb(msg: &pb::SyncRobot) -> Result<SyncRobot, String> {
    let robot_id = Uuid::parse_str(&msg.robot_id).map_err(|e| format!("sync.robot_id: {e}"))?;
    let scope = match msg.scope.as_ref() {
        Some(pb::sync_robot::Scope::Layout(layout)) => SyncScope::Layout {
            current: layout.current.as_ref().map(notice_from_pb),
            next: layout.next.as_ref().map(notice_from_pb),
        },
        Some(pb::sync_robot::Scope::RobotSettings(settings)) => SyncScope::RobotSettings {
            settings: settings_from_pb(settings),
        },
        None => return Err("sync.scope: no scope this robot knows".to_owned()),
    };
    Ok(SyncRobot {
        robot_id,
        hash: msg.hash.clone(),
        scope,
        fleet_epoch: msg.fleet_epoch.clone(),
        generation: msg.generation,
    })
}

#[cfg(test)]
mod tests {
    use prost::Message as _;

    use super::*;

    fn notice(hash: &str) -> BundleNotice {
        BundleNotice {
            kind: "layout".into(),
            map: "F1".into(),
            hash: hash.into(),
            size: 512,
            url: format!("https://fleet/files/v1/layout/{hash}"),
        }
    }

    /// What the fleet hands over is what the robot reads, through the bytes.
    #[test]
    fn a_handover_survives_the_wire() {
        let init = InitRobot {
            robot_id: Uuid::new_v4(),
            boot_id: "boot-7".into(),
            fleet_epoch: "epoch-1".into(),
            reclaim: vec![ReclaimVerdict {
                task_id: Uuid::new_v4(),
                action: ReclaimAction::Hold,
            }],
            layout_current: Some(notice("aa")),
            layout_next: Some(notice("bb")),
            emergency_stop: true,
            paused: false,
            fleet_clock_ms: 1_791_000_000_000,
            not_ready: vec!["layout".into()],
            layout_generation: 4,
            robot_settings: Some(RobotSettings {
                deviation: Some(DeviationLimits {
                    path_mm: 500,
                    heading_mrad: 785,
                }),
            }),
            robot_settings_generation: 2,
        };
        let wire = init_to_pb(&init).encode_to_vec();
        assert_eq!(
            init_from_pb(&pb::InitRobot::decode(wire.as_slice()).unwrap()),
            Ok(init)
        );

        let sync = SyncRobot {
            robot_id: Uuid::new_v4(),
            hash: "h".into(),
            scope: SyncScope::Layout {
                current: Some(notice("aa")),
                next: None,
            },
            fleet_epoch: "epoch-1".into(),
            generation: 5,
        };
        let wire = sync_to_pb(&sync).encode_to_vec();
        assert_eq!(
            sync_from_pb(&pb::SyncRobot::decode(wire.as_slice()).unwrap()),
            Ok(sync.clone())
        );

        let settings = SyncRobot {
            scope: SyncScope::RobotSettings {
                settings: RobotSettings {
                    deviation: Some(DeviationLimits {
                        path_mm: 300,
                        heading_mrad: 175,
                    }),
                },
            },
            ..sync
        };
        let wire = sync_to_pb(&settings).encode_to_vec();
        assert_eq!(
            sync_from_pb(&pb::SyncRobot::decode(wire.as_slice()).unwrap()),
            Ok(settings)
        );

        let announce = RobotAnnounce {
            robot_id: Uuid::new_v4(),
            boot_id: "boot-7".into(),
            software_version: "1.2.3".into(),
            contract_version: CONTRACT_VERSION,
            model: "M1".into(),
            capabilities: vec!["navigation".into()],
            announced_at_ms: 1_791_000_000_000,
            drive: None,
        };
        let wire = announce_to_pb(&announce).encode_to_vec();
        assert_eq!(
            announce_from_pb(&pb::RobotAnnounce::decode(wire.as_slice()).unwrap()),
            Some(announce.clone())
        );

        let driving = RobotAnnounce {
            drive: Some(AnnouncedDrive {
                kinematics: Kinematics::SingleSteer,
                transfer_sides_mrad: vec![0, -3142],
                depart_mrad: 87,
                follows_curves: true,
                joins_links: true,
            }),
            ..announce
        };
        let wire = announce_to_pb(&driving).encode_to_vec();
        assert_eq!(
            announce_from_pb(&pb::RobotAnnounce::decode(wire.as_slice()).unwrap()),
            Some(driving)
        );
    }

    /// A drive that names no kinematics reads as no drive announced, so the
    /// fleet judges no dock for the robot rather than guess how it moves.
    #[test]
    fn a_drive_without_kinematics_reads_as_none() {
        let mut msg = announce_to_pb(&RobotAnnounce {
            robot_id: Uuid::new_v4(),
            boot_id: "b".into(),
            software_version: "1".into(),
            contract_version: CONTRACT_VERSION,
            model: "M1".into(),
            capabilities: Vec::new(),
            announced_at_ms: 0,
            drive: None,
        });
        msg.drive = Some(pb::AnnouncedDrive {
            kinematics: pb::Kinematics::Unspecified as i32,
            transfer_sides_mrad: Vec::new(),
            depart_mrad: 87,
            follows_curves: false,
            joins_links: false,
        });
        assert_eq!(announce_from_pb(&msg).and_then(|a| a.drive), None);
        msg.drive.as_mut().expect("set").kinematics = 99;
        assert_eq!(announce_from_pb(&msg).and_then(|a| a.drive), None);
    }

    /// A handover the robot cannot act on is refused with the reason.
    #[test]
    fn a_handover_with_an_unreadable_verdict_is_refused() {
        let mut msg = init_to_pb(&InitRobot {
            robot_id: Uuid::new_v4(),
            boot_id: "b".into(),
            fleet_epoch: String::new(),
            reclaim: vec![ReclaimVerdict {
                task_id: Uuid::new_v4(),
                action: ReclaimAction::Continue,
            }],
            layout_current: None,
            layout_next: None,
            emergency_stop: false,
            paused: false,
            fleet_clock_ms: 0,
            not_ready: Vec::new(),
            layout_generation: 0,
            robot_settings: None,
            robot_settings_generation: 0,
        });
        msg.reclaim[0].action = pb::ReclaimAction::Unspecified.into();
        assert!(init_from_pb(&msg).unwrap_err().starts_with("init.reclaim"));
        msg.boot_id.clear();
        assert!(init_from_pb(&msg).unwrap_err().starts_with("init.boot_id"));
    }

    /// A slot the robot reports empty is told from one it does not report.
    #[test]
    fn an_empty_slot_is_not_an_unreported_one() {
        let mut frame = pb::RobotState {
            layout_active: Some(pb::LayoutSlot { layout: None }),
            ..Default::default()
        };
        let report = report_from_pb(&frame);
        assert_eq!(report.layout_active, Some(LayoutSlot { layout: None }));
        assert_eq!(report.layout_ready, None);
        frame.layout_active = None;
        assert_eq!(report_from_pb(&frame).layout_active, None);
    }

    /// Settings a robot holds none of are told from a robot that does not say,
    /// and a limit of zero reads as not set.
    #[test]
    fn settings_read_as_the_robot_reports_them() {
        let mut frame = pb::RobotState {
            robot_settings_hash: Some(String::new()),
            ..Default::default()
        };
        assert_eq!(
            report_from_pb(&frame).robot_settings_hash,
            Some(String::new())
        );
        frame.robot_settings_hash = None;
        assert_eq!(report_from_pb(&frame).robot_settings_hash, None);

        let zero = pb::RobotSettings {
            deviation: Some(pb::DeviationLimits {
                path_mm: 0,
                heading_mrad: 785,
            }),
        };
        assert_eq!(settings_from_pb(&zero), RobotSettings::default());
    }
}
