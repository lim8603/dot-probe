//! The handover on the wire: the robot's announcement, the fleet's `InitRobot`
//! and `SyncRobot`, and the handover facts of the state frame, both ways. See
//! ADR-088.

use probe_fleet_interface::handover::{
    AnnouncedDrive, AnnouncedLimits, BundleNotice, DeviationLimits, DriveSettings, HandoverReport,
    InitRobot, Kinematics, LayoutRef, LayoutSlot, ReclaimAction, ReclaimVerdict, RobotAnnounce,
    RobotSettings, SyncRobot, SyncScope,
};
use probe_fleet_interface::robot_settings::{self, DeckSlot, SettingRefused, refusal};
use probe_fleet_interface::state::{RobotModeState, RobotRunState};
use probe_motion::drive_limits as motion;
use uuid::Uuid;

use crate::{model_settings_from_pb, model_settings_to_pb, pb};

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
        drive: settings.drive.as_deref().map(drive_settings_to_pb),
        deck: settings
            .deck
            .iter()
            .map(|slot| pb::DeckSlot {
                slot: slot.slot.clone(),
                transfer_mrad: slot.transfer_mrad.clone(),
            })
            .collect(),
        ..model_settings_to_pb(&settings.model)
    }
}

/// The settings a robot is handed, and what of them it refuses: a group it cannot
/// take is left out, as if it had not been sent, and the others stand. The drive
/// settings are one group, refused whole when the motion kernel refuses any number
/// in them, and so is the deck. Limits with a zero read as not set: a robot does not watch against a
/// zero.
#[must_use]
pub fn settings_from_pb(settings: &pb::RobotSettings) -> (RobotSettings, Vec<SettingRefused>) {
    let deviation = settings
        .deviation
        .filter(|d| d.path_mm > 0 && d.heading_mrad > 0)
        .map(|d| DeviationLimits {
            path_mm: d.path_mm,
            heading_mrad: d.heading_mrad,
        });
    let (model, mut refused) = model_settings_from_pb(settings, deviation);
    let drive = settings
        .drive
        .as_ref()
        .map(|d| Box::new(drive_settings_from_pb(d)))
        .filter(|drive| {
            let taken = drive.check().is_ok();
            if !taken {
                refused.push(SettingRefused::new("drive", refusal::OUT_OF_RANGE));
            }
            taken
        });
    let slots = settings.deck.iter().map(|slot| DeckSlot {
        slot: slot.slot.clone(),
        transfer_mrad: slot.transfer_mrad.clone(),
    });
    let deck = robot_settings::deck(slots.collect()).unwrap_or_else(|why| {
        refused.push(why);
        Vec::new()
    });
    (
        RobotSettings {
            deviation,
            drive,
            model: Box::new(model),
            deck,
        },
        refused,
    )
}

fn drive_settings_to_pb(drive: &DriveSettings) -> pb::DriveSettings {
    pb::DriveSettings {
        tuned: Some(axes_to_pb(&drive.tuned)),
        body_mass_kg: drive.body_mass_kg,
        max_payload_kg: drive.max_payload_kg,
        support_width_mm: drive.support_width_mm,
        deck_height_mm: drive.deck_height_mm,
        body_cog_height_mm: drive.body_cog_height_mm,
        stability_margin: drive.stability_margin,
        loads: drive
            .loads
            .iter()
            .map(|load| pb::PayloadLimits {
                payload: load.payload.clone(),
                weight_kg: load.weight_kg,
                length_mm: load.length_mm,
                width_mm: load.width_mm,
                height_mm: load.height_mm,
                cog_height_mm: load.cog_height_mm,
                pair: Some(declared_to_pb(&load.pair)),
                pinned: Some(declared_to_pb(&load.pinned)),
                tags: load
                    .tags
                    .iter()
                    .map(|tag| pb::PayloadTag {
                        name: tag.name.clone(),
                        declared: Some(declared_to_pb(&tag.declared)),
                        friction: tag.friction,
                    })
                    .collect(),
            })
            .collect(),
    }
}

