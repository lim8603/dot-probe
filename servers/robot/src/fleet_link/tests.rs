use chrono::FixedOffset;
use probe_fleet_interface_conduit::{CONTRACT_VERSION, pb};
use probe_robot::alarm::codes;
use probe_robot::types::Pose;
use probe_robot::{ActiveAlarms, AlarmTable, RobotModeState, RobotRunState};
use probe_runtime::control_thread::DutySample;
use uuid::Uuid;

use super::{Handover, Identity, Link, Observed};
use crate::boot::Boot;

const ROBOT: Uuid = Uuid::from_u128(0x5eed);
const WALL_MS: i64 = 1_760_000_000_000;

fn boot() -> Boot {
    Boot {
        id: Uuid::from_u128(0xb007),
        utc_offset: FixedOffset::east_opt(9 * 3600).unwrap(),
    }
}

fn link() -> Link {
    Link::new(
        Identity {
            robot_id: ROBOT,
            model: "virtual-amr".into(),
            capabilities: vec!["navigation".into(), "pio_rf".into()],
        },
        boot(),
        AlarmTable::catalog(),
    )
}

fn duty() -> DutySample {
    DutySample {
        run: RobotRunState::Idle,
        mode: RobotModeState::Manual,
        localized: true,
        battery: Some(0.42),
        ..DutySample::START
    }
}

fn frame(link: &Link, duty: DutySample, alarms: &ActiveAlarms) -> pb::RobotState {
    link.state(
        &Observed {
            pose: Pose::new(1.0, 2.0, 0.5),
            duty,
            alarms,
            load: Some(true),
        },
        WALL_MS,
    )
}

fn init(boot_id: &str, epoch: &str, layout_generation: u64) -> pb::InitRobot {
    pb::InitRobot {
        robot_id: ROBOT.to_string(),
        boot_id: boot_id.into(),
        fleet_epoch: epoch.into(),
        layout_generation,
        ..pb::InitRobot::default()
    }
}

fn sync(epoch: &str, generation: u64) -> pb::SyncRobot {
    pb::SyncRobot {
        robot_id: ROBOT.to_string(),
        hash: format!("h{generation}"),
        scope: Some(pb::sync_robot::Scope::Layout(pb::LayoutSync::default())),
        fleet_epoch: epoch.into(),
        generation,
    }
}

#[test]
fn the_announcement_names_this_boot_and_the_contract() {
    let announced = link().announcement(WALL_MS);
    assert_eq!(announced.robot_id, ROBOT.to_string());
    assert_eq!(announced.boot_id, boot().id.to_string());
    assert_eq!(announced.contract_version, CONTRACT_VERSION);
    assert_eq!(announced.model, "virtual-amr");
    assert_eq!(announced.capabilities, ["navigation", "pio_rf"]);
    assert_eq!(announced.announced_at_ms, WALL_MS);
    assert!(!announced.software_version.is_empty());
}

#[test]
fn the_state_frame_reports_what_holds_and_never_a_default() {
    let state = frame(&link(), duty(), &ActiveAlarms::default());
    assert_eq!(state.mode, i32::from(pb::OperatingMode::Manual));
    assert_eq!(state.battery, Some(f64::from(0.42_f32)));
    assert_eq!(state.localized, Some(true));
    assert_eq!(state.wall_clock_ms, Some(WALL_MS));
    assert_eq!(state.utc_offset_s, Some(9 * 3600));
    assert_eq!(state.boot_id, boot().id.to_string());
    assert_eq!(state.handover_boot_id, "", "no handover taken yet");
    assert_eq!((state.x, state.y, state.theta), (1.0, 2.0, 0.5));
    assert_eq!(
        state.layout_active,
        Some(pb::LayoutSlot::default()),
        "reported, and empty"
    );
    assert_eq!(state.layout_ready, Some(pb::LayoutSlot::default()));

    let unknown = DutySample {
        mode: RobotModeState::Unknown,
        localized: false,
        ..duty()
    };
    let state = frame(&link(), unknown, &ActiveAlarms::default());
    assert_eq!(
        state.mode,
        i32::from(pb::OperatingMode::Unspecified),
        "an unknown mode is not reported, never automatic"
    );
    assert_eq!(state.localized, Some(false));
}

#[test]
fn an_alarm_that_needs_a_person_says_so() {
    let mut alarms = ActiveAlarms::default();
    alarms.raise(codes::ESTOP_REQUESTED);
    alarms.raise(codes::LOCALIZATION_LOST);
    let state = frame(&link(), duty(), &alarms);
    let alarm = |code: probe_robot::AlarmCode| {
        state
            .alarms
            .iter()
            .find(|a| a.code == code.name())
            .unwrap()
            .clone()
    };
    let estop = alarm(codes::ESTOP_REQUESTED);
    assert_eq!(
        (estop.grade.as_str(), estop.recovery.as_str()),
        ("Emergency", "Manual")
    );
    let lost = alarm(codes::LOCALIZATION_LOST);
    assert_eq!(lost.recovery, "Auto", "clears once the pose is back");
}

#[test]
fn only_the_handover_of_this_boot_is_taken_and_reported_back() {
    let mut link = link();
    assert_eq!(
        link.take_init(&init("an-old-boot", "e1", 0)),
        Handover::OtherBoot
    );
    assert!(matches!(
        link.take_init(&pb::InitRobot::default()),
        Handover::Unreadable(_)
    ));
    let state = frame(&link, duty(), &ActiveAlarms::default());
    assert_eq!(state.handover_boot_id, "");

    let this_boot = boot().id.to_string();
    assert_eq!(link.take_init(&init(&this_boot, "e1", 0)), Handover::Taken);
    let state = frame(&link, duty(), &ActiveAlarms::default());
    assert_eq!(state.handover_boot_id, this_boot);
}

#[test]
fn an_update_is_taken_only_after_the_handover_from_its_fleet_run_and_newer() {
    let mut link = link();
    assert!(!link.take_sync(&sync("e1", 1)), "before the handover");
    link.take_init(&init(&boot().id.to_string(), "e1", 2));
    assert!(!link.take_sync(&sync("e0", 9)), "another fleet run");
    assert!(!link.take_sync(&sync("e1", 2)), "what the handover carried");
    assert!(link.take_sync(&sync("e1", 3)));
    assert!(!link.take_sync(&sync("e1", 3)), "the same update again");
    assert!(
        !link.take_sync(&pb::SyncRobot {
            scope: None,
            ..sync("e1", 4)
        }),
        "a scope the robot cannot read"
    );
}

#[test]
fn before_the_first_tick_the_battery_is_not_reported() {
    let state = frame(&link(), DutySample::START, &ActiveAlarms::default());
    assert_eq!(
        state.battery, None,
        "nothing read yet is not an empty battery"
    );
    assert_eq!(state.mode, i32::from(pb::OperatingMode::Unspecified));
}