fn drive_settings_from_pb(drive: &pb::DriveSettings) -> DriveSettings {
    DriveSettings {
        tuned: drive.tuned.as_ref().map(axes_from_pb).unwrap_or_default(),
        body_mass_kg: drive.body_mass_kg,
        max_payload_kg: drive.max_payload_kg,
        support_width_mm: drive.support_width_mm,
        deck_height_mm: drive.deck_height_mm,
        body_cog_height_mm: drive.body_cog_height_mm,
        stability_margin: drive.stability_margin,
        loads: drive
            .loads
            .iter()
            .map(|load| motion::LoadLimits {
                payload: load.payload.clone(),
                weight_kg: load.weight_kg,
                length_mm: load.length_mm,
                width_mm: load.width_mm,
                height_mm: load.height_mm,
                cog_height_mm: load.cog_height_mm,
                pair: load.pair.as_ref().map(declared_from_pb).unwrap_or_default(),
                pinned: load
                    .pinned
                    .as_ref()
                    .map(declared_from_pb)
                    .unwrap_or_default(),
                tags: load
                    .tags
                    .iter()
                    .map(|tag| motion::Tag {
                        name: tag.name.clone(),
                        declared: tag
                            .declared
                            .as_ref()
                            .map(declared_from_pb)
                            .unwrap_or_default(),
                        friction: tag.friction,
                    })
                    .collect(),
            })
            .collect(),
    }
}

fn axes_to_pb(axes: &motion::Axes<Option<f64>>) -> pb::DriveAxes {
    pb::DriveAxes {
        speed_mps: axes.speed_mps,
        accel_mps2: axes.accel_mps2,
        decel_mps2: axes.decel_mps2,
        angular_accel_radps2: axes.angular_accel_radps2,
        lateral_accel_mps2: axes.lateral_accel_mps2,
        jerk_mps3: axes.jerk_mps3,
        lateral_jerk_mps3: axes.lateral_jerk_mps3,
    }
}

fn axes_from_pb(axes: &pb::DriveAxes) -> motion::Axes<Option<f64>> {
    motion::Axes {
        speed_mps: axes.speed_mps,
        accel_mps2: axes.accel_mps2,
        decel_mps2: axes.decel_mps2,
        angular_accel_radps2: axes.angular_accel_radps2,
        lateral_accel_mps2: axes.lateral_accel_mps2,
        jerk_mps3: axes.jerk_mps3,
        lateral_jerk_mps3: axes.lateral_jerk_mps3,
    }
}

fn declared_to_pb(declared: &motion::Declared) -> pb::DeclaredLimits {
    pb::DeclaredLimits {
        limits: Some(axes_to_pb(&declared.limits)),
        bands: declared
            .bands
            .iter()
            .map(|b| pb::VibrationBand {
                low_mps: b.low_mps,
                high_mps: b.high_mps,
                min_accel_mps2: b.min_accel_mps2,
            })
            .collect(),
    }
}

fn declared_from_pb(declared: &pb::DeclaredLimits) -> motion::Declared {
    motion::Declared {
        limits: declared
            .limits
            .as_ref()
            .map(axes_from_pb)
            .unwrap_or_default(),
        bands: declared
            .bands
            .iter()
            .map(|b| motion::VibrationBand {
                low_mps: b.low_mps,
                high_mps: b.high_mps,
                min_accel_mps2: b.min_accel_mps2,
            })
            .collect(),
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

/// `None` when the frame does not say; the reader decides what that means (the
/// receiving side reads it as an unknown mode, which takes no work).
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
        untold_boots: 0,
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
            stops_on_links: drive.stops_on_links,
        }),
        hardware: announce.hardware.map(|limits| pb::AnnouncedLimits {
            speed_mmps: limits.speed_mmps,
            accel_mmps2: limits.accel_mmps2,
            decel_mmps2: limits.decel_mmps2,
            angular_accel_mradps2: limits.angular_accel_mradps2,
            lateral_accel_mmps2: limits.lateral_accel_mmps2,
            jerk_mmps3: limits.jerk_mmps3,
            lateral_jerk_mmps3: limits.lateral_jerk_mmps3,
        }),
        software_features: announce.software_features.clone(),
        counters_chain_id: announce.counters_chain_id.clone(),
        host_id: announce.host_id.clone(),
        slots: announce.slots.clone(),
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
        stops_on_links: drive.stops_on_links,
        // By the contract a conduit robot speaks.
        takes_speed_caps: true,
    })
}

/// `None` for an announcement that names no robot or no boot: nothing to hand
/// over to.
#[must_use]
pub fn announce_from_pb(msg: &pb::RobotAnnounce) -> Option<RobotAnnounce> {
    let robot_id = Uuid::parse_str(&msg.robot_id).ok()?;
    (!msg.boot_id.is_empty()).then(|| RobotAnnounce {
        unsaid: Vec::new(),
        robot_id,
        boot_id: msg.boot_id.clone(),
        software_version: msg.software_version.clone(),
        contract_version: msg.contract_version,
        model: msg.model.clone(),
        capabilities: msg.capabilities.clone(),
        load_types: None,
        announced_at_ms: msg.announced_at_ms,
        drive: msg.drive.as_ref().and_then(drive_from_pb),
        hardware: msg.hardware.as_ref().map(|limits| AnnouncedLimits {
            speed_mmps: limits.speed_mmps,
            accel_mmps2: limits.accel_mmps2,
            decel_mmps2: limits.decel_mmps2,
            angular_accel_mradps2: limits.angular_accel_mradps2,
            lateral_accel_mmps2: limits.lateral_accel_mmps2,
            jerk_mmps3: limits.jerk_mmps3,
            lateral_jerk_mmps3: limits.lateral_jerk_mmps3,
        }),
        software_features: msg.software_features.clone(),
        counters_chain_id: msg.counters_chain_id.clone(),
        host_id: msg.host_id.clone(),
        slots: msg.slots.clone(),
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
        robot_settings_hash: init.robot_settings_hash.clone(),
    }
}

/// A robot's reading of a handover. Settings it cannot take are left out of it
/// ([`settings_from_pb`] says which): a robot with one wrong setting still takes its
/// handover, and with it its work.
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
        robot_settings: msg.robot_settings.as_ref().map(|s| settings_from_pb(s).0),
        robot_settings_generation: msg.robot_settings_generation,
        robot_settings_hash: msg.robot_settings_hash.clone(),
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

/// A robot's reading of one sync scope, settings it cannot take left out as in
/// [`init_from_pb`].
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
            settings: settings_from_pb(settings).0,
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
            robot_settings: Some(every_part()),
            robot_settings_generation: 2,
            robot_settings_hash: "h".into(),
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
                    ..RobotSettings::default()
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
            unsaid: Vec::new(),
            robot_id: Uuid::new_v4(),
            boot_id: "boot-7".into(),
            software_version: "1.2.3".into(),
            contract_version: CONTRACT_VERSION,
            model: "M1".into(),
            capabilities: vec!["navigation".into()],
            load_types: None,
            announced_at_ms: 1_791_000_000_000,
            drive: None,
            hardware: None,
            software_features: vec![
                probe_fleet_interface::handover::features::COUNTERS_CHAIN_AFTER.into(),
            ],
            counters_chain_id: String::new(),
            host_id: String::new(),
            slots: vec!["A1".into(), "A2".into()],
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
                stops_on_links: true,
                takes_speed_caps: true,
            }),
            ..announce
        };
        let wire = announce_to_pb(&driving).encode_to_vec();
        assert_eq!(
            announce_from_pb(&pb::RobotAnnounce::decode(wire.as_slice()).unwrap()),
            Some(driving)
        );
    }

    /// A robot's hardware ceiling travels whole, an unbounded axis included.
    #[test]
    fn a_hardware_ceiling_survives_the_wire() {
        let bounded = RobotAnnounce {
            unsaid: Vec::new(),
            robot_id: Uuid::new_v4(),
            boot_id: "boot-7".into(),
            software_version: "1.2.3".into(),
            contract_version: CONTRACT_VERSION,
            model: "M1".into(),
            capabilities: Vec::new(),
            load_types: None,
            announced_at_ms: 1_791_000_000_000,
            drive: None,
            hardware: Some(AnnouncedLimits {
                speed_mmps: Some(1_500),
                jerk_mmps3: Some(2_000),
                ..AnnouncedLimits::default()
            }),
            software_features: Vec::new(),
            counters_chain_id: String::new(),
            host_id: String::new(),
            slots: Vec::new(),
        };
        let wire = announce_to_pb(&bounded).encode_to_vec();
        assert_eq!(
            announce_from_pb(&pb::RobotAnnounce::decode(wire.as_slice()).unwrap()),
            Some(bounded)
        );
    }

    /// A drive that names no kinematics reads as no drive announced, so the
    /// fleet judges no dock for the robot rather than guess how it moves.
    #[test]
    fn a_drive_without_kinematics_reads_as_none() {
        let mut msg = announce_to_pb(&RobotAnnounce {
            unsaid: Vec::new(),
            robot_id: Uuid::new_v4(),
            boot_id: "b".into(),
            software_version: "1".into(),
            contract_version: CONTRACT_VERSION,
            model: "M1".into(),
            capabilities: Vec::new(),
            load_types: None,
            announced_at_ms: 0,
            drive: None,
            hardware: None,
            software_features: Vec::new(),
            counters_chain_id: String::new(),
            host_id: String::new(),
            slots: Vec::new(),
        });
        msg.drive = Some(pb::AnnouncedDrive {
            kinematics: pb::Kinematics::Unspecified as i32,
            transfer_sides_mrad: Vec::new(),
            depart_mrad: 87,
            follows_curves: false,
            joins_links: false,
            stops_on_links: false,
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
            robot_settings_hash: String::new(),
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
            ..Default::default()
        };
        assert_eq!(
            settings_from_pb(&zero),
            (RobotSettings::default(), Vec::new())
        );
    }

    /// Settings of every part: the deviation limits, the drive and the model's own.
    fn every_part() -> RobotSettings {
        RobotSettings {
            deviation: Some(DeviationLimits {
                path_mm: 500,
                heading_mrad: 785,
            }),
            drive: Some(Box::new(drive())),
            model: serde_json::from_value(serde_json::json!({
                "fork": { "leave": "at_once" },
            }))
            .unwrap(),
            deck: vec![slot("A1", &[1_571, -1_571]), slot("A2", &[])],
        }
    }

    fn slot(id: &str, transfer_mrad: &[i32]) -> DeckSlot {
        DeckSlot {
            slot: id.to_owned(),
            transfer_mrad: transfer_mrad.to_vec(),
        }
    }

    /// Drive settings in every field: axes, masses, the body's geometry and
    /// margin, and a sized load with a pair override, pinned numbers, a band
    /// and a tag with its friction.
    fn drive() -> DriveSettings {
        let some = |speed_mps| motion::Axes {
            speed_mps: Some(speed_mps),
            ..motion::Axes::default()
        };
        DriveSettings {
            tuned: motion::Axes {
                accel_mps2: Some(0.8),
                lateral_jerk_mps3: Some(2.0),
                ..some(1.5)
            },
            body_mass_kg: Some(120.0),
            max_payload_kg: Some(300.0),
            loads: vec![motion::LoadLimits {
                payload: "glass jig".into(),
                weight_kg: Some(40.0),
                pair: motion::Declared {
                    limits: some(0.9),
                    bands: Vec::new(),
                },
                pinned: motion::Declared {
                    limits: some(1.0),
                    bands: vec![motion::VibrationBand {
                        low_mps: 0.35,
                        high_mps: 0.5,
                        min_accel_mps2: 0.4,
                    }],
                },
                tags: vec![motion::Tag {
                    name: "fragile".into(),
                    declared: motion::Declared {
                        limits: some(0.7),
                        bands: Vec::new(),
                    },
                    friction: Some(0.3),
                }],
                length_mm: Some(1200.0),
                width_mm: Some(800.0),
                height_mm: Some(900.0),
                cog_height_mm: Some(400.0),
            }],
            support_width_mm: Some(520.0),
            deck_height_mm: Some(310.0),
            body_cog_height_mm: Some(240.0),
            stability_margin: Some(0.5),
        }
    }

    /// A robot takes a handover, and a sync, with settings it refuses in them: the
    /// groups it cannot take are left out and named, and the others stand. Refused as
    /// a whole, they would keep the robot from its handover, and so from work.
    #[test]
    fn settings_refused_do_not_cost_the_robot_its_handover() {
        let mut bad = drive();
        bad.loads[0].pinned.bands[0].low_mps = 0.6;
        let settings = RobotSettings {
            deviation: Some(DeviationLimits {
                path_mm: 500,
                heading_mrad: 785,
            }),
            drive: Some(Box::new(bad)),
            model: serde_json::from_value(serde_json::json!({
                "start_warning": { "warning_ms": 0 },
                "panel": { "long_press_ms": 10_000 },
            }))
            .unwrap(),
            deck: vec![slot("A1", &[4_000])],
        };
        let taken = RobotSettings {
            drive: None,
            model: serde_json::from_value(serde_json::json!({
                "panel": { "long_press_ms": 10_000 },
            }))
            .unwrap(),
            deck: Vec::new(),
            ..settings.clone()
        };
        assert_eq!(
            settings_from_pb(&settings_to_pb(&settings)),
            (
                taken.clone(),
                vec![
                    SettingRefused::new("start_warning.warning_ms", refusal::OUT_OF_RANGE),
                    SettingRefused::new("drive", refusal::OUT_OF_RANGE),
                    SettingRefused::new("deck", refusal::OUT_OF_RANGE),
                ]
            )
        );

        let msg = pb::InitRobot {
            robot_id: Uuid::new_v4().to_string(),
            boot_id: "boot-1".into(),
            robot_settings: Some(settings_to_pb(&settings)),
            robot_settings_hash: settings.hash(),
            ..Default::default()
        };
        let init = init_from_pb(&msg).expect("taken");
        assert_eq!(init.robot_settings, Some(taken.clone()));
        assert_eq!(init.robot_settings_hash, settings.hash());

        let sync = SyncRobot {
            robot_id: Uuid::new_v4(),
            hash: "h".into(),
            scope: SyncScope::RobotSettings { settings },
            fleet_epoch: "epoch-1".into(),
            generation: 1,
        };
        assert_eq!(
            sync_from_pb(&sync_to_pb(&sync)).map(|sync| sync.scope),
            Ok(SyncScope::RobotSettings { settings: taken })
        );
    }
}
