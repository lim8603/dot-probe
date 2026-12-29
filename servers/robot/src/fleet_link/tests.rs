use chrono::FixedOffset;
use probe_fleet_interface::equipment::{DoorPass, EquipmentStep, TransferDirection};
use probe_fleet_interface::handover::BundleNotice;
use probe_fleet_interface::handover::{AnnouncedLimits, CONTRACT_VERSION};
use probe_fleet_interface::{
    BUSY, CANCELLED, EMERGENCY_STOP, INITIALIZING, LAYOUT_MISMATCH, NO_HANDOVER, NOT_AUTOMATIC,
    PATH_DROPPED, PATH_FAILED, PATH_REFUSED, ScanRequest, ScanSource,
};
use probe_fleet_interface_conduit::{doors_to_pb, equipment_from_pb, equipment_to_pb, pb};
use probe_robot::WorkStage;
use probe_robot::alarm::codes;
use probe_robot::types::{Pose, RobotVelocity};
use probe_robot::{ActiveAlarms, AlarmTable, RobotFaultState, RobotModeState, RobotRunState};
use probe_runtime::control_thread::ControlCommand;
use probe_runtime::control_thread::DutySample;
use probe_world::protocol::{PinnedProtocol, ProtocolBody};
use probe_world::{
    BUNDLE_KIND_LAYOUT, LAYOUT_FORMAT, LAYOUT_FRAME, LayoutBundle, LayoutLink, LayoutNode,
    LinkDrive, node_constraint,
};
use uuid::Uuid;

use super::{
    CapFault, Dispatch, Handover, IN_HANDSHAKE, Identity, Job, Link, NotTaken, Observed, Orders,
    RobotOrder, Run, Stance, StopCause, bundle_ref, interrupt_ack,
};
use crate::boot::Boot;
use crate::payload_scan::PayloadRead;

/// A robot moved by hand on its task.
mod hand_moved;
mod model_settings;

const ROBOT: Uuid = Uuid::from_u128(0x5eed);
const WALL_MS: i64 = 1_760_000_000_000;
const MISSION: &str = "00000000-0000-0000-0000-00000000aaaa";
/// The Solution's migrations, which write the standard protocols.
const SEED: &str = probe_world::seeded::SOLUTION_MIGRATIONS;

/// A hardware ceiling with an axis left unbounded.
const HARDWARE: AnnouncedLimits = AnnouncedLimits {
    speed_mmps: Some(1_500),
    accel_mmps2: Some(800),
    decel_mmps2: Some(1_200),
    angular_accel_mradps2: Some(1_000),
    lateral_accel_mmps2: None,
    jerk_mmps3: Some(2_000),
    lateral_jerk_mmps3: None,
};

fn boot() -> Boot {
    Boot {
        id: Uuid::from_u128(0xb007),
        utc_offset: FixedOffset::east_opt(9 * 3600).unwrap(),
    }
}

fn link_with(capabilities: &[&str]) -> Link {
    Link::new(
        Identity {
            robot_id: ROBOT,
            model: "virtual-amr".into(),
            capabilities: capabilities.iter().map(|c| (*c).to_owned()).collect(),
            charges: true,
            senses_load: true,
            slots: Vec::new(),
            docking: crate::port_work::DockingModel::default(),
            corner_radius: None,
            hardware: HARDWARE,
        },
        boot(),
        AlarmTable::catalog(),
    )
}

fn link() -> Link {
    link_with(&["navigation", "pio_rf"])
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

/// A runtime ready for work: idle, automatic, no fault.
fn idle_automatic() -> DutySample {
    DutySample {
        run: RobotRunState::Idle,
        mode: RobotModeState::Automatic,
        localized: true,
        ..DutySample::START
    }
}

/// Offers a dispatch to a robot whose runtime is ready for work with nothing raised.
pub(super) trait Offer {
    fn offer(&mut self, msg: &pb::DispatchRequest) -> Dispatch;
}

impl Offer for Link {
    fn offer(&mut self, msg: &pb::DispatchRequest) -> Dispatch {
        self.take_dispatch(msg, &idle_automatic(), &ActiveAlarms::NONE)
    }
}

fn frame(link: &Link, duty: DutySample, alarms: &ActiveAlarms) -> pb::RobotState {
    frame_with(link, duty, alarms, None)
}

/// [`frame`], the alarms' params read from `alarm_params`.
fn frame_with(
    link: &Link,
    duty: DutySample,
    alarms: &ActiveAlarms,
    alarm_params: Option<&crate::alarm_params::AlarmParams>,
) -> pb::RobotState {
    link.state(&observed(duty, alarms, alarm_params), WALL_MS)
}

/// What a robot with nothing else to say senses.
fn observed<'a>(
    duty: DutySample,
    alarms: &'a ActiveAlarms,
    alarm_params: Option<&'a crate::alarm_params::AlarmParams>,
) -> Observed<'a> {
    Observed {
        pose: Pose::new(1.0, 2.0, 0.5),
        velocity: RobotVelocity::ZERO,
        duty,
        alarms,
        load: Some(true),
        slot_loads: &[],
        utc_offset_s: 9 * 3600,
        self_check: None,
        drive: None,
        field_stand_reach_m: None,
        counters_revision: None,
        alarm_params,
        link: None,
        ending_for_system_reset: false,
    }
}

fn state(link: &Link) -> pb::RobotState {
    frame(link, duty(), &ActiveAlarms::default())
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

fn this_boot() -> pb::InitRobot {
    init(&boot().id.to_string(), "e1", 0)
}

fn taken(handover: Handover) -> Orders {
    match handover {
        Handover::Taken(orders) => orders,
        other => panic!("expected the handover taken, got {other:?}"),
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

/// A layout on `map` whose node `B` stands at `bx`; its notice and bytes.
fn layout(map: &str, bx: f64) -> (BundleNotice, Vec<u8>) {
    published(&two_nodes(map, bx, Vec::new(), None, None))
}

/// A layout on `map` whose node `B` is a dock this robot drives into forward from
/// `A` and backs out of; its notice and bytes.
pub(super) fn docked(map: &str) -> (BundleNotice, Vec<u8>) {
    drawn_dock(map, 0.0, Some(std::f64::consts::PI))
}

/// A layout on `map` whose node `B` is a dock entered from `A` with the robot's
/// heading `into` off the way in, and left with it `out` off the way out; no way
/// out when `out` is `None`.
fn drawn_dock(map: &str, into: f64, out: Option<f64>) -> (BundleNotice, Vec<u8>) {
    let drive = |orientation| LinkDrive {
        orientation,
        precise: true,
        ..LinkDrive::default()
    };
    let mut bundle = two_nodes(
        map,
        2.0,
        vec![
            node_constraint::DOCK.to_owned(),
            node_constraint::NO_ROTATION.to_owned(),
        ],
        Some(drive(into)),
        out.map(drive),
    );
    if out.is_none() {
        bundle.links.retain(|l| l.from != "B");
    }
    published(&bundle)
}

/// Nodes `A` at the origin and `B` at `bx` with `constraints`, linked both ways.
fn two_nodes(
    map: &str,
    bx: f64,
    constraints: Vec<String>,
    a_to_b: Option<LinkDrive>,
    b_to_a: Option<LinkDrive>,
) -> LayoutBundle {
    let node = |id: &str, x: f64, constraints: Vec<String>| LayoutNode {
        id: id.into(),
        x,
        y: 0.0,
        theta: 0.0,
        z: None,
        constraints,
        service_point: false,
        enabled: true,
        arrival_radius: None,
    };
    let link = |from: &str, to: &str, drive| LayoutLink {
        trajectory: None,
        id: format!("{from}-{to}"),
        from: from.into(),
        to: to.into(),
        speed_limit: None,
        cost: None,
        drive,
        enabled: true,
    };
    LayoutBundle {
        format: LAYOUT_FORMAT.into(),
        map: map.into(),
        frame: LAYOUT_FRAME.into(),
        nodes: vec![node("A", 0.0, Vec::new()), node("B", bx, constraints)],
        links: vec![link("A", "B", a_to_b), link("B", "A", b_to_a)],
        node_arrival_radius: probe_world::DEFAULT_NODE_ARRIVAL_RADIUS_M,
    }
}

/// `bundle`'s notice and bytes.
fn published(bundle: &LayoutBundle) -> (BundleNotice, Vec<u8>) {
    let bytes = bundle.to_bytes();
    let id = bundle.identity();
    (
        BundleNotice {
            kind: BUNDLE_KIND_LAYOUT.into(),
            map: id.map,
            hash: id.hash,
            size: bytes.len() as u64,
            url: "https://fleet/files".into(),
        },
        bytes,
    )
}

fn notice_pb(notice: &BundleNotice) -> pb::BundleNotice {
    pb::BundleNotice {
        kind: notice.kind.clone(),
        map: notice.map.clone(),
        hash: notice.hash.clone(),
        size: notice.size,
        url: notice.url.clone(),
    }
}

fn layout_ref(notice: &BundleNotice) -> pb::LayoutRef {
    pb::LayoutRef {
        map: notice.map.clone(),
        hash: notice.hash.clone(),
    }
}

/// A link handed over for this boot and running on layout `on`.
pub(super) fn ready(on: &(BundleNotice, Vec<u8>)) -> Link {
    let mut link = link();
    let orders = taken(link.take_init(&pb::InitRobot {
        layout_current: Some(notice_pb(&on.0)),
        ..this_boot()
    }));
    assert_eq!(
        orders.fetch,
        std::slice::from_ref(&on.0),
        "fetch the current layout"
    );
    assert!(link.receive_layout(&on.0, &on.1).unwrap(), "switched on");
    link
}

fn navigate(task: &str, mission: &str, route: &[&str], on: &BundleNotice) -> pb::DispatchRequest {
    pb::DispatchRequest {
        task_id: task.into(),
        task_type: "navigate".into(),
        mission_id: mission.into(),
        attempt: 2,
        route: route.iter().map(|n| (*n).to_owned()).collect(),
        layout: Some(layout_ref(on)),
        ..pb::DispatchRequest::default()
    }
}

pub(super) fn task(n: u128) -> String {
    Uuid::from_u128(n).to_string()
}

/// Takes `msg` up and returns the take.
fn take(link: &mut Link, msg: &pb::DispatchRequest) -> Run {
    match link.offer(msg) {
        Dispatch::Take(job) => job.run,
        other => panic!("expected the task taken, got {other:?}"),
    }
}

pub(super) fn interrupt(kind: pb::InterruptKind, task_id: &str) -> pb::InterruptRequest {
    pb::InterruptRequest {
        request_id: "r".into(),
        kind: kind.into(),
        task_id: task_id.into(),
        ..Default::default()
    }
}

/// The transfer protocol as the Solution seeds it.
fn transfer_protocol() -> ProtocolBody {
    probe_world::protocol::seeded_body(SEED, "Probe standard transfer IR").unwrap()
}

pub(super) fn pick(
    task: &str,
    protocol: Option<PinnedProtocol>,
    on: &BundleNotice,
) -> pb::DispatchRequest {
    port_task(task, TransferDirection::Receive, protocol, on)
}

fn port_task(
    task: &str,
    direction: TransferDirection,
    protocol: Option<PinnedProtocol>,
    on: &BundleNotice,
) -> pb::DispatchRequest {
    let step = EquipmentStep {
        slot: None,
        midway: false,
        already_docked: false,
        equipment_id: "stocker-1".into(),
        port: "A1".into(),
        contact_node: "B".into(),
        level: None,
        contact_offset: None,
        dock_tolerance: None,
        direction: Some(direction),
        protocol,
        comm_id: Some("STK02A".into()),
        retries: 0,
    };
    pb::DispatchRequest {
        task_type: match direction {
            TransferDirection::Receive => "pick",
            TransferDirection::Deliver => "drop",
        }
        .into(),
        equipment: Some(equipment_to_pb(&step)),
        ..navigate(task, MISSION, &["A", "B"], on)
    }
}

/// A charge at the standard charger, worked over the robot's own PIO module.
fn charge(task: &str, on: &BundleNotice) -> pb::DispatchRequest {
    let body = probe_world::protocol::seeded_body(SEED, "Probe standard charger").unwrap();
    let mut request = port_task(
        task,
        TransferDirection::Receive,
        Some(PinnedProtocol::new(
            "c-1".into(),
            2,
            "RF".into(),
            false,
            body,
        )),
        on,
    );
    let mut step = equipment_from_pb(request.equipment.as_ref().unwrap()).unwrap();
    step.direction = None;
    request.equipment = Some(equipment_to_pb(&step));
    request.task_type = "charge".into();
    request
}

pub(super) fn rf_protocol() -> PinnedProtocol {
    PinnedProtocol::new("p-1".into(), 2, "RF".into(), false, transfer_protocol())
}

/// The standard transfer without signals, as the Solution seeds it.
fn rack_protocol() -> PinnedProtocol {
    let body =
        probe_world::protocol::seeded_body(SEED, "Probe standard signal-less transfer").unwrap();
    PinnedProtocol::new("p-2".into(), 1, "NONE".into(), false, body)
}

#[test]
fn the_announcement_names_this_boot_and_the_contract() {
    let announced = link().announcement(WALL_MS);
    assert_eq!(announced.robot_id, ROBOT.to_string());
    assert_eq!(announced.boot_id, boot().id.to_string());
    assert_eq!(
        announced.contract_version, CONTRACT_VERSION,
        "it drives a route only as far as released, a rejoin, and the fleet's speed cap"
    );
    assert_eq!(announced.model, "virtual-amr");
    assert_eq!(announced.capabilities, ["navigation", "pio_rf"]);
    assert_eq!(announced.announced_at_ms, WALL_MS);
    assert!(!announced.software_version.is_empty());
    let drive = announced.drive.expect("how it drives into a dock");
    assert_eq!(
        (
            drive.kinematics,
            drive.transfer_sides_mrad,
            drive.depart_mrad
        ),
        (pb::Kinematics::Differential as i32, vec![], 87),
        "a differential robot with one face at the front, its depart tolerance 5 degrees"
    );
    let hardware = announced.hardware.expect("what its hardware can do at all");
    assert_eq!(
        (
            hardware.speed_mmps,
            hardware.decel_mmps2,
            hardware.lateral_accel_mmps2,
            hardware.lateral_jerk_mmps3
        ),
        (Some(1_500), Some(1_200), None, None),
        "each axis as the robot bounds it, an unbounded one absent"
    );
}

#[test]
fn the_announced_drive_is_what_the_robot_judges_a_dock_by() {
    use crate::port_work::DockingModel;
    use probe_fleet_interface::{AnnouncedDrive, Kinematics};
    use probe_robot::types::{KinematicsModel, TransferSide};

    let model = DockingModel {
        sides: vec![
            TransferSide {
                angle_rad: std::f64::consts::PI,
            },
            TransferSide {
                angle_rad: -std::f64::consts::FRAC_PI_2,
            },
        ],
        kinematics: KinematicsModel::Mecanum,
        ..DockingModel::default()
    };
    let mut tuned = model.clone();
    tuned.tuning.depart_rad = 0.0123;
    let mut curving = model.clone();
    curving.tuning.curve_lateral_accel = Some(0.5);

    assert_eq!(
        model.announced(),
        Some(AnnouncedDrive {
            follows_curves: false,
            joins_links: true,
            stops_on_links: false,
            takes_speed_caps: true,
            kinematics: Kinematics::Mecanum,
            transfer_sides_mrad: vec![3142, -1571],
            depart_mrad: 87,
        })
    );
    assert_eq!(tuned.announced().unwrap().depart_mrad, 12);
    assert!(
        curving.announced().unwrap().follows_curves,
        "a model with a lateral limit follows curves"
    );
}

#[test]
fn the_state_frame_reports_the_local_offset_in_use_when_it_is_sent() {
    let link = link();
    let at = |utc_offset_s| {
        link.state(
            &Observed {
                pose: Pose::new(0.0, 0.0, 0.0),
                velocity: RobotVelocity::ZERO,
                duty: duty(),
                alarms: &ActiveAlarms::default(),
                load: None,
                slot_loads: &[],
                utc_offset_s,
                self_check: None,
                drive: None,
                field_stand_reach_m: None,
                counters_revision: None,
                alarm_params: None,
                link: None,
                ending_for_system_reset: false,
            },
            WALL_MS,
        )
    };
    let (winter, summer) = (at(3600), at(7200));
    assert_eq!(winter.boot_id, summer.boot_id);
    assert_eq!(
        (winter.utc_offset_s, summer.utc_offset_s),
        (Some(3600), Some(7200)),
        "not the offset the boot found"
    );
}

#[test]
fn the_state_frame_reports_what_holds_and_never_a_default() {
    let state = state(&link());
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
    assert!(!state.paused);

    let unknown = DutySample {
        mode: RobotModeState::Unknown,
        localized: false,
        held: true,
        ..duty()
    };
    let state = frame(&link(), unknown, &ActiveAlarms::default());
    assert_eq!(
        state.mode,
        i32::from(pb::OperatingMode::Unspecified),
        "an unknown mode is not reported, never automatic"
    );
    assert_eq!(state.localized, Some(false));
    assert!(state.paused, "held by the fleet");
}

/// The fleet hears of a block at the grade it has in the robot: a warning that lets work
/// in, and once it lasts a danger that keeps it away.
#[test]
fn the_state_frame_grades_a_block_by_how_long_it_lasts() {
    let mut raised = ActiveAlarms::of(&[codes::SAFETY_FIELD_SW_PROTECTIVE]);
    for (long, grade) in [(false, "Warning"), (true, "Danger")] {
        raised.set_blocked_long(long);
        let alarms = frame(&link(), idle_automatic(), &raised).alarms;
        let [alarm] = alarms.as_slice() else {
            panic!("one alarm: {alarms:?}");
        };
        assert_eq!(alarm.code, "SAFETY_FIELD_SW_PROTECTIVE");
        assert_eq!(
            (alarm.grade.as_str(), alarm.blocks_work),
            (grade, Some(long))
        );
        assert_eq!(alarm.recovery, "Auto");
    }
}

#[test]
fn the_state_frame_says_what_the_robot_is_doing_and_which_alarms_keep_work_away() {
    let on = docked("f1");
    let mut link = ready(&on);
    let at = |link: &Link, run| {
        frame(
            link,
            DutySample {
                run,
                ..idle_automatic()
            },
            &ActiveAlarms::NONE,
        )
        .run_state()
    };
    let mut raised = ActiveAlarms::NONE;
    raised.raise(codes::LOCALIZATION_LOST);
    raised.raise(codes::BATTERY_SOC_WARNING);
    let words = frame(&link, idle_automatic(), &raised)
        .alarms
        .into_iter()
        .map(|a| (a.code.clone(), a.blocks_work, a.category()))
        .collect::<Vec<_>>();
    assert_eq!(
        words,
        [
            (
                "BATTERY_SOC_WARNING".to_owned(),
                Some(false),
                pb::AlarmCategory::Power
            ),
            (
                "LOCALIZATION_LOST".to_owned(),
                Some(true),
                pb::AlarmCategory::Localization
            ),
        ]
    );

    assert_eq!(
        at(&link, RobotRunState::Initializing),
        pb::RunState::Initializing
    );
    assert_eq!(at(&link, RobotRunState::Idle), pb::RunState::Idle);
    assert_eq!(at(&link, RobotRunState::Avoiding), pb::RunState::Navigating);
    let run = take(&mut link, &pick(&task(1), Some(rf_protocol()), &on.0));
    assert_eq!(
        at(&link, RobotRunState::Idle),
        pb::RunState::Navigating,
        "on the task between its drives"
    );
    assert!(link.begin_handshake(run));
    assert_eq!(
        at(&link, RobotRunState::Idle),
        pb::RunState::Working,
        "at the port, in the handshake"
    );
    assert_eq!(
        at(&link, RobotRunState::Navigating),
        pb::RunState::Navigating
    );
}

/// The robot and the fleet each own their mode and run words, and the link carries
/// them over the wire; a word that drifted on the way would report a real robot
/// wrongly and silently. So each word listed here, every mode and run word the robot
/// has, reaches the fleet as the same word, and the fleet's verdict on giving it work
/// is the robot's own. The robot's enums are non-exhaustive outside their crate, so a
/// word added there is not caught here: add it to these lists with it.
#[test]
fn every_mode_and_run_word_reaches_the_fleet_as_the_same_word() {
    use probe_fleet_interface::state as fleet;
    use probe_fleet_interface_conduit::from_pb_state;

    let link = link();
    let modes = [
        (RobotModeState::Automatic, fleet::RobotModeState::Automatic),
        (
            RobotModeState::SemiAutomatic,
            fleet::RobotModeState::SemiAutomatic,
        ),
        (RobotModeState::Manual, fleet::RobotModeState::Manual),
        (
            RobotModeState::Maintenance,
            fleet::RobotModeState::Maintenance,
        ),
        // Not reported: the fleet reads it as Unknown, which keeps the robot out of work.
        (RobotModeState::Unknown, fleet::RobotModeState::Unknown),
    ];
    for (mode, want) in modes {
        let duty = DutySample {
            mode,
            ..idle_automatic()
        };
        let read = from_pb_state(&frame(&link, duty, &ActiveAlarms::NONE)).mode;
        assert_eq!(read, want, "{mode}");
        assert_eq!(
            read.is_automatic(),
            mode.is_automatic(),
            "the work verdict for {mode} changed on the way"
        );
    }

    let runs = [
        (
            RobotRunState::Initializing,
            fleet::RobotRunState::Initializing,
        ),
        (RobotRunState::Idle, fleet::RobotRunState::Idle),
        (RobotRunState::Navigating, fleet::RobotRunState::Navigating),
        // The fleet has no avoiding: to it an avoiding robot is driving.
        (RobotRunState::Avoiding, fleet::RobotRunState::Navigating),
        (RobotRunState::Working, fleet::RobotRunState::Working),
    ];
    for (run, want) in runs {
        let duty = DutySample {
            run,
            ..idle_automatic()
        };
        let read = from_pb_state(&frame(&link, duty, &ActiveAlarms::NONE)).run_state;
        assert_eq!(read, want, "{run}");
    }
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
    assert_eq!(state(&link).handover_boot_id, "");

    let orders = taken(link.take_init(&this_boot()));
    assert_eq!(
        orders.robot,
        [RobotOrder::Hold(false)],
        "not held: the robot goes on"
    );
    assert_eq!(state(&link).handover_boot_id, boot().id.to_string());
}

/// The fleet's reasons for giving the robot no work are kept from each handover of
/// this boot, the next one's replacing them; another boot's leaves them as they are.
#[test]
fn the_reasons_the_fleet_gives_no_work_are_kept_from_each_handover() {
    let mut link = link();
    assert!(link.not_ready().is_empty(), "no handover yet");
    let refused = pb::InitRobot {
        not_ready: vec!["layout_mismatch".into(), "clock_off".into()],
        ..this_boot()
    };
    taken(link.take_init(&refused));
    assert_eq!(link.not_ready(), ["layout_mismatch", "clock_off"]);

    let other = pb::InitRobot {
        not_ready: Vec::new(),
        ..init("an-old-boot", "e1", 0)
    };
    assert_eq!(link.take_init(&other), Handover::OtherBoot);
    assert_eq!(
        link.not_ready(),
        ["layout_mismatch", "clock_off"],
        "another boot's handover is left"
    );

    taken(link.take_init(&this_boot()));
    assert!(link.not_ready().is_empty(), "ready from the next handover");
}

#[test]
fn an_update_is_taken_only_after_the_handover_from_its_fleet_run_and_newer() {
    let mut link = link();
    assert!(
        link.take_sync(&sync("e1", 1)).is_none(),
        "before the handover"
    );
    link.take_init(&init(&boot().id.to_string(), "e1", 2));
    assert!(
        link.take_sync(&sync("e0", 9)).is_none(),
        "another fleet run"
    );
    assert!(
        link.take_sync(&sync("e1", 2)).is_none(),
        "what the handover carried"
    );
    assert!(link.take_sync(&sync("e1", 3)).is_some());
    assert!(
        link.take_sync(&sync("e1", 3)).is_none(),
        "the same update again"
    );
    assert!(
        link.take_sync(&pb::SyncRobot {
            scope: None,
            ..sync("e1", 4)
        })
        .is_none(),
        "a scope the robot cannot read"
    );
}

#[test]
fn a_layout_update_names_the_bundles_to_fetch_once_per_hash() {
    let on = layout("f1", 2.0);
    let next = layout("f1", 3.0);
    let mut link = ready(&on);
    let update = |generation: u64, hash: &str| pb::SyncRobot {
        hash: hash.into(),
        scope: Some(pb::sync_robot::Scope::Layout(pb::LayoutSync {
            current: Some(notice_pb(&on.0)),
            next: Some(notice_pb(&next.0)),
        })),
        ..sync("e1", generation)
    };
    let orders = link.take_sync(&update(1, "x")).unwrap();
    assert_eq!(
        orders.fetch,
        std::slice::from_ref(&next.0),
        "only what it lacks"
    );
    let orders = link.take_sync(&update(2, "x")).unwrap();
    assert!(orders.fetch.is_empty(), "the same scope again");
    link.receive_layout(&next.0, &next.1).unwrap();
    assert_eq!(
        state(&link).layout_ready.unwrap().layout,
        Some(layout_ref(&next.0))
    );
}

#[test]
fn a_bundle_is_fetched_once_from_where_the_latest_notice_says_while_it_is_wanted() {
    let handover = |current: &BundleNotice| pb::InitRobot {
        layout_current: Some(notice_pb(current)),
        ..this_boot()
    };
    let on = layout("f1", 2.0);
    let bundle = bundle_ref(&on.0);
    let mut link = link();
    let orders = taken(link.take_init(&handover(&on.0)));
    assert!(link.start_fetch(&orders.fetch[0]));
    assert!(!link.start_fetch(&on.0), "one fetch per bundle");
    assert_eq!(link.fetch_next(&bundle), Some(on.0.clone()));

    let moved = BundleNotice {
        url: "https://standby/files".into(),
        ..on.0.clone()
    };
    taken(link.take_init(&handover(&moved)));
    assert_eq!(
        link.fetch_next(&bundle).unwrap().url,
        moved.url,
        "from the listener of the fleet that took over"
    );
    link.receive_layout(&moved, &on.1).unwrap();
    assert_eq!(link.fetch_next(&bundle), None, "received");

    let next = layout("f1", 3.0);
    taken(link.take_init(&handover(&next.0)));
    assert!(link.start_fetch(&next.0));
    taken(link.take_init(&handover(&layout("f1", 4.0).0)));
    assert_eq!(
        link.fetch_next(&bundle_ref(&next.0)),
        None,
        "the fleet let it go"
    );
    taken(link.take_init(&handover(&next.0)));
    assert!(link.start_fetch(&next.0), "a later notice starts it again");

    let nowhere = BundleNotice {
        url: String::new(),
        ..next.0.clone()
    };
    taken(link.take_init(&handover(&nowhere)));
    assert_eq!(
        link.fetch_next(&bundle_ref(&next.0)),
        None,
        "the fleet serves no bundles"
    );
    assert!(!link.start_fetch(&nowhere));
}

#[test]
fn work_waits_for_the_handover_of_this_boot() {
    let on = layout("f1", 2.0);
    let mut link = link();
    assert_eq!(
        link.offer(&navigate(&task(1), MISSION, &[], &on.0)),
        Dispatch::Refuse(NO_HANDOVER.to_owned())
    );
    assert_eq!(state(&link).executing_task, "");
}

#[test]
fn work_waits_for_the_robots_state_and_alarms_with_a_reason_for_each() {
    let on = layout("f1", 2.0);
    let mut link = ready(&on);
    let mut lost = ActiveAlarms::NONE;
    lost.raise(codes::LOCALIZATION_LOST);
    let mut slowed = ActiveAlarms::NONE;
    slowed.raise(codes::LOCALIZATION_DEGRADED);
    slowed.raise(codes::BATTERY_SOC_WARNING);
    let work = navigate(&task(1), MISSION, &["A", "B"], &on.0);

    for (duty, alarms, reason) in [
        (
            DutySample {
                run: RobotRunState::Initializing,
                ..idle_automatic()
            },
            ActiveAlarms::NONE,
            INITIALIZING,
        ),
        (
            DutySample {
                mode: RobotModeState::Manual,
                ..idle_automatic()
            },
            ActiveAlarms::NONE,
            NOT_AUTOMATIC,
        ),
        (
            DutySample {
                fault: RobotFaultState::EmergencyStop,
                ..idle_automatic()
            },
            ActiveAlarms::NONE,
            EMERGENCY_STOP,
        ),
        (
            DutySample {
                run: RobotRunState::Navigating,
                ..idle_automatic()
            },
            ActiveAlarms::NONE,
            BUSY,
        ),
        (idle_automatic(), lost, "alarm:LOCALIZATION_LOST"),
    ] {
        assert_eq!(
            link.take_dispatch(&work, &duty, &alarms),
            Dispatch::Refuse(reason.to_owned())
        );
        assert_eq!(state(&link).executing_task, "", "{reason}: nothing taken");
    }
    assert!(
        matches!(
            link.take_dispatch(&work, &idle_automatic(), &slowed),
            Dispatch::Take(_)
        ),
        "caution and warning let work in"
    );
}

#[test]
fn the_links_own_reasons_come_before_the_robots_state() {
    let on = layout("f1", 2.0);
    let starting = DutySample {
        run: RobotRunState::Initializing,
        ..idle_automatic()
    };
    assert_eq!(
        link().take_dispatch(
            &navigate(&task(1), MISSION, &["A", "B"], &on.0),
            &starting,
            &ActiveAlarms::NONE
        ),
        Dispatch::Refuse(NO_HANDOVER.to_owned())
    );
}

#[test]
fn work_at_a_port_with_no_route_waits_for_the_robot_as_a_drive_does() {
    let on = docked("f1");
    let mut link = ready(&on);
    let at_the_port = pb::DispatchRequest {
        route: Vec::new(),
        ..pick(&task(1), Some(rf_protocol()), &on.0)
    };
    let starting = DutySample {
        run: RobotRunState::Initializing,
        ..idle_automatic()
    };
    assert_eq!(
        link.take_dispatch(&at_the_port, &starting, &ActiveAlarms::NONE),
        Dispatch::Refuse(INITIALIZING.to_owned()),
        "the docking drive needs the runtime too"
    );
    let Dispatch::Take(job) = link.offer(&at_the_port) else {
        panic!("taken once started");
    };
    assert!(job.path.is_empty() && job.equipment.is_some());
}

#[test]
fn a_copy_of_the_task_held_is_answered_whatever_the_robot_is_doing() {
    let on = layout("f1", 2.0);
    let mut link = ready(&on);
    let work = navigate(&task(1), MISSION, &["A", "B"], &on.0);
    take(&mut link, &work);
    let mut lost = ActiveAlarms::NONE;
    lost.raise(codes::LOCALIZATION_LOST);
    let driving = DutySample {
        run: RobotRunState::Navigating,
        ..idle_automatic()
    };
    assert_eq!(
        link.take_dispatch(&work, &driving, &lost),
        Dispatch::Held,
        "the fleet's late copy is not new work"
    );
}

#[test]
fn a_task_is_read_on_the_layout_switched_on_and_taken_once() {
    let on = layout("f1", 2.0);
    let other = layout("f1", 9.0);
    let mut link = ready(&on);

    for (route, layout) in [(&["A", "B"][..], &other.0), (&["A", "Z"][..], &on.0)] {
        assert_eq!(
            link.offer(&navigate(&task(1), MISSION, route, layout)),
            Dispatch::Refuse(LAYOUT_MISMATCH.to_owned()),
            "{route:?}"
        );
    }
    let unplanned = pb::DispatchRequest {
        layout: None,
        ..navigate(&task(1), MISSION, &["A"], &on.0)
    };
    assert_eq!(
        link.offer(&unplanned),
        Dispatch::Refuse(LAYOUT_MISMATCH.to_owned()),
        "a path planned on no layout"
    );

    let Dispatch::Take(job) = link.offer(&navigate(&task(1), MISSION, &["A", "B"], &on.0)) else {
        panic!("the task is taken");
    };
    assert_eq!(job.task_id, Uuid::from_u128(1));
    assert_eq!(
        job.path.iter().map(|w| (w.x, w.y)).collect::<Vec<_>>(),
        [(0.0, 0.0), (2.0, 0.0)],
        "coordinates from the layout switched on"
    );
    assert_eq!(job.equipment, None);
    let state = state(&link);
    assert_eq!(
        (
            state.executing_task.as_str(),
            state.executing_mission.as_str()
        ),
        (task(1).as_str(), MISSION)
    );

    assert_eq!(
        link.offer(&navigate(&task(1), MISSION, &["A", "B"], &on.0)),
        Dispatch::Held,
        "a copy is answered, not taken again"
    );
    assert!(matches!(
        link.offer(&navigate(&task(2), MISSION, &["B"], &on.0)),
        Dispatch::Refuse(reason) if reason == BUSY
    ));
}

#[test]
fn a_completed_task_joins_its_missions_finished_ones() {
    let on = layout("f1", 2.0);
    let mut link = ready(&on);
    let one = take(&mut link, &navigate(&task(1), MISSION, &["B"], &on.0));
    assert!(link.completed(one));
    assert!(!link.completed(one), "once");
    let after = state(&link);
    assert_eq!(after.executing_task, "");
    assert_eq!(after.executing_mission, MISSION, "kept for its next task");
    assert_eq!(after.completed_tasks, [task(1)]);
    assert_eq!(
        link.offer(&navigate(&task(1), MISSION, &["B"], &on.0)),
        Dispatch::Held,
        "a finished task offered again"
    );

    let two = take(&mut link, &navigate(&task(2), MISSION, &["A"], &on.0));
    assert_eq!(state(&link).completed_tasks, [task(1)]);
    assert!(link.completed(two));
    let other_mission = "00000000-0000-0000-0000-00000000bbbb";
    link.offer(&navigate(&task(3), other_mission, &["B"], &on.0));
    assert!(
        state(&link).completed_tasks.is_empty(),
        "a new mission starts over"
    );
}

/// Tasks outside any mission, such as the fleet's moves aside, do not pile up in
/// the state frame: each frame would grow by one, past what the link carries. The
/// last one finished stays, so a late copy of it is still answered, not taken.
#[test]
fn tasks_outside_any_mission_leave_only_the_last_finished_one() {
    let on = layout("f1", 2.0);
    let mut link = ready(&on);
    for n in 1..=300 {
        let to = if n % 2 == 0 { "A" } else { "B" };
        let run = take(&mut link, &navigate(&task(n), "", &[to], &on.0));
        assert!(link.completed(run));
    }
    assert_eq!(state(&link).completed_tasks, [task(300)]);
    assert_eq!(
        link.offer(&navigate(&task(300), "", &["A"], &on.0)),
        Dispatch::Held,
        "the last one offered again"
    );
}

#[test]
fn a_task_given_up_is_ended_once_with_its_attempt() {
    let on = layout("f1", 2.0);
    let mut link = ready(&on);
    let one = take(&mut link, &navigate(&task(1), MISSION, &["B"], &on.0));
    let ended = link.failed(one, PATH_FAILED, None, None).unwrap();
    assert_eq!(
        (ended.task_id.as_str(), ended.error.as_str(), ended.attempt),
        (task(1).as_str(), PATH_FAILED, 2)
    );
    assert_eq!(state(&link).executing_task, "");
    assert_eq!(
        link.failed(one, PATH_FAILED, None, None),
        None,
        "no longer on it"
    );
}

#[test]
fn a_failed_task_rides_every_state_frame_until_the_next_dispatch_is_taken() {
    use probe_fleet_interface::equipment::{
        HandshakeCause, HandshakeFailure, PayloadHolder, TransferPhase,
    };
    let on = layout("f1", 2.0);
    let mut link = ready(&on);
    assert_eq!(state(&link).last_failure, None, "nothing ended yet");

    let one = take(&mut link, &navigate(&task(1), MISSION, &["B"], &on.0));
    let handshake = HandshakeFailure {
        phase: TransferPhase::During,
        stage: 2,
        branch: None,
        cause: Some(HandshakeCause::EquipmentDelay),
        retries_used: 1,
        payload: PayloadHolder::Unknown,
    };
    let ended = link
        .failed(one, PATH_FAILED, Some(&handshake), None)
        .unwrap();
    for _ in 0..3 {
        let frame = state(&link);
        assert_eq!(frame.executing_task, "");
        assert_eq!(
            frame.last_failure.as_ref(),
            Some(&ended),
            "the frame that shows the robot off the task says why, handshake and all"
        );
    }

    take(&mut link, &navigate(&task(2), MISSION, &["A"], &on.0));
    assert_eq!(
        state(&link).last_failure,
        None,
        "the next dispatch settles it"
    );
}

/// What was read of a payload rides every frame until the next dispatch, past a restart
/// too, and only the take the robot is on has a reading.
#[test]
fn a_reading_rides_every_state_frame_until_the_next_dispatch_is_taken() {
    let on = layout("f1", 2.0);
    let mut link = ready(&on);
    let one = take(&mut link, &navigate(&task(1), MISSION, &["B"], &on.0));
    let read = PayloadRead {
        id: Some("C-1".to_owned()),
        source: Some(ScanSource::Rfid),
        tries: 2,
    };
    assert_eq!(state(&link).last_scan, None);
    assert!(link.scanned(one, read.clone()));
    let report = pb::ScanReport {
        task_id: task(1),
        attempt: 2,
        slot: String::new(),
        id: "C-1".to_owned(),
        source: pb::ScanSource::Rfid.into(),
        tries: 2,
        moment: pb::ScanMoment::Seated.into(),
    };
    assert_eq!(state(&link).last_scan.as_ref(), Some(&report));
    assert!(link.completed(one));
    assert_eq!(state(&link).last_scan.as_ref(), Some(&report));
    assert!(!link.scanned(one, PayloadRead::default()), "off the task");
    assert_eq!(state(&link).last_scan.as_ref(), Some(&report));

    let mut restarted = ready(&on);
    restarted.restore(&link.kept());
    assert_eq!(state(&restarted).last_scan.as_ref(), Some(&report));
    take(&mut restarted, &navigate(&task(2), MISSION, &["A"], &on.0));
    assert_eq!(state(&restarted).last_scan, None);
    assert_eq!(restarted.kept().last_scan, None);
}

/// A pick is asked to read; what else a dispatch asks to read is left out.
#[test]
fn only_a_pick_reads_what_the_dispatch_asks() {
    let on = docked("f1");
    let asked = ScanRequest {
        sources: vec![ScanSource::Qr],
        tries: 3,
    };
    let scan_of = |mut msg: pb::DispatchRequest| {
        msg.scan = Some(probe_fleet_interface_conduit::scan_to_pb(&asked));
        match ready(&on).take_dispatch(&msg, &idle_automatic(), &ActiveAlarms::NONE) {
            Dispatch::Take(job) => job.scan,
            other => panic!("the work was not taken: {other:?}"),
        }
    };
    let picks = scan_of(pick(&task(1), Some(rf_protocol()), &on.0));
    assert_eq!(picks, Some(asked.clone()));
    assert_eq!(scan_of(navigate(&task(2), MISSION, &["B"], &on.0)), None);
}

#[test]
fn an_earlier_take_cannot_end_the_task_taken_again() {
    let on = layout("f1", 2.0);
    let mut link = ready(&on);
    let mut first = navigate(&task(1), MISSION, &["B"], &on.0);
    first.attempt = 1;
    let old = take(&mut link, &first);
    link.take_interrupt(&interrupt(pb::InterruptKind::CancelTask, &task(1)))
        .unwrap();
    // The runtime stands the robot, and the take ends cancelled.
    link.failed(old, CANCELLED, None, None).unwrap();
    let mut second = first.clone();
    second.attempt = 2;
    let new = take(&mut link, &second);

    assert_eq!(link.failed(old, PATH_REFUSED, None, None), None);
    assert!(!link.completed(old));
    assert!(!link.begin_handshake(old));
    assert!(link.on(new) && !link.on(old));
    let after = state(&link);
    assert_eq!(
        (after.executing_task.as_str(), after.completed_tasks.len()),
        (task(1).as_str(), 0),
        "the new take runs on"
    );
    let ended = link.failed(new, PATH_FAILED, None, None).unwrap();
    assert_eq!((ended.error.as_str(), ended.attempt), (PATH_FAILED, 2));
    assert_eq!(
        link.failed(new, PATH_FAILED, None, None),
        None,
        "ended once"
    );
}

#[test]
fn a_link_started_again_reports_the_work_kept_but_not_the_task_it_was_on() {
    let on = layout("f1", 2.0);
    let mut before = ready(&on);
    let one = take(&mut before, &navigate(&task(1), MISSION, &["B"], &on.0));
    assert!(before.completed(one));
    take(&mut before, &navigate(&task(2), MISSION, &["A"], &on.0));

    let mut after = ready(&on);
    after.restore(&before.kept());
    let frame = state(&after);
    assert_eq!(
        (
            frame.executing_task.as_str(),
            frame.executing_mission.as_str(),
            frame.completed_tasks.as_slice()
        ),
        ("", MISSION, [task(1)].as_slice()),
        "the finished task is reported again; the one it was on went with the stop"
    );
    assert_eq!(
        after.offer(&navigate(&task(1), MISSION, &["B"], &on.0)),
        Dispatch::Held,
        "a late copy of the finished task is answered, not run again"
    );
}

#[test]
fn a_link_started_again_reports_the_task_it_ended_before() {
    let on = layout("f1", 2.0);
    let mut before = ready(&on);
    let one = take(&mut before, &navigate(&task(1), MISSION, &["B"], &on.0));
    let ended = before.failed(one, PATH_FAILED, None, None).unwrap();

    let mut after = ready(&on);
    after.restore(&before.kept());
    let frame = state(&after);
    assert_eq!(frame.executing_task, "");
    assert_eq!(
        frame.last_failure.as_ref(),
        Some(&ended),
        "why the task ended still reaches the fleet"
    );
}

#[tokio::test]
async fn a_path_that_ends_before_its_watcher_first_looks_still_ends_as_it_did() {
    use probe_robot::runtime::RuntimeEvent;
    use probe_robot::{LegFault, PathFault};

    type Ending = fn(Uuid) -> RuntimeEvent;
    let failed: Ending = |task_id| RuntimeEvent::NavigationFailed {
        task_id,
        fault: PathFault {
            leg: 0,
            fault: LegFault::Kinematics,
        },
        retried: false,
    };
    let endings: [(Ending, _); 7] = [
        (
            |task_id| RuntimeEvent::NavigationCompleted { task_id },
            Ok(super::mqtt::Driven::Completed {
                marker_writes: None,
            }),
        ),
        (
            |task_id| RuntimeEvent::NavigationRefused { task_id },
            Err(PATH_REFUSED),
        ),
        (failed, Err(PATH_FAILED)),
        (
            |task_id| RuntimeEvent::NavigationCancelled { task_id },
            Err(CANCELLED),
        ),
        (
            |task_id| RuntimeEvent::NavigationDropped {
                task_id,
                stop: RobotFaultState::EmergencyStop,
            },
            Err(EMERGENCY_STOP),
        ),
        (
            |task_id| RuntimeEvent::NavigationDropped {
                task_id,
                stop: RobotFaultState::Fault,
            },
            Err(PATH_DROPPED),
        ),
        (
            |task_id| RuntimeEvent::NavigationDropped {
                task_id,
                stop: RobotFaultState::None,
            },
            Err(PATH_DROPPED),
        ),
    ];
    let on = layout("f1", 2.0);
    for (ending, expected) in endings {
        let mut link = ready(&on);
        let Dispatch::Take(job) = link.offer(&navigate(&task(1), MISSION, &["B"], &on.0)) else {
            panic!("taken");
        };
        let (events_tx, events) = tokio::sync::broadcast::channel(8);
        let (_duty_tx, duty) = tokio::sync::watch::channel(DutySample::START);
        // An earlier take's path ending first is not this one's.
        events_tx.send(failed(Uuid::new_v4())).unwrap();
        // This path ended, and left the runtime, before the watcher started.
        events_tx.send(ending(job.path_id)).unwrap();
        let link = std::sync::Mutex::new(link);
        let mut unsettled = None;
        let watch = super::mqtt::watch_path(
            &link,
            &duty,
            events,
            job.run,
            job.path_id,
            None,
            &mut unsettled,
        );
        // An ending it does not read would leave it watching for good.
        let ended = tokio::time::timeout(std::time::Duration::from_secs(5), watch).await;
        assert_eq!(ended, Ok(expected));
    }
}

/// A runtime that takes a path up later than a host that keeps up would, as on a
/// loaded host, is waited for: the path is driven, not refused.
#[tokio::test]
async fn a_path_the_runtime_takes_up_late_is_driven_not_refused() {
    let on = layout("f1", 2.0);
    let mut link = ready(&on);
    let Dispatch::Take(job) = link.offer(&navigate(&task(1), MISSION, &["B"], &on.0)) else {
        panic!("taken");
    };
    let (events_tx, events) = tokio::sync::broadcast::channel(8);
    let (duty_tx, duty) = tokio::sync::watch::channel(DutySample::START);
    let path = job.path_id;
    let late = tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(1_500)).await;
        duty_tx.send_modify(|d| d.task = Some(path));
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        events_tx
            .send(probe_robot::runtime::RuntimeEvent::NavigationCompleted { task_id: path })
            .unwrap();
        duty_tx
    });
    let link = std::sync::Mutex::new(link);
    assert_eq!(
        super::mqtt::watch_path(&link, &duty, events, job.run, path, None, &mut None).await,
        Ok(super::mqtt::Driven::Completed {
            marker_writes: None
        })
    );
    drop(late.await.unwrap());
}

#[tokio::test]
async fn a_finished_path_counts_the_marker_writes_only_while_no_later_take_has_begun() {
    let on = layout("f1", 2.0);
    let dir = std::env::temp_dir().join(format!("probe-marker-writes-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let marker = crate::dock_marker::DockMarker::in_dir(&dir);
    let mut link = ready(&on);
    let first = take(&mut link, &navigate(&task(1), MISSION, &["B"], &on.0));
    marker.set("C").await.unwrap();
    let counted = super::mqtt::marker_writes(&link, first, Some(&marker));
    assert_eq!(counted, Some(marker.writes()));
    assert_eq!(super::mqtt::marker_writes(&link, first, None), None);

    link.take_interrupt(&interrupt(pb::InterruptKind::CancelTask, &task(1)))
        .unwrap();
    link.failed(first, CANCELLED, None, None).unwrap();
    assert_eq!(
        super::mqtt::marker_writes(&link, first, Some(&marker)),
        counted,
        "cancelled with nothing taken since, the path still left the dock"
    );

    take(&mut link, &navigate(&task(2), MISSION, &["B"], &on.0));
    marker.set("C").await.unwrap();
    assert_eq!(
        super::mqtt::marker_writes(&link, first, Some(&marker)),
        None,
        "the next docking may have written the marker already"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A cancel while the robot drives its path waits for the runtime to stand the
/// robot, which finishes a turn on the spot first; standing at the path's end, the
/// robot ends the task at once. See ADR-106.
#[test]
fn a_cancel_ends_the_task_at_once_only_where_the_robot_drives_no_path() {
    let on = layout("f1", 2.0);
    let mut link = ready(&on);
    let one = take(&mut link, &navigate(&task(1), MISSION, &["B"], &on.0));

    let orders = link
        .take_interrupt(&interrupt(pb::InterruptKind::CancelTask, &task(1)))
        .unwrap();
    assert_eq!(
        (orders.robot.as_slice(), orders.ended),
        (&[RobotOrder::CancelTask][..], None)
    );
    assert!(link.on(one), "the robot stays on the task until it stands");

    link.path_driven(one);
    let orders = link
        .take_interrupt(&interrupt(pb::InterruptKind::CancelTask, &task(1)))
        .unwrap();
    assert_eq!(
        orders.ended.map(|ended| ended.error),
        Some(CANCELLED.to_owned())
    );
    assert!(!link.on(one));
}

#[test]
fn interrupts_cancel_stop_and_hold() {
    let on = layout("f1", 2.0);
    let mut link = ready(&on);
    let one = take(&mut link, &navigate(&task(1), MISSION, &["B"], &on.0));

    let orders = link
        .take_interrupt(&interrupt(pb::InterruptKind::CancelTask, &task(9)))
        .unwrap();
    assert_eq!(
        orders,
        Orders::default(),
        "a task it is not on is gone already"
    );

    let orders = link
        .take_interrupt(&interrupt(pb::InterruptKind::CancelTask, &task(1)))
        .unwrap();
    assert_eq!(orders.robot, [RobotOrder::CancelTask]);
    assert_eq!(
        orders.ended, None,
        "driving, the task ends once the runtime stands the robot"
    );
    assert_eq!(state(&link).executing_task, task(1));
    let ended = link.failed(one, CANCELLED, None, None).unwrap();
    assert_eq!((ended.error.as_str(), ended.attempt), (CANCELLED, 2));

    link.offer(&navigate(&task(2), MISSION, &["A"], &on.0));
    let orders = link
        .take_interrupt(&interrupt(pb::InterruptKind::EmergencyStop, ""))
        .unwrap();
    assert_eq!(orders.robot, [RobotOrder::EmergencyStop]);
    assert_eq!(orders.ended.unwrap().error, EMERGENCY_STOP);
    let idle = link
        .take_interrupt(&interrupt(pb::InterruptKind::EmergencyStop, ""))
        .unwrap();
    assert_eq!(
        (idle.robot.as_slice(), idle.ended),
        (&[RobotOrder::EmergencyStop][..], None),
        "stopped though idle"
    );

    for (kind, held) in [
        (pb::InterruptKind::Pause, true),
        (pb::InterruptKind::Resume, false),
    ] {
        let orders = link.take_interrupt(&interrupt(kind, "")).unwrap();
        assert_eq!(orders.robot, [RobotOrder::Hold(held)]);
    }
    assert!(
        link.take_interrupt(&interrupt(pb::InterruptKind::Unspecified, ""))
            .is_err()
    );
}

/// Software's own stop is let go from afar; one of another cause is not.
#[test]
fn a_stop_is_released_from_afar_only_where_nothing_else_stops_the_robot() {
    let mut link = link();
    for (stopped_by, refused) in [
        (None, None),
        (Some(StopCause::EstopInput), Some("estop_input")),
        (Some(StopCause::HwProtective), Some("hw_protective")),
        (Some(StopCause::Fault), Some("fault")),
    ] {
        let stance = Stance {
            pose: Pose::ORIGIN,
            localized: true,
            moving: false,
            stopped_by,
        };
        let answer = link.answer(&interrupt(pb::InterruptKind::ReleaseStop, ""), stance);
        assert_eq!(
            answer.map(|orders| orders.robot),
            refused.map_or(Ok(vec![RobotOrder::ReleaseStop]), |r| Err(r.into()))
        );
    }
}

/// Moved off its route and lost, the robot asks for no route until it knows where it is.
#[test]
fn a_lost_robot_asks_for_no_route() {
    let on = layout("f1", 2.0);
    let mut link = ready(&on);
    take(&mut link, &navigate(&task(1), MISSION, &["B"], &on.0));
    for localized in [true, false] {
        let duty = DutySample {
            awaits_route: true,
            localized,
            ..idle_automatic()
        };
        let said = frame(&link, duty, &ActiveAlarms::NONE);
        assert_eq!(said.awaits_route, Some(localized));
    }
}

/// The robot takes a place a person gives by what it knows of its own: near its own it
/// has nothing to do, far from it it refuses, and lost it goes looking there.
#[test]
fn a_place_a_person_gives_is_taken_by_what_the_robot_knows() {
    let mut link = ready(&layout("floor-1", 2.0));
    let stance = Stance {
        pose: Pose::new(10.0, 5.0, 3.0),
        localized: true,
        moving: false,
        stopped_by: None,
    };
    let place = |x: f64, y: f64, theta: f64| pb::InterruptRequest {
        pose_x_m: Some(x),
        pose_y_m: Some(y),
        pose_theta_rad: Some(theta),
        pose_map: Some("floor-1".into()),
        ..interrupt(pb::InterruptKind::SetPose, "")
    };
    let mut answer = |req: &pb::InterruptRequest, stance: Stance| {
        link.answer(req, stance)
            .map(|orders| orders.robot)
            .map_err(|r| (r.reason, r.off))
    };
    let refused = |reason: &str, off| Err((reason.to_owned(), off));

    // Headings are compared around the circle.
    assert_eq!(answer(&place(10.6, 5.5, -3.0), stance), Ok(vec![]));
    assert_eq!(
        answer(&place(13.0, 9.0, 3.0), stance),
        refused("pose_too_far", Some((5_000, 0)))
    );
    assert_eq!(
        answer(&place(10.1, 5.0, 1.0), stance),
        refused("pose_too_far", Some((100, 2_000)))
    );

    let lost = Stance {
        localized: false,
        ..stance
    };
    assert_eq!(
        answer(&place(13.0, 9.0, 1.0), lost),
        Ok(vec![RobotOrder::SetPose(Pose::new(13.0, 9.0, 1.0))])
    );
    for stance in [stance, lost] {
        let moving = Stance {
            moving: true,
            ..stance
        };
        assert_eq!(
            answer(&place(10.0, 5.0, 3.0), moving),
            refused("pose_while_driving", None)
        );
        let elsewhere = pb::InterruptRequest {
            pose_map: Some("floor-2".into()),
            ..place(10.0, 5.0, 3.0)
        };
        assert_eq!(answer(&elsewhere, stance), refused("pose_other_map", None));
        let half = pb::InterruptRequest {
            pose_theta_rad: None,
            ..place(10.0, 5.0, 3.0)
        };
        for broken in [half, place(f64::NAN, 5.0, 3.0)] {
            assert_eq!(answer(&broken, stance), refused("pose_invalid", None));
        }
    }

    let refusal = NotTaken {
        off: Some((5_000, 7)),
        ..NotTaken::from("pose_too_far")
    };
    let ack = interrupt_ack("r".into(), Some(refusal));
    assert_eq!(
        (ack.accepted, ack.pose_off_mm, ack.pose_off_mrad),
        (false, Some(5_000), Some(7))
    );
}

/// A flow cap for task `task`, numbered `revision` within try `attempt`: mm/s, or
/// lifted where `mmps` is `None`.
fn speed_cap(task: &str, attempt: u32, revision: u32, mmps: Option<u32>) -> pb::InterruptRequest {
    pb::InterruptRequest {
        attempt,
        revision,
        speed_cap_mmps: mmps,
        ..interrupt(pb::InterruptKind::SpeedCap, task)
    }
}

/// The runtime takes the link's commands in one order. A cap the link took for a
/// take before the take ended, and the runtime only after the lift that ends it,
/// does not reach the robot's next take: it drives that one with no cap.
#[test]
fn a_cap_of_an_ended_take_carried_out_after_its_lift_does_not_reach_the_next() {
    use probe_fleet_interface::types::Capabilities;
    use probe_robot::runtime::{RobotRuntime, RobotRuntimeConfig};
    let on = layout("f1", 2.0);
    let mut link = ready(&on);
    let run = take(&mut link, &navigate(&task(1), MISSION, &["B"], &on.0));
    let orders = link
        .take_interrupt(&speed_cap(&task(1), 2, 1, Some(0)))
        .unwrap();
    let [
        RobotOrder::SpeedCap {
            take: late,
            cap_mmps,
        },
    ] = orders.robot[..]
    else {
        panic!("a cap: {:?}", orders.robot);
    };
    let mut rt = RobotRuntime::new(RobotRuntimeConfig::new(Uuid::nil(), Capabilities::new()));
    rt.initialize().unwrap();
    let ControlCommand::SpeedCapEnd { take } = super::mqtt::take_end_lift(run) else {
        panic!("the take's end lifts its cap");
    };
    rt.end_fleet_speed_cap(take);
    assert!(link.completed(run));
    rt.set_fleet_speed_cap(late, cap_mmps);
    let _ = rt.tick(100);
    assert!(
        rt.drive_overlay().fleet_speed_mps.is_infinite(),
        "the ended take's cap is refused"
    );
}

/// A take left on an emergency stop ends at the link before its route worker
/// sends the lift, and the robot may take the next task and its cap meanwhile.
/// The late lift leaves the next take's cap in place: the robot drives by the
/// cap the link echoes.
#[test]
fn a_late_lift_of_a_take_left_on_an_emergency_stop_leaves_the_next_takes_cap() {
    use probe_fleet_interface::types::Capabilities;
    use probe_robot::runtime::{RobotRuntime, RobotRuntimeConfig};
    let on = layout("f1", 2.0);
    let mut link = ready(&on);
    let first = take(&mut link, &navigate(&task(1), MISSION, &["B"], &on.0));
    let stopped = taken(link.take_init(&pb::InitRobot {
        emergency_stop: true,
        ..this_boot()
    }));
    assert!(stopped.ended.is_some(), "the take is left: {stopped:?}");
    let next = take(&mut link, &navigate(&task(2), MISSION, &["A"], &on.0));
    assert!(next.number > first.number);
    let orders = link
        .take_interrupt(&speed_cap(&task(2), 2, 1, Some(0)))
        .unwrap();
    let [RobotOrder::SpeedCap { take, cap_mmps }] = orders.robot[..] else {
        panic!("a cap: {:?}", orders.robot);
    };

    let mut rt = RobotRuntime::new(RobotRuntimeConfig::new(Uuid::nil(), Capabilities::new()));
    rt.initialize().unwrap();
    rt.set_fleet_speed_cap(take, cap_mmps);
    let ControlCommand::SpeedCapEnd { take: ended } = super::mqtt::take_end_lift(first) else {
        panic!("the take's end lifts its cap");
    };
    rt.end_fleet_speed_cap(ended);
    let _ = rt.tick(100);
    assert_eq!(
        state(&link).speed_cap.and_then(|held| held.speed_mmps),
        Some(0),
        "the link echoes the next take's cap"
    );
    assert!(
        rt.drive_overlay().fleet_speed_mps.abs() < 1e-9,
        "the robot drives by it: {}",
        rt.drive_overlay().fleet_speed_mps
    );
}

/// The fleet's flow cap is taken for the task the robot is on and echoed as
/// taken, a cap of 0 too: the robot keeps its task and slows on its path. A
/// lift is a cap like any other, numbered on.
#[test]
fn a_speed_cap_is_taken_for_the_take_and_echoed() {
    let on = layout("f1", 2.0);
    let mut link = ready(&on);
    let run = take(&mut link, &navigate(&task(1), MISSION, &["B"], &on.0));
    assert_eq!(state(&link).speed_cap, None, "a task starts with no cap");

    for (revision, mmps) in [(1, Some(300)), (2, Some(0)), (3, None)] {
        let orders = link
            .take_interrupt(&speed_cap(&task(1), 2, revision, mmps))
            .unwrap();
        assert_eq!(
            orders.robot,
            [RobotOrder::SpeedCap {
                take: run.number,
                cap_mmps: mmps
            }]
        );
        assert_eq!(
            state(&link).speed_cap,
            Some(pb::SpeedCapHeld {
                revision,
                speed_mmps: mmps
            })
        );
        assert_eq!(state(&link).executing_task, task(1));
    }
}

/// A cap for another task or try is refused, and a repeat or an older number is
/// dropped without a word: a late cap never undoes a newer one.
#[test]
fn a_speed_cap_holds_only_for_its_try_and_only_grows_in_number() {
    let on = layout("f1", 2.0);
    let mut link = ready(&on);
    take(&mut link, &navigate(&task(1), MISSION, &["B"], &on.0));
    let held = Some(pb::SpeedCapHeld {
        revision: 2,
        speed_mmps: Some(400),
    });
    link.take_interrupt(&speed_cap(&task(1), 2, 2, Some(400)))
        .unwrap();

    for (other, why) in [
        (speed_cap(&task(9), 2, 3, Some(100)), "another task"),
        (speed_cap(&task(1), 1, 3, Some(100)), "an earlier try"),
        (speed_cap("", 2, 3, Some(100)), "no task"),
    ] {
        assert!(link.take_interrupt(&other).is_err(), "{why}");
        assert_eq!(state(&link).speed_cap, held, "{why} leaves the cap");
    }
    for (again, why) in [
        (speed_cap(&task(1), 2, 2, Some(400)), "a repeat"),
        (speed_cap(&task(1), 2, 1, None), "an older number"),
    ] {
        let orders = link.take_interrupt(&again).unwrap();
        assert!(orders.robot.is_empty(), "{why} is dropped: {orders:?}");
        assert_eq!(state(&link).speed_cap, held, "{why} leaves the cap");
    }
}

/// A simulated robot put to fail the cap: echoed, it says each cap it takes but
/// passes none on to its drive; silent, it says none and passes none. Fixed, it
/// heeds the next cap again.
#[test]
fn a_robot_put_to_fail_the_speed_cap_echoes_it_or_not_and_slows_for_none() {
    let on = layout("f1", 2.0);
    let mut link = ready(&on);
    let run = take(&mut link, &navigate(&task(1), MISSION, &["B"], &on.0));
    let fault = link.cap_fault();

    fault.set(Some(CapFault::Echoed));
    let orders = link
        .take_interrupt(&speed_cap(&task(1), 2, 1, Some(300)))
        .unwrap();
    assert!(orders.robot.is_empty(), "drives on: {orders:?}");
    assert_eq!(
        state(&link).speed_cap,
        Some(pb::SpeedCapHeld {
            revision: 1,
            speed_mmps: Some(300)
        })
    );

    fault.set(Some(CapFault::Silent));
    assert_eq!(state(&link).speed_cap, None, "says nothing");
    let orders = link
        .take_interrupt(&speed_cap(&task(1), 2, 2, Some(0)))
        .unwrap();
    assert!(orders.robot.is_empty(), "drives on: {orders:?}");

    fault.set(None);
    let orders = link
        .take_interrupt(&speed_cap(&task(1), 2, 2, Some(0)))
        .unwrap();
    assert_eq!(
        orders.robot,
        [RobotOrder::SpeedCap {
            take: run.number,
            cap_mmps: Some(0)
        }],
        "the cap the silent robot never took is taken now"
    );
}

/// The cap belongs to the task: once it ends the robot says it holds none, and
/// the next task starts with none, its caps numbered from its own first.
#[test]
fn a_speed_cap_ends_with_its_task() {
    let on = layout("f1", 2.0);
    let mut link = ready(&on);
    let run = take(&mut link, &navigate(&task(1), MISSION, &["B"], &on.0));
    link.take_interrupt(&speed_cap(&task(1), 2, 5, Some(0)))
        .unwrap();
    assert!(link.completed(run));
    assert_eq!(state(&link).speed_cap, None, "no task, no cap");

    let next = take(&mut link, &navigate(&task(2), MISSION, &["B"], &on.0));
    assert_eq!(state(&link).speed_cap, None, "a new task starts with none");
    let orders = link
        .take_interrupt(&speed_cap(&task(2), 2, 1, Some(500)))
        .unwrap();
    assert_eq!(
        orders.robot,
        [RobotOrder::SpeedCap {
            take: next.number,
            cap_mmps: Some(500)
        }],
        "numbered anew for the new task"
    );
}

#[test]
fn a_handover_brings_the_fleets_stop_hold_and_word_on_the_task_held() {
    let on = layout("f1", 2.0);
    let mut link = ready(&on);
    let orders = taken(link.take_init(&pb::InitRobot {
        emergency_stop: true,
        paused: true,
        ..init(&boot().id.to_string(), "e2", 0)
    }));
    assert_eq!(
        orders.robot,
        [RobotOrder::EmergencyStop, RobotOrder::Hold(true)]
    );

    link.offer(&navigate(&task(1), MISSION, &["B"], &on.0));
    // Each from a fleet run of its own: a copy of one taken sets no hold.
    let verdict = |epoch: &str, action: pb::ReclaimAction| pb::InitRobot {
        reclaim: vec![pb::ReclaimVerdict {
            task_id: task(1),
            action: action.into(),
        }],
        ..init(&boot().id.to_string(), epoch, 0)
    };
    let orders = taken(link.take_init(&verdict("e3", pb::ReclaimAction::Hold)));
    assert_eq!(orders.robot, [RobotOrder::Hold(true)], "a person decides");
    assert_eq!(orders.ended, None);
    let orders = taken(link.take_init(&verdict("e4", pb::ReclaimAction::Continue)));
    assert_eq!(orders.robot, [RobotOrder::Hold(false)]);
    assert_eq!(state(&link).executing_task, task(1), "carries on");
    let orders = taken(link.take_init(&verdict("e5", pb::ReclaimAction::Cancel)));
    assert_eq!(
        orders.robot,
        [RobotOrder::CancelTask, RobotOrder::Hold(false)]
    );
    assert_eq!(
        orders.ended, None,
        "driving, the task ends once the runtime stands the robot"
    );
}

#[test]
fn a_late_copy_of_the_handover_taken_leaves_the_hold_to_pause_and_resume() {
    let on = layout("f1", 2.0);
    let mut link = ready(&on);
    let orders = link
        .take_interrupt(&interrupt(pb::InterruptKind::Pause, ""))
        .unwrap();
    assert_eq!(orders.robot, [RobotOrder::Hold(true)]);

    let orders = taken(link.take_init(&this_boot()));
    assert!(orders.robot.is_empty(), "the pause stands: {orders:?}");
    link.offer(&navigate(&task(1), MISSION, &["B"], &on.0));
    let orders = taken(link.take_init(&pb::InitRobot {
        reclaim: vec![pb::ReclaimVerdict {
            task_id: task(1),
            action: pb::ReclaimAction::Hold.into(),
        }],
        ..this_boot()
    }));
    assert!(orders.robot.is_empty(), "nor a hold verdict: {orders:?}");
    let orders = taken(link.take_init(&pb::InitRobot {
        emergency_stop: true,
        ..this_boot()
    }));
    assert_eq!(
        orders.robot,
        [RobotOrder::EmergencyStop],
        "an emergency stop still stops"
    );

    let orders = taken(link.take_init(&init(&boot().id.to_string(), "e2", 0)));
    assert_eq!(
        orders.robot,
        [RobotOrder::Hold(false)],
        "another fleet run sets it"
    );
}

#[test]
fn a_task_in_a_handshake_is_not_cancelled_until_the_handshake_ends() {
    let on = layout("f1", 2.0);
    let mut link = ready(&on);
    let one = take(&mut link, &navigate(&task(1), MISSION, &["B"], &on.0));
    link.path_driven(one);
    assert!(link.begin_handshake(one));

    assert_eq!(
        link.take_interrupt(&interrupt(pb::InterruptKind::CancelTask, &task(1)))
            .unwrap_err(),
        IN_HANDSHAKE
    );
    let orders = taken(link.take_init(&pb::InitRobot {
        reclaim: vec![pb::ReclaimVerdict {
            task_id: task(1),
            action: pb::ReclaimAction::Cancel.into(),
        }],
        ..this_boot()
    }));
    assert_eq!(
        (orders.robot.as_slice(), orders.ended),
        (&[][..], None),
        "kept through a handover"
    );
    assert_eq!(state(&link).executing_task, task(1));

    link.end_handshake(one);
    let orders = link
        .take_interrupt(&interrupt(pb::InterruptKind::CancelTask, &task(1)))
        .unwrap();
    assert_eq!(orders.robot, [RobotOrder::CancelTask]);
    assert!(
        !link.begin_handshake(one),
        "no handshake for a task the robot left"
    );
    assert!(!link.completed(one), "nor its completion");
}

/// A charge is taken with its charger's step, and the fleet's cancel during its
/// handshake stops the charge instead of being refused: the task ends once the
/// charge has wound down.
#[test]
fn a_cancel_during_a_charge_stops_it_instead_of_being_refused() {
    let on = docked("f1");
    let mut link = ready(&on);
    let Dispatch::Take(job) = link.offer(&charge(&task(1), &on.0)) else {
        panic!("a robot with a charge contactor takes a charge");
    };
    assert_eq!(job.equipment.as_ref().unwrap().direction, None);
    assert!(link.begin_handshake(job.run));
    let stop = link.charge_stop();
    let orders = link
        .take_interrupt(&interrupt(pb::InterruptKind::CancelTask, &task(1)))
        .unwrap();
    assert!(stop.load(std::sync::atomic::Ordering::Acquire));
    assert_eq!(
        (orders.robot.as_slice(), orders.ended),
        (&[][..], None),
        "the charge ends the task later"
    );
    link.end_handshake(job.run);
}

/// A charge the fleet keeps on the charger is taken to stay; one it does not, and
/// work that is no charge, are not.
#[test]
fn a_charge_the_fleet_keeps_on_the_charger_is_taken_to_stay() {
    let on = docked("f1");
    for (stay, expected) in [(true, true), (false, false)] {
        let mut link = ready(&on);
        let mut request = charge(&task(1), &on.0);
        request.stay_docked = stay;
        let Dispatch::Take(job) = link.offer(&request) else {
            panic!("a robot with a charge contactor takes a charge");
        };
        assert_eq!(job.stays, expected);
    }
    let mut link = ready(&on);
    let mut pick = port_task(
        &task(2),
        TransferDirection::Receive,
        Some(rf_protocol()),
        &on.0,
    );
    pick.stay_docked = true;
    let Dispatch::Take(job) = link.offer(&pick) else {
        panic!("the pick is taken");
    };
    assert!(!job.stays, "only a charge stays");
}

/// A path from a dock's contact node leaves by the link out as an undocking does:
/// from where the robot stands, precise; a path elsewhere is driven as drawn.
#[test]
fn a_path_from_a_contact_node_leaves_the_dock_as_an_undocking() {
    let on = docked("f1");
    let mut link = ready(&on);
    let Dispatch::Take(job) = link.offer(&navigate(&task(1), "m1", &["B", "A"], &on.0)) else {
        panic!("the move off the contact is taken");
    };
    assert!(job.undocks);
    assert_eq!(job.path.len(), 1, "from where the robot stands");
    assert!(job.path[0].leg.precise);
    assert_eq!(job.leaves.as_deref(), Some("B"));
    let [stage, path] = super::mqtt::path_commands(&job);
    assert!(
        matches!(
            stage,
            Some(ControlCommand::SetWorkStage(Some(WorkStage::Undocking)))
        ),
        "the undocking stage first: {stage:?}"
    );
    assert!(
        matches!(path, Some(ControlCommand::StartNavigation { task_id, released: None, .. }) if task_id == job.path_id),
        "then the path, whole: {path:?}"
    );

    let mut link = ready(&on);
    let Dispatch::Take(job) = link.offer(&navigate(&task(2), "m2", &["A", "B"], &on.0)) else {
        panic!("the move is taken");
    };
    assert!(!job.undocks, "into the dock is no undocking");
    assert_eq!(job.path.len(), 2);
    let [stage, path] = super::mqtt::path_commands(&job);
    assert!(stage.is_none(), "no stage: {stage:?}");
    assert!(
        matches!(
            path,
            Some(ControlCommand::StartNavigation { released: None, .. })
        ),
        "a whole route takes no release: {path:?}"
    );
}

/// A dispatch that says the robot stands on its route's first link starts the
/// path on that link: the first node is dropped, and the leg to the second
/// starts where the link does, turns nowhere and is driven forward where the
/// link draws no rule. The state frame names the second node next from the
/// start. A route with no first link is refused.
#[test]
fn a_path_started_on_a_link_drives_on_along_it_from_where_the_robot_stands() {
    let on = layout("f1", 4.0);
    let mut link = ready(&on);
    let joining = pb::DispatchRequest {
        starts_on_link: true,
        ..navigate(&task(1), "m1", &["A", "B"], &on.0)
    };
    let Dispatch::Take(job) = link.offer(&joining) else {
        panic!("the move along the link is taken");
    };
    assert!(job.joins && !job.undocks);
    let [leg] = job.path.as_slice() else {
        panic!("{:?}", job.path);
    };
    assert_eq!((leg.x, leg.y, leg.from), (4.0, 0.0, Some((0.0, 0.0))));
    assert!(!leg.leg.turn_at_start, "no turn on the link");
    assert_eq!(
        leg.leg.attitude,
        probe_robot::types::Attitude::Tangent { offset: 0.0 },
        "forward where the link draws no rule"
    );
    assert_eq!(job.route_of, [1]);
    let next = frame(&link, duty(), &ActiveAlarms::NONE).route_next;
    assert_eq!(next, Some(1), "past the first node from the start");

    let mut link = ready(&on);
    let nowhere = pb::DispatchRequest {
        starts_on_link: true,
        ..navigate(&task(2), "m1", &["B"], &on.0)
    };
    let Dispatch::Refuse(reason) = link.offer(&nowhere) else {
        panic!("a route with no first link is refused");
    };
    assert!(reason.starts_with("starts_on_link"), "{reason}");
}

/// A link on `on`, of a model whose follower drives curves, standing at `pose`.
fn curving_at(on: &(BundleNotice, Vec<u8>), pose: Pose) -> Link {
    let mut link = ready(on);
    link.identity.docking.tuning.curve_lateral_accel = Some(0.5);
    link.sense_pose(pose);
    link
}

/// The rejoin onto node `B` of `on`, as the fleet sends it.
fn rejoin_onto_b(n: u128, on: &BundleNotice) -> pb::DispatchRequest {
    pb::DispatchRequest {
        rejoin: true,
        released_until: Some(0),
        ..navigate(&task(n), "m1", &["B"], on)
    }
}

/// A rejoin is judged from where the robot stands as it takes it, and driven as
/// one leg onto the node: an arc tangent to its heading, no turn at its start, at
/// the model's precise approach speed, done within the node's precise position.
/// The start warning goes ahead of it. See ADR-107.
#[test]
fn a_rejoin_drives_from_where_the_robot_stands_onto_its_node_after_the_start_warning() {
    let on = layout("f1", 4.0);
    // Node B at (4, 0) lies about 18 degrees right of the robot's heading.
    let mut link = curving_at(&on, Pose::new(3.4, 0.2, 0.0));
    let Dispatch::Take(job) = link.offer(&rejoin_onto_b(1, &on.0)) else {
        panic!("the rejoin is taken");
    };
    assert!(job.rejoin);
    let [leg] = job.path.as_slice() else {
        panic!("one leg: {:?}", job.path);
    };
    assert!((leg.x - 4.0).abs() < 1e-9 && leg.y.abs() < 1e-9, "onto B");
    assert!(leg.curve.is_some(), "an arc");
    assert!(!leg.leg.turn_at_start);
    assert_eq!(leg.arrival_m, Some(super::rejoin::ON_NODE_M));
    assert_eq!(job.route_of, [0]);
    let [warn, path] = super::mqtt::path_commands(&job);
    assert!(
        matches!(warn, Some(ControlCommand::WarnNextStart)),
        "the start warning first: {warn:?}"
    );
    assert!(
        matches!(path, Some(ControlCommand::StartNavigation { task_id, released: Some(1), .. }) if task_id == job.path_id),
        "then the leg, released onto its node: {path:?}"
    );
}

/// A robot on the node's precise position already is done without moving, and
/// stands on the node it reached.
#[test]
fn a_rejoin_the_robot_stands_on_already_is_done_without_moving() {
    let on = layout("f1", 4.0);
    let mut link = curving_at(&on, Pose::new(3.97, 0.01, 1.0));
    let Dispatch::Take(job) = link.offer(&rejoin_onto_b(1, &on.0)) else {
        panic!("the rejoin is taken");
    };
    assert!(job.path.is_empty());
    assert!(matches!(super::mqtt::path_commands(&job), [None, None]));
    let next = frame(&link, idle_automatic(), &ActiveAlarms::NONE).route_next;
    assert_eq!(next, Some(1), "past B, its one node");
}

/// A rejoin the robot finds out of reach, or off its axis, from where it stands
/// now is refused with its reason, before anything moves: the fleet chose it from
/// a report a moment old.
#[test]
fn a_rejoin_out_of_reach_or_off_the_axis_from_where_the_robot_stands_is_refused() {
    use probe_fleet_interface::handover::{REJOIN_NEEDS_TURN, REJOIN_OUT_OF_REACH};
    let on = layout("f1", 4.0);
    for (pose, reason) in [
        (Pose::new(2.9, 0.0, 0.0), REJOIN_OUT_OF_REACH),
        // B lies about 39 degrees right of a robot facing +y: off both its axes.
        (
            Pose::new(3.5, 0.4, std::f64::consts::FRAC_PI_2),
            REJOIN_NEEDS_TURN,
        ),
    ] {
        let mut link = curving_at(&on, pose);
        let Dispatch::Refuse(refused) = link.offer(&rejoin_onto_b(1, &on.0)) else {
            panic!("refused at {pose:?}");
        };
        assert_eq!(refused, reason, "at {pose:?}");
    }
}

/// A rejoin is a drive alone onto one node: one naming more, or carrying work,
/// a door or a start on a link, is refused.
#[test]
fn a_rejoin_is_a_drive_alone_onto_one_node() {
    let on = layout("f1", 4.0);
    let at = Pose::new(3.4, 0.0, 0.0);
    let two = pb::DispatchRequest {
        route: vec!["A".into(), "B".into()],
        ..rejoin_onto_b(1, &on.0)
    };
    let on_link = pb::DispatchRequest {
        starts_on_link: true,
        released_until: None,
        ..rejoin_onto_b(2, &on.0)
    };
    let charge = pb::DispatchRequest {
        task_type: "charge".into(),
        ..rejoin_onto_b(3, &on.0)
    };
    for msg in [two, on_link, charge] {
        let mut link = curving_at(&on, at);
        let Dispatch::Refuse(reason) = link.offer(&msg) else {
            panic!("refused: {msg:?}");
        };
        assert!(reason.starts_with("rejoin"), "{reason}");
    }
}

/// The state frame names the node of the route the robot drives to next: the
/// runtime's waypoint on the take's own path, one node on for a path leaving the
/// contact node the robot stands on, the path's end once it is driven, the
/// route's last node once the handshake has docked on it, and none once the task
/// ends. It carries the speed the robot measures.
#[test]
fn the_state_frame_names_the_route_node_driven_to_next_and_the_speed_measured() {
    let on = docked("f1");
    let mut link = ready(&on);
    let next = |link: &Link, path| {
        frame(link, DutySample { path, ..duty() }, &ActiveAlarms::NONE).route_next
    };
    assert_eq!(next(&link, None), None, "no task");

    let Dispatch::Take(job) = link.offer(&navigate(&task(1), "m1", &["A", "B"], &on.0)) else {
        panic!("the move is taken");
    };
    assert_eq!(next(&link, None), Some(0), "before the path starts");
    assert_eq!(next(&link, Some((job.path_id, 1))), Some(1));
    assert_eq!(
        next(&link, Some((Uuid::new_v4(), 2))),
        Some(0),
        "a path the runtime holds for another take"
    );
    assert_eq!(next(&link, Some((job.path_id, 2))), Some(2), "at the end");
    link.path_driven(job.run);
    assert_eq!(
        next(&link, None),
        Some(2),
        "driven, the runtime on to another"
    );
    assert!(link.completed(job.run));
    assert_eq!(next(&link, Some((job.path_id, 2))), None, "the task ended");

    let Dispatch::Take(out) = link.offer(&navigate(&task(2), "m1", &["B", "A"], &on.0)) else {
        panic!("the move off the contact is taken");
    };
    assert!(out.undocks);
    assert_eq!(next(&link, None), Some(1), "standing on the first node");
    assert_eq!(next(&link, Some((out.path_id, 1))), Some(2));
    assert!(link.completed(out.run));

    // The handshake's docking drives in to the route's last node.
    let charging = take(&mut link, &charge(&task(3), &on.0));
    let path_id = link
        .progress
        .as_ref()
        .map(|p| p.path_id)
        .expect("the take's progress");
    assert_eq!(
        next(&link, Some((path_id, 1))),
        Some(1),
        "at the entry node"
    );
    link.path_driven(charging);
    assert!(link.begin_handshake(charging));
    let docked = link.docked(charging).expect("on the take");
    assert_eq!(next(&link, None), Some(1), "driving in");
    docked.store(true, std::sync::atomic::Ordering::Release);
    assert_eq!(next(&link, None), Some(2), "docked");

    let moving = RobotVelocity {
        vx: 0.4,
        vy: -0.1,
        omega: 0.2,
    };
    let state = link.state(
        &Observed {
            pose: Pose::new(0.0, 0.0, 0.0),
            velocity: moving,
            duty: duty(),
            alarms: &ActiveAlarms::NONE,
            load: None,
            slot_loads: &[],
            utc_offset_s: 0,
            self_check: None,
            drive: None,
            field_stand_reach_m: None,
            counters_revision: None,
            alarm_params: None,
            link: None,
            ending_for_system_reset: false,
        },
        WALL_MS,
    );
    assert_eq!(
        state.velocity,
        Some(pb::Velocity {
            vx: 0.4,
            vy: -0.1,
            omega: 0.2
        })
    );
}

/// A robot that cannot turn on the spot takes a route with its corners rounded
/// off, each waypoint naming the route's node it stands for, so the state frame
/// names the node after a corner once the robot is on its rounding; a corner too
/// tight to round is refused with its node.
#[test]
fn a_robot_that_cannot_turn_on_the_spot_rounds_its_routes_corners() {
    let corner = |bx: f64| {
        let mut bundle = two_nodes("f1", bx, Vec::new(), None, None);
        let mut c = bundle.nodes[1].clone();
        c.id = "C".into();
        c.y = 3.0;
        bundle.nodes.push(c);
        let mut b_to_c = bundle.links[0].clone();
        b_to_c.id = "B-C".into();
        b_to_c.from = "B".into();
        b_to_c.to = "C".into();
        bundle.links.push(b_to_c);
        published(&bundle)
    };
    let steering = |on: &(BundleNotice, Vec<u8>)| {
        let mut link = ready(on);
        link.identity.corner_radius = Some(1.0);
        link
    };

    let on = corner(3.0);
    let mut link = steering(&on);
    let Dispatch::Take(job) = link.offer(&navigate(&task(1), "m1", &["A", "B", "C"], &on.0)) else {
        panic!("the route is taken");
    };
    assert_eq!(job.path.len(), 4, "the corner's start and its rounding");
    assert!(job.path[2].curve.is_some());
    assert_eq!(job.route_of, [0, 1, 2, 2]);
    let next = |link: &Link, path| {
        frame(link, DutySample { path, ..duty() }, &ActiveAlarms::NONE).route_next
    };
    assert_eq!(
        next(&link, Some((job.path_id, 1))),
        Some(1),
        "to the corner"
    );
    assert_eq!(
        next(&link, Some((job.path_id, 2))),
        Some(2),
        "on its rounding"
    );
    assert_eq!(next(&link, Some((job.path_id, 4))), Some(3), "at the end");

    let tight = corner(0.5);
    let mut link = steering(&tight);
    match link.offer(&navigate(&task(2), "m1", &["A", "B", "C"], &tight.0)) {
        Dispatch::Refuse(reason) => {
            assert!(
                reason.contains("too tight") && reason.contains("`B`"),
                "{reason}"
            );
        }
        other => panic!("expected the tight corner refused, got {other:?}"),
    }
}

/// The leg a path leaving a dock starts with keeps the speed limit of the link
/// out, made precise as an undocking drives it.
#[test]
fn a_path_leaving_a_dock_keeps_the_speed_limit_of_the_link_out() {
    let drive = |orientation| LinkDrive {
        orientation,
        precise: true,
        ..LinkDrive::default()
    };
    let mut bundle = two_nodes(
        "f1",
        2.0,
        vec![
            node_constraint::DOCK.to_owned(),
            node_constraint::NO_ROTATION.to_owned(),
        ],
        Some(drive(0.0)),
        Some(drive(std::f64::consts::PI)),
    );
    for link in &mut bundle.links {
        link.speed_limit = Some(if link.from == "B" { 0.03 } else { 0.02 });
    }
    let on = published(&bundle);
    let mut link = ready(&on);
    let Dispatch::Take(job) = link.offer(&navigate(&task(1), "m1", &["B", "A"], &on.0)) else {
        panic!("the move off the contact is taken");
    };
    assert!(job.undocks);
    assert!(job.path[0].leg.precise);
    assert_eq!(job.path[0].leg.speed_limit, Some(0.03));
}

/// A robot that does not start a transfer where the one before left it refuses work told to
/// start so, docked or not: taken as any other, it would drive out of the dock and in again.
#[test]
fn a_robot_that_does_not_stay_docked_refuses_work_that_starts_docked() {
    let on = docked("f1");
    let mut link = ready(&on);
    link.sense_pose(Pose::new(5.0, 0.0, 0.0));
    for direction in [TransferDirection::Receive, TransferDirection::Deliver] {
        let mut request = port_task(&task(1), direction, Some(rf_protocol()), &on.0);
        request.route = vec!["B".to_owned()];
        request.equipment.as_mut().expect("a step").already_docked = true;
        assert!(
            matches!(
                link.offer(&request),
                Dispatch::Refuse(reason) if reason.contains("equipment.already_docked")
            ),
            "{direction:?}"
        );
    }
}

/// A robot that works one slot refuses a task that names a slot: carried out, it
/// would move the payload through the slot it has and answer for the one named.
#[test]
fn a_robot_that_does_not_choose_a_slot_refuses_a_named_one() {
    let on = layout("f1", 2.0);
    let mut link = ready(&on);
    let mut named = pick(&task(1), Some(rf_protocol()), &on.0);
    named.equipment.as_mut().expect("a step").slot = "A2".into();
    assert!(matches!(
        link.offer(&named),
        Dispatch::Refuse(reason) if reason.contains("equipment.slot") && reason.contains("A2")
    ));
}

/// A robot of several slots says what each of them senses, and takes no transfer that
/// does not say which of them it is for: whichever it moved, the fleet would not know.
#[test]
fn a_robot_of_several_slots_says_each_and_is_told_which() {
    let on = layout("f1", 2.0);
    let mut link = ready(&on);
    link.identity.slots = vec!["left".into(), "right".into()];
    let sensed = [
        ("left".to_owned(), probe_robot::Load::Present),
        ("right".to_owned(), probe_robot::Load::Unknown),
    ];
    let alarms = ActiveAlarms::default();
    let seen = Observed {
        slot_loads: &sensed,
        ..observed(duty(), &alarms, None)
    };
    let said = link.state(&seen, WALL_MS).slot_loads;
    let said: Vec<_> = said.iter().map(|s| (s.slot.as_str(), s.load())).collect();
    assert_eq!(
        said,
        [
            ("left", pb::LoadSense::Present),
            ("right", pb::LoadSense::Unknown)
        ]
    );
    assert!(matches!(
        link.offer(&pick(&task(1), Some(rf_protocol()), &on.0)),
        Dispatch::Refuse(reason) if reason.contains("equipment.slot") && reason.contains("left, right")
    ));
}

/// A task's kind and its step's way go together: a pick takes, a drop hands over,
/// a charge moves nothing; and a robot without a charge contactor charges nowhere.
#[test]
fn a_step_must_fit_its_task_and_a_charge_needs_a_charge_contactor() {
    let on = layout("f1", 2.0);
    let mut link = ready(&on);
    let mut pick_nothing = charge(&task(1), &on.0);
    pick_nothing.task_type = "pick".into();
    assert!(matches!(
        link.offer(&pick_nothing),
        Dispatch::Refuse(reason) if reason.contains("does not fit a pick task")
    ));
    let mut charge_a_pick = pick(&task(1), Some(rf_protocol()), &on.0);
    charge_a_pick.task_type = "charge".into();
    assert!(matches!(
        link.offer(&charge_a_pick),
        Dispatch::Refuse(reason) if reason.contains("does not fit a charge task")
    ));

    let mut no_contactor = link_with(&["navigation", "pio_rf"]);
    no_contactor.identity.charges = false;
    taken(no_contactor.take_init(&pb::InitRobot {
        layout_current: Some(notice_pb(&on.0)),
        ..this_boot()
    }));
    no_contactor.receive_layout(&on.0, &on.1).unwrap();
    assert!(matches!(
        no_contactor.offer(&charge(&task(1), &on.0)),
        Dispatch::Refuse(reason) if reason.contains("no charge contactor")
    ));
}

/// A robot that senses its load refuses a pick while it carries a payload and a
/// drop while it carries none, before it moves; one without a load sensor is not
/// judged on it.
#[test]
fn a_robot_refuses_a_pick_while_laden_and_a_drop_while_empty() {
    let both = probe_world::protocol::seeded_body(SEED, "Probe standard bidirectional IR").unwrap();
    let both = || {
        Some(PinnedProtocol::new(
            "b-1".into(),
            2,
            "RF".into(),
            false,
            both.clone(),
        ))
    };
    let on = docked("f1");
    let mut link = ready(&on);

    link.sense_load(Some(true));
    assert!(matches!(
        link.offer(&pick(&task(1), both(), &on.0)),
        Dispatch::Refuse(reason) if reason.contains("already carries a payload")
    ));
    link.sense_load(Some(false));
    assert!(matches!(
        link.offer(&port_task(&task(1), TransferDirection::Deliver, both(), &on.0)),
        Dispatch::Refuse(reason) if reason.contains("carries no payload")
    ));
    link.sense_load(None);
    assert!(matches!(
        link.offer(&pick(&task(1), both(), &on.0)),
        Dispatch::Take(_)
    ));
}

#[test]
fn an_emergency_stop_ends_a_task_in_its_handshake() {
    let on = layout("f1", 2.0);
    let mut link = ready(&on);
    let one = take(&mut link, &navigate(&task(1), MISSION, &["B"], &on.0));
    assert!(link.begin_handshake(one));

    let orders = link
        .take_interrupt(&interrupt(pb::InterruptKind::EmergencyStop, ""))
        .unwrap();
    assert_eq!(orders.robot, [RobotOrder::EmergencyStop]);
    assert_eq!(orders.ended.unwrap().error, EMERGENCY_STOP);

    // The handshake left running ends later; the next task is not taken for it.
    link.offer(&navigate(&task(2), MISSION, &["A"], &on.0));
    link.end_handshake(one);
    assert!(
        link.take_interrupt(&interrupt(pb::InterruptKind::CancelTask, &task(2)))
            .is_ok()
    );
}

/// Each step's timeout is its own alarm, sixteen to a run: a longer run is refused
/// before the robot moves, so no step raises another's.
#[test]
fn a_protocol_running_past_sixteen_steps_is_refused() {
    let on = docked("f1");
    let mut link = ready(&on);
    let mut body = transfer_protocol();
    let last = body.stages.last().unwrap().clone();
    while body.stages.len() <= probe_robot::alarm::PIO_STAGES {
        body.stages.push(last.clone());
    }
    let long = PinnedProtocol::new("p-3".into(), 1, "RF".into(), false, body);
    assert!(matches!(
        link.offer(&pick(&task(1), Some(long), &on.0)),
        Dispatch::Refuse(reason) if reason.contains("past the 16")
    ));
    assert!(matches!(
        link.offer(&pick(&task(1), Some(rf_protocol()), &on.0)),
        Dispatch::Take(_)
    ));
}

#[test]
fn equipment_work_needs_the_robots_own_handshake_and_pio() {
    let on = docked("f1");
    let mut link = ready(&on);
    assert!(matches!(
        link.offer(&pick(&task(1), None, &on.0)),
        Dispatch::Refuse(reason) if reason.contains("none for the robot to run")
    ));
    assert!(matches!(
        link.offer(&pb::DispatchRequest {
            equipment: None,
            ..pick(&task(1), None, &on.0)
        }),
        Dispatch::Refuse(reason) if reason.contains("no equipment step")
    ));
    assert!(matches!(
        link.offer(&pb::DispatchRequest {
            task_type: "charge".into(),
            ..navigate(&task(1), MISSION, &["B"], &on.0)
        }),
        Dispatch::Refuse(reason) if reason.contains("no equipment step")
    ));

    let mut without_pio = link_with(&["navigation"]);
    taken(without_pio.take_init(&pb::InitRobot {
        layout_current: Some(notice_pb(&on.0)),
        ..this_boot()
    }));
    without_pio.receive_layout(&on.0, &on.1).unwrap();
    assert!(matches!(
        without_pio.offer(&pick(&task(1), Some(rf_protocol()), &on.0)),
        Dispatch::Refuse(reason) if reason.contains("needs pio_rf")
    ));
    assert!(
        matches!(
            without_pio.offer(&pick(&task(1), Some(rack_protocol()), &on.0)),
            Dispatch::Take(_)
        ),
        "equipment that trades no signals needs no PIO module"
    );

    let Dispatch::Take(job) = link.offer(&pick(&task(1), Some(rf_protocol()), &on.0)) else {
        panic!("a robot with an RF module takes it");
    };
    assert_eq!(job.equipment.unwrap().port, "A1");
}

/// A robot without a load sensor of its own moves payloads only where no signals
/// are traded: a transfer over them would end on that sensor.
#[test]
fn a_robot_without_its_own_load_sensor_refuses_a_transfer_over_signals() {
    let on = docked("f1");
    let mut link = link_with(&["navigation", "pio_rf"]);
    link.identity.senses_load = false;
    taken(link.take_init(&pb::InitRobot {
        layout_current: Some(notice_pb(&on.0)),
        ..this_boot()
    }));
    link.receive_layout(&on.0, &on.1).unwrap();
    assert!(matches!(
        link.offer(&pick(&task(1), Some(rf_protocol()), &on.0)),
        Dispatch::Refuse(reason) if reason.contains("load sensor")
    ));
    assert!(matches!(
        link.offer(&pick(&task(1), Some(rack_protocol()), &on.0)),
        Dispatch::Take(_)
    ));
}

/// The seeded transfer protocol only hands a payload to the robot: a drop there
/// is refused before the robot moves, and a pick is taken.
#[test]
fn work_against_the_way_its_protocol_moves_payloads_is_refused() {
    let on = docked("f1");
    let mut link = ready(&on);
    assert!(matches!(
        link.offer(&port_task(&task(1), TransferDirection::Deliver, Some(rf_protocol()), &on.0)),
        Dispatch::Refuse(reason) if reason == "equipment.protocol: moves no payload to the equipment"
    ));
    assert!(matches!(
        link.offer(&pick(&task(1), Some(rf_protocol()), &on.0)),
        Dispatch::Take(_)
    ));
}

#[test]
fn a_late_handover_cannot_bring_back_the_layouts_an_update_replaced() {
    let a = layout("f1", 2.0);
    let b = layout("f1", 5.0);
    let scope = |current: &(BundleNotice, Vec<u8>), next: &(BundleNotice, Vec<u8>)| {
        Some(pb::sync_robot::Scope::Layout(pb::LayoutSync {
            current: Some(notice_pb(&current.0)),
            next: Some(notice_pb(&next.0)),
        }))
    };
    let mut link = ready(&a);
    let old = pb::InitRobot {
        layout_current: Some(notice_pb(&a.0)),
        layout_next: Some(notice_pb(&b.0)),
        ..this_boot()
    };
    taken(link.take_init(&old));
    link.receive_layout(&b.0, &b.1).unwrap();
    link.take_sync(&pb::SyncRobot {
        hash: "scope-b".into(),
        scope: scope(&b, &a),
        ..sync("e1", 2)
    })
    .unwrap();
    assert_eq!(
        state(&link).layout_active.unwrap().layout,
        Some(layout_ref(&b.0))
    );

    let orders = taken(link.take_init(&old));
    assert!(orders.fetch.is_empty(), "nothing of the old scope fetched");
    assert_eq!(
        state(&link).layout_active.unwrap().layout,
        Some(layout_ref(&b.0)),
        "a late handover cannot roll back the scope applied"
    );

    // A new fleet run's handover is current, and the next update with the scope
    // seen before is applied again.
    let rerun = pb::InitRobot {
        fleet_epoch: "e2".into(),
        layout_current: Some(notice_pb(&a.0)),
        ..this_boot()
    };
    taken(link.take_init(&rerun));
    assert_eq!(
        state(&link).layout_active.unwrap().layout,
        Some(layout_ref(&a.0))
    );
    let orders = link
        .take_sync(&pb::SyncRobot {
            hash: "scope-b".into(),
            scope: scope(&b, &a),
            ..sync("e2", 1)
        })
        .unwrap();
    for notice in &orders.fetch {
        link.receive_layout(notice, &b.1).unwrap();
    }
    assert_eq!(
        state(&link).layout_active.unwrap().layout,
        Some(layout_ref(&b.0)),
        "the hash of a scope the handover replaced does not skip it"
    );
}

#[test]
fn a_new_layout_switches_on_only_once_the_task_is_done() {
    let on = layout("f1", 2.0);
    let new = layout("f1", 5.0);
    let mut link = ready(&on);
    let one = take(&mut link, &navigate(&task(1), MISSION, &["B"], &on.0));
    let orders = taken(link.take_init(&pb::InitRobot {
        layout_current: Some(notice_pb(&new.0)),
        ..this_boot()
    }));
    assert_eq!(orders.fetch, std::slice::from_ref(&new.0));
    assert!(
        !link.receive_layout(&new.0, &new.1).unwrap(),
        "the task was planned on the layout on"
    );
    assert_eq!(
        state(&link).layout_active.unwrap().layout,
        Some(layout_ref(&on.0))
    );
    assert!(link.completed(one));
    assert_eq!(
        state(&link).layout_active.unwrap().layout,
        Some(layout_ref(&new.0))
    );
}

/// A robot back on a restarted fleet, still holding a task planned on its old
/// layout, keeps that layout on and reports the fleet's new current as received
/// until the fleet's cancel ends the task: standing, at once; driving, once the
/// runtime stands the robot. Switched on earlier, the held task's node ids would
/// read the new coordinates. See ADR-087.
#[test]
fn a_new_layout_held_off_by_a_task_switches_on_once_a_cancel_ends_it() {
    let old = layout("f1", 2.0);
    let new = layout("f1", 5.0);
    for driving in [false, true] {
        let mut link = ready(&old);
        let told = |link: &mut Link| link.layout_switched().map(|on| on.hash);
        assert_eq!(told(&mut link), Some(old.0.hash.clone()));
        let run = take(&mut link, &navigate(&task(1), MISSION, &["B"], &old.0));
        if !driving {
            link.path_driven(run);
        }
        let orders = taken(link.take_init(&pb::InitRobot {
            layout_current: Some(notice_pb(&new.0)),
            ..init(&boot().id.to_string(), "e2", 0)
        }));
        assert_eq!(orders.fetch, std::slice::from_ref(&new.0));
        assert!(
            !link.receive_layout(&new.0, &new.1).unwrap(),
            "the held task keeps the old layout on"
        );
        let held = state(&link);
        assert_eq!(held.layout_active.unwrap().layout, Some(layout_ref(&old.0)));
        assert_eq!(
            held.layout_ready.unwrap().layout,
            Some(layout_ref(&new.0)),
            "reported as received"
        );
        assert_eq!(told(&mut link), None, "nothing switched on");

        let orders = link
            .take_interrupt(&interrupt(pb::InterruptKind::CancelTask, &task(1)))
            .unwrap();
        assert_eq!(orders.robot.as_slice(), &[RobotOrder::CancelTask]);
        if driving {
            assert_eq!(orders.ended, None);
            assert_eq!(
                state(&link).layout_active.unwrap().layout,
                Some(layout_ref(&old.0)),
                "on until the robot stands"
            );
            assert!(link.failed(run, CANCELLED, None, None).is_some());
        } else {
            assert!(orders.ended.is_some());
        }
        assert_eq!(
            state(&link).layout_active.unwrap().layout,
            Some(layout_ref(&new.0)),
            "driving: {driving}"
        );
        assert_eq!(told(&mut link), Some(new.0.hash.clone()));
        assert_eq!(told(&mut link), None, "told once");
    }
}

/// Work at a contact node the layout draws no dock at is refused before anything
/// moves: the robot has no way into the equipment.
#[test]
fn work_at_a_contact_node_without_a_drawn_dock_is_refused_before_it_moves() {
    let on = layout("f1", 2.0);
    let mut link = ready(&on);
    assert!(matches!(
        link.offer(&pick(&task(1), Some(rf_protocol()), &on.0)),
        Dispatch::Refuse(reason) if reason == crate::port_work::NOT_A_DOCK
    ));
}

/// Work at a dock the layout draws is judged by its links before anything moves:
/// a way in this robot can drive and that turns its transfer side into the dock
/// is taken, and each other dock is refused with its own reason.
#[test]
fn work_at_a_drawn_dock_is_judged_by_its_links_before_it_moves() {
    use probe_fleet_interface::equipment::dock_refusal::{
        CANNOT_DRIVE_ENTRY, NO_DOCK_LINKS, TRANSFER_SIDE_AWAY,
    };
    use std::f64::consts::{FRAC_PI_2, PI};

    let refused = |on: &(BundleNotice, Vec<u8>)| {
        let mut link = ready(on);
        match link.offer(&pick(&task(1), Some(rf_protocol()), &on.0)) {
            Dispatch::Refuse(reason) => Some(reason),
            Dispatch::Take(_) => None,
            Dispatch::Held => panic!("a new task"),
        }
    };
    assert_eq!(
        refused(&drawn_dock("f1", 0.0, Some(PI))),
        None,
        "in forward, backed out"
    );
    assert_eq!(
        refused(&drawn_dock("f1", PI, Some(0.0))).as_deref(),
        Some(TRANSFER_SIDE_AWAY),
        "backed in: the device at the front faces out"
    );
    assert_eq!(
        refused(&drawn_dock("f1", FRAC_PI_2, Some(-FRAC_PI_2))).as_deref(),
        Some(CANNOT_DRIVE_ENTRY),
        "a differential robot cannot go sideways"
    );
    assert_eq!(
        refused(&drawn_dock("f1", 0.0, None)).as_deref(),
        Some(NO_DOCK_LINKS)
    );
}

/// A route into a dock the layout draws ends at the entry node when the work
/// waiting there runs the robot's own handshake: its docking drives the link in.
/// A drive carries the work of the task after it to tell; without it the route
/// runs to its end.
#[test]
fn a_route_into_a_drawn_dock_stops_at_the_entry_node_for_the_handshake() {
    let driven = |on: &(BundleNotice, Vec<u8>), msg: &pb::DispatchRequest| {
        let mut link = ready(on);
        match link.offer(msg) {
            Dispatch::Take(job) => job.path.len(),
            other => panic!("not taken: {other:?}"),
        }
    };
    let dock = drawn_dock("f1", 0.0, Some(std::f64::consts::PI));
    let work = pick(&task(1), Some(rf_protocol()), &dock.0);
    assert_eq!(driven(&dock, &work), 1, "the work's own route");
    let drive = pb::DispatchRequest {
        equipment: work.equipment.clone(),
        ..navigate(&task(1), MISSION, &["A", "B"], &dock.0)
    };
    assert_eq!(
        driven(&dock, &drive),
        1,
        "a drive carrying the work after it"
    );
    assert_eq!(
        driven(&dock, &navigate(&task(1), MISSION, &["A", "B"], &dock.0)),
        2,
        "a drive with no work waiting"
    );
    let fleet_runs_it = pb::DispatchRequest {
        equipment: pick(&task(1), None, &dock.0).equipment,
        ..navigate(&task(1), MISSION, &["A", "B"], &dock.0)
    };
    assert_eq!(
        driven(&dock, &fleet_runs_it),
        2,
        "no handshake of the robot's own"
    );
}

/// The settings the fleet sets reach the robot through its handover and later
/// updates, go back as their hash in every frame, and come out as orders only
/// when they change. A late update is left, and settings withdrawn arrive as
/// ones that set nothing.
#[test]
fn the_fleet_sets_the_robots_settings_and_reads_them_back() {
    use probe_fleet_interface::{DeviationLimits, RobotSettings};

    let limits = |path_mm, heading_mrad| RobotSettings {
        deviation: Some(DeviationLimits {
            path_mm,
            heading_mrad,
        }),
        ..RobotSettings::default()
    };
    let settings_sync = |settings: &RobotSettings, generation| pb::SyncRobot {
        hash: settings.hash(),
        scope: Some(pb::sync_robot::Scope::RobotSettings(
            probe_fleet_interface_conduit::settings_to_pb(settings),
        )),
        ..sync("e1", generation)
    };
    let mut link = link();
    assert_eq!(
        state(&link).robot_settings_hash,
        Some(String::new()),
        "none held yet"
    );

    let handover = pb::InitRobot {
        robot_settings: Some(probe_fleet_interface_conduit::settings_to_pb(&limits(
            500, 785,
        ))),
        robot_settings_generation: 2,
        ..this_boot()
    };
    let orders = taken(link.take_init(&handover));
    assert_eq!(orders.settings, Some(Box::new(limits(500, 785))));
    assert!(
        orders
            .robot
            .contains(&RobotOrder::SetDeviation(Some(DeviationLimits {
                path_mm: 500,
                heading_mrad: 785,
            }))),
        "{:?}",
        orders.robot
    );
    assert_eq!(link.settings(), Some(&limits(500, 785)));
    assert_eq!(
        state(&link).robot_settings_hash,
        Some(limits(500, 785).hash())
    );
    assert_eq!(
        taken(link.take_init(&handover)).settings,
        None,
        "the same handover again changes nothing"
    );

    assert!(
        link.take_sync(&settings_sync(&limits(300, 349), 2))
            .is_none(),
        "not above the handover"
    );
    let orders = link
        .take_sync(&settings_sync(&limits(300, 349), 3))
        .expect("applied");
    assert_eq!(orders.settings, Some(Box::new(limits(300, 349))));
    assert_eq!(
        orders.robot,
        [RobotOrder::SetDeviation(Some(DeviationLimits {
            path_mm: 300,
            heading_mrad: 349,
        }))]
    );
    assert_eq!(
        state(&link).robot_settings_hash,
        Some(limits(300, 349).hash())
    );
    assert!(
        link.take_sync(&settings_sync(&limits(500, 785), 3))
            .is_none(),
        "a late update of the same generation"
    );
    assert_eq!(link.settings(), Some(&limits(300, 349)));

    let unset = RobotSettings::default();
    let orders = link.take_sync(&settings_sync(&unset, 4)).expect("applied");
    assert_eq!(orders.settings, Some(Box::new(unset)));
    assert_eq!(
        orders.robot,
        [RobotOrder::SetDeviation(None)],
        "limits taken back are watched no more"
    );
    assert_eq!(
        state(&link).robot_settings_hash,
        Some(String::new()),
        "reported as one handed none"
    );
}

/// A setting the robot cannot take does not keep it from its handover, nor from work:
/// it takes the others and reports the one refused, under the fleet's own hash, so the
/// fleet does not send them again. A group its software does not take yet is refused
/// as such and orders nothing.
#[test]
fn a_robot_that_refuses_a_setting_takes_its_handover_and_works() {
    use probe_fleet_interface::RobotSettings;

    let sent = RobotSettings {
        deviation: Some(probe_fleet_interface::DeviationLimits {
            path_mm: 500,
            heading_mrad: 785,
        }),
        model: serde_json::from_value(serde_json::json!({
            "start_warning": { "warning_ms": 1 },
            "panel": { "long_press_ms": 10_000 },
            "alarms": { "resume_hold_ms": 3_000 },
        }))
        .unwrap(),
        ..RobotSettings::default()
    };
    let mut link = link();
    let (notice, bytes) = layout("F1", 2.0);
    let orders = taken(link.take_init(&pb::InitRobot {
        robot_settings: Some(probe_fleet_interface_conduit::settings_to_pb(&sent)),
        robot_settings_generation: 1,
        robot_settings_hash: sent.hash(),
        layout_current: Some(notice_pb(&notice)),
        ..this_boot()
    }));
    let held = RobotSettings {
        deviation: sent.deviation,
        ..RobotSettings::default()
    };
    assert_eq!(orders.settings.as_deref(), Some(&held));
    assert_eq!(link.settings(), Some(&held));
    let frame = state(&link);
    assert_eq!(frame.handover_boot_id, boot().id.to_string());
    assert_eq!(frame.robot_settings_hash, Some(sent.hash()));

    let report = link.settings_report();
    assert_eq!(
        (&report.boot_id, &report.hash),
        (&boot().id.to_string(), &sent.hash())
    );
    assert_eq!(report.in_force, None);
    let refused: Vec<(&str, &str)> = report
        .refused
        .iter()
        .map(|refused| (refused.path.as_str(), refused.reason.as_str()))
        .collect();
    assert_eq!(
        refused,
        [
            ("start_warning.warning_ms", "out_of_range"),
            ("panel", "unsupported"),
            ("alarms", "unsupported"),
        ]
    );
    link.receive_layout(&notice, &bytes).expect("kept");
    take(
        &mut link,
        &navigate(&task(1), MISSION, &["A", "B"], &notice),
    );

    // The model's groups withdrawn change nothing the robot runs by.
    let orders = link
        .take_sync(&pb::SyncRobot {
            hash: held.hash(),
            scope: Some(pb::sync_robot::Scope::RobotSettings(
                probe_fleet_interface_conduit::settings_to_pb(&held),
            )),
            ..sync("e1", 2)
        })
        .expect("applied");
    assert_eq!(orders, Orders::default());
    assert_eq!(state(&link).robot_settings_hash, Some(held.hash()));
    assert_eq!(link.settings_report().refused, []);
}

/// A robot that cannot take the drive settings does not know how fast it may carry a
/// payload: it refuses new work, and drives on by the settings it held with the work it
/// is on. It takes work again once it is handed settings it can take.
#[test]
fn a_robot_that_refuses_its_drive_settings_takes_no_new_work() {
    use probe_fleet_interface::{DRIVE_SETTINGS_REFUSED, DriveSettings, RobotSettings};

    let massed = |kg| RobotSettings {
        drive: Some(Box::new(DriveSettings {
            body_mass_kg: Some(kg),
            ..DriveSettings::default()
        })),
        ..RobotSettings::default()
    };
    let update = |settings: &RobotSettings, generation| pb::SyncRobot {
        hash: settings.hash(),
        scope: Some(pb::sync_robot::Scope::RobotSettings(
            probe_fleet_interface_conduit::settings_to_pb(settings),
        )),
        ..sync("e1", generation)
    };
    let (good, bad) = (massed(120.0), massed(-1.0));
    let (notice, bytes) = layout("F1", 2.0);
    let handed = |settings: &RobotSettings| {
        let mut link = link();
        taken(link.take_init(&pb::InitRobot {
            robot_settings: Some(probe_fleet_interface_conduit::settings_to_pb(settings)),
            robot_settings_generation: 1,
            robot_settings_hash: settings.hash(),
            layout_current: Some(notice_pb(&notice)),
            ..this_boot()
        }));
        link.receive_layout(&notice, &bytes).expect("kept");
        link
    };
    let work = navigate(&task(1), MISSION, &["A", "B"], &notice);

    let mut fresh = handed(&bad);
    assert_eq!(
        fresh.offer(&work),
        Dispatch::Refuse(DRIVE_SETTINGS_REFUSED.to_owned())
    );
    fresh.take_sync(&update(&good, 2)).expect("applied");
    take(&mut fresh, &work);

    let mut busy = handed(&good);
    take(&mut busy, &work);
    let orders = busy.take_sync(&update(&bad, 2)).expect("applied");
    assert_eq!(orders, Orders::default(), "the work goes on as it was");
    assert_eq!(busy.settings(), Some(&good));
    assert_eq!(state(&busy).robot_settings_hash, Some(bad.hash()));
}

/// The robot reports back the hash the fleet hands over, whatever it would work out
/// itself: a robot of another language need not write the settings as this build does.
#[test]
fn the_settings_hash_goes_back_as_the_fleet_named_it() {
    let mut link = link();
    let settings = |path_mm| pb::RobotSettings {
        deviation: Some(pb::DeviationLimits {
            path_mm,
            heading_mrad: 785,
        }),
        ..Default::default()
    };
    taken(link.take_init(&pb::InitRobot {
        robot_settings: Some(settings(500)),
        robot_settings_generation: 1,
        robot_settings_hash: "as-the-fleet-names-it".to_owned(),
        ..this_boot()
    }));
    assert_eq!(
        state(&link).robot_settings_hash.as_deref(),
        Some("as-the-fleet-names-it")
    );
    link.take_sync(&pb::SyncRobot {
        hash: "another-name".to_owned(),
        scope: Some(pb::sync_robot::Scope::RobotSettings(settings(500))),
        ..sync("e1", 2)
    })
    .expect("applied");
    assert_eq!(
        state(&link).robot_settings_hash.as_deref(),
        Some("another-name"),
        "also of the same settings"
    );
}

/// The handover of a fleet restarted before its solution told it the settings
/// leaves them open: the robot keeps the ones it holds, and takes what that
/// fleet sends once it knows.
#[test]
fn a_handover_that_leaves_the_settings_open_keeps_the_ones_held() {
    use probe_fleet_interface::{DeviationLimits, RobotSettings};

    let held = RobotSettings {
        deviation: Some(DeviationLimits {
            path_mm: 500,
            heading_mrad: 785,
        }),
        ..RobotSettings::default()
    };
    let mut link = link();
    let _ = taken(link.take_init(&pb::InitRobot {
        robot_settings: Some(probe_fleet_interface_conduit::settings_to_pb(&held)),
        robot_settings_generation: 2,
        ..this_boot()
    }));

    let orders = taken(link.take_init(&pb::InitRobot {
        fleet_epoch: "the-restarted-fleet".to_owned(),
        robot_settings: None,
        robot_settings_generation: 0,
        ..this_boot()
    }));

    assert_eq!(orders.settings, None);
    assert_eq!(link.settings(), Some(&held));
    assert_eq!(state(&link).robot_settings_hash, Some(held.hash()));

    let orders = taken(link.take_init(&pb::InitRobot {
        fleet_epoch: "the-restarted-fleet".to_owned(),
        robot_settings: Some(probe_fleet_interface_conduit::settings_to_pb(
            &RobotSettings::default(),
        )),
        robot_settings_generation: 1,
        ..this_boot()
    }));
    assert_eq!(
        orders.settings,
        Some(Box::default()),
        "set to nothing by a fleet that says so"
    );
}

#[test]
fn the_fleets_deviation_limits_reach_the_path_follower_in_its_units() {
    let deviation = super::leg_deviation(probe_fleet_interface::handover::DeviationLimits {
        path_mm: 150,
        heading_mrad: 87,
    });
    assert!((deviation.line_m - 0.15).abs() < 1e-12);
    assert!((deviation.heading_rad - 0.087).abs() < 1e-12);
}

/// Five nodes in a row, `A` to `E`, 2 m apart, linked both ways.
pub(super) fn row(map: &str) -> (BundleNotice, Vec<u8>) {
    let ids = ["A", "B", "C", "D", "E"];
    let nodes = ids
        .iter()
        .zip(0..)
        .map(|(id, i)| LayoutNode {
            id: (*id).into(),
            x: 2.0 * f64::from(i),
            y: 0.0,
            theta: 0.0,
            z: None,
            constraints: Vec::new(),
            service_point: false,
            enabled: true,
            arrival_radius: None,
        })
        .collect();
    let mut links = Vec::new();
    for pair in ids.windows(2) {
        for (from, to) in [(pair[0], pair[1]), (pair[1], pair[0])] {
            links.push(LayoutLink {
                trajectory: None,
                id: format!("{from}-{to}"),
                from: from.into(),
                to: to.into(),
                speed_limit: None,
                cost: None,
                drive: None,
                enabled: true,
            });
        }
    }
    published(&LayoutBundle {
        format: LAYOUT_FORMAT.into(),
        map: map.into(),
        frame: LAYOUT_FRAME.into(),
        nodes,
        links,
        node_arrival_radius: probe_world::DEFAULT_NODE_ARRIVAL_RADIUS_M,
    })
}

/// A door on the standard door's protocol over `medium`, from `before` to `after`.
pub(super) fn door(id: &str, before: &str, after: &str, medium: &str) -> DoorPass {
    let body = probe_world::seeded::standard_body("Probe standard door RF");
    DoorPass {
        equipment_id: id.into(),
        port: "west".into(),
        before: before.into(),
        after: after.into(),
        protocol: PinnedProtocol::new("p-door".into(), 1, medium.into(), false, body),
        comm_id: (medium == "RF").then(|| "DOOR01".into()),
        retries: 0,
    }
}

pub(super) fn through_doors(
    route: &[&str],
    doors: &[DoorPass],
    on: &BundleNotice,
) -> pb::DispatchRequest {
    pb::DispatchRequest {
        doors: doors_to_pb(doors),
        ..navigate(&task(1), MISSION, route, on)
    }
}

fn job(link: &mut Link, msg: &pb::DispatchRequest) -> Job {
    match link.offer(msg) {
        Dispatch::Take(job) => *job,
        other => panic!("expected the task taken, got {other:?}"),
    }
}

fn refusal(link: &mut Link, msg: &pb::DispatchRequest) -> String {
    match link.offer(msg) {
        Dispatch::Refuse(reason) => reason,
        other => panic!("expected the task refused, got {other:?}"),
    }
}

fn xs(path: &[probe_robot::types::Waypoint]) -> Vec<f64> {
    path.iter().map(|w| w.x).collect()
}

/// A route through a door is driven up to the node before it, through it, and on
/// from the node past it, each piece naming the route's nodes it stands for.
#[test]
fn a_route_through_a_door_is_driven_in_pieces_split_at_it() {
    let on = row("f1");
    let mut link = ready(&on);
    let route = ["A", "B", "C", "D", "E"];
    let job = job(
        &mut link,
        &through_doors(&route, &[door("door-1", "B", "C", "RF")], &on.0),
    );

    assert_eq!(xs(&job.path), [0.0, 2.0]);
    assert_eq!(job.route_of, [0, 1]);
    let [leg] = job.doors.as_slice() else {
        panic!("one door, got {:?}", job.doors);
    };
    assert_eq!(leg.door.equipment_id, "door-1");
    assert_eq!(xs(&leg.through), [2.0, 4.0]);
    assert_eq!(leg.through_route_of, [1, 2]);
    assert_eq!(xs(&leg.then), [4.0, 6.0, 8.0]);
    assert_eq!(leg.then_route_of, [2, 3, 4]);
}

/// A route that starts at the node before a door drives through it first, and one
/// that ends past it drives nothing on.
#[test]
fn a_route_from_a_door_drives_through_it_first() {
    let on = row("f1");
    let mut link = ready(&on);
    let job = job(
        &mut link,
        &through_doors(&["B", "C"], &[door("door-1", "B", "C", "RF")], &on.0),
    );

    assert!(job.path.is_empty());
    assert_eq!(xs(&job.doors[0].through), [2.0, 4.0]);
    assert_eq!(job.doors[0].through_route_of, [0, 1]);
    assert!(job.doors[0].then.is_empty());
}

/// Doors the robot cannot pass are refused before it moves, each with its reason.
#[test]
fn doors_the_robot_cannot_pass_are_refused_before_it_moves() {
    let on = row("f1");
    let route = ["A", "B", "C", "D", "E"];
    let mut link = ready(&on);
    let mut refused = |doors: &[DoorPass]| refusal(&mut link, &through_doors(&route, doors, &on.0));

    let no_pass = "the route runs nowhere from";
    assert!(refused(&[door("door-1", "B", "X", "RF")]).contains(no_pass));
    assert!(refused(&[door("door-1", "C", "B", "RF")]).contains(no_pass));
    assert!(
        refused(&[door("door-1", "B", "D", "RF")]).contains(no_pass),
        "not straight"
    );
    let out_of_order = [
        door("door-2", "C", "D", "RF"),
        door("door-1", "A", "B", "RF"),
    ];
    assert!(refused(&out_of_order).contains("doors[1]"));
    let mut transfer = door("door-1", "B", "C", "RF");
    transfer.protocol = rf_protocol();
    assert!(refused(&[transfer]).contains("passes no door"));
    assert!(refused(&[door("door-1", "B", "C", "IR")]).contains("needs pio_ir"));
    assert_eq!(state(&link).executing_task, "", "nothing taken");
}

/// The fleet's cancel at a door is taken, not refused: it calls the pass off and
/// the task stays until the robot stands clear of the door. Meanwhile the robot,
/// resting at the door, is working.
#[test]
fn a_cancel_at_a_door_calls_the_pass_off_and_keeps_the_task() {
    let on = row("f1");
    let mut link = ready(&on);
    let job = job(
        &mut link,
        &through_doors(&["A", "B", "C"], &[door("door-1", "B", "C", "RF")], &on.0),
    );
    let call_off = link.begin_door(job.run).unwrap();
    assert_eq!(
        frame(&link, idle_automatic(), &ActiveAlarms::NONE).run_state,
        pb::RunState::Working as i32
    );

    let orders = link
        .take_interrupt(&interrupt(pb::InterruptKind::CancelTask, &task(1)))
        .unwrap();
    assert_eq!((orders.robot.as_slice(), orders.ended), (&[][..], None));
    assert!(call_off.load(std::sync::atomic::Ordering::Acquire));
    assert_eq!(state(&link).executing_task, task(1));

    link.end_door(job.run);
    let ended = link
        .failed(job.run, CANCELLED, None, None)
        .expect("the task ends once the pass is over");
    assert_eq!(ended.error, CANCELLED);
}

/// A door left open behind the robot rides the state frames until one goes out,
/// and no frame after.
#[test]
fn a_door_left_open_rides_the_next_frame_out_once() {
    let on = row("f1");
    let mut link = ready(&on);
    let job = job(
        &mut link,
        &through_doors(&["A", "B", "C"], &[door("door-1", "B", "C", "RF")], &on.0),
    );
    link.left_door_open(job.run, "door-1", 6);

    let frame = state(&link);
    assert_eq!(frame.doors_left_open.len(), 1);
    assert_eq!(frame.doors_left_open[0].equipment_id, "door-1");
    assert_eq!(frame.doors_left_open[0].stage, 6);
    assert_eq!(state(&link).doors_left_open.len(), 1, "until one goes out");
    let sent = link.doors_left_open_sent(frame.doors_left_open.len());
    assert!(state(&link).doors_left_open.is_empty());

    // The link found down after that frame went out: it is carried again, ahead
    // of a door left open since.
    link.left_door_open(job.run, "door-2", 6);
    link.doors_left_open_again(sent);
    let again: Vec<_> = state(&link)
        .doors_left_open
        .into_iter()
        .map(|door| door.equipment_id)
        .collect();
    assert_eq!(again, ["door-1", "door-2"]);
}

/// A system reset the robot refused rides the state frames until one goes out,
/// numbered from 1 in its boot, and again ahead of later ones after a frame that
/// was lost. Neither the refusals nor the ending for a reset outlast the process.
#[test]
fn a_refused_system_reset_rides_the_next_frame_out_once_and_no_boot_after() {
    use probe_fleet_interface::{SystemResetRefusal, SystemResetRefusalReason};
    use probe_robot::system_reset::SystemResetRefusal as Refused;

    let mut link = link();
    link.refused_system_reset(Refused::Moving);
    let frame = state(&link);
    assert_eq!(
        frame.system_reset_refusals,
        probe_fleet_interface_conduit::system_reset_refusals_to_pb(&[SystemResetRefusal {
            seq: 1,
            reason: SystemResetRefusalReason::Moving,
        }])
    );
    assert!(!frame.ending_for_system_reset);
    assert_eq!(
        state(&link).system_reset_refusals.len(),
        1,
        "until one goes out"
    );
    link.system_reset_refusals_sent(frame.system_reset_refusals.len());
    assert!(state(&link).system_reset_refusals.is_empty());

    // The next refusal is numbered after the last.
    link.refused_system_reset(Refused::NoAgent);
    let next: Vec<_> = state(&link)
        .system_reset_refusals
        .into_iter()
        .map(|refusal| (refusal.seq, refusal.reason()))
        .collect();
    assert_eq!(next, [(2, pb::SystemResetRefusalReason::NoAgent)]);

    let kept = link.kept();
    assert!(kept.system_reset_refusals.is_empty() && !kept.ending_for_system_reset);
    let mut next_boot =
        super::Link::new(link.identity.clone(), Boot::start(), AlarmTable::catalog());
    next_boot.restore(&kept);
    let first = state(&next_boot);
    assert!(first.system_reset_refusals.is_empty() && !first.ending_for_system_reset);
}

/// From the moment the robot takes a system reset every state frame says it is
/// ending for one, so the frame the fleet hears last tells why it went silent.
#[test]
fn every_frame_after_a_system_reset_is_taken_says_the_robot_is_ending_for_it() {
    let link = link();
    let frame = |ending: bool| {
        link.state(
            &Observed {
                pose: Pose::new(1.0, 2.0, 0.5),
                velocity: RobotVelocity::ZERO,
                duty: duty(),
                alarms: &ActiveAlarms::default(),
                load: Some(true),
                slot_loads: &[],
                utc_offset_s: 0,
                self_check: None,
                drive: None,
                field_stand_reach_m: None,
                counters_revision: None,
                alarm_params: None,
                link: None,
                ending_for_system_reset: ending,
            },
            WALL_MS,
        )
    };
    assert!(!frame(false).ending_for_system_reset);
    assert!(frame(true).ending_for_system_reset);
}

/// A release of more of task `task`'s route, up to its node `until`, numbered
/// `revision` within try `attempt`, naming the route `link` holds as the fleet
/// names it.
fn release(
    link: &Link,
    task: &str,
    attempt: u32,
    revision: u32,
    until: u32,
) -> pb::InterruptRequest {
    let route_hash = state(link)
        .held_route
        .and_then(|held| held.route)
        .map(|route| route.hash)
        .unwrap_or_default();
    pb::InterruptRequest {
        attempt,
        revision,
        released_until: until,
        route_hash,
        ..interrupt(pb::InterruptKind::Release, task)
    }
}

/// A release that names another route than the one the robot holds for the task
/// is dropped: its index counts in a route the robot is not on. One that names
/// none is dropped too. Neither is said back, so the fleet sends it again.
#[test]
fn a_release_for_another_route_is_dropped() {
    let on = row("f1");
    let mut link = ready(&on);
    let route = ["A", "B", "C", "D", "E"];
    job(
        &mut link,
        &released(navigate(&task(1), MISSION, &route, &on.0), 1),
    );
    let id = task(1);

    for (hash, what) in [("0123456789abcdef", "another route"), ("", "no route")] {
        let other = pb::InterruptRequest {
            route_hash: hash.into(),
            ..release(&link, &id, 2, 1, 3)
        };
        let orders = link.take_interrupt(&other).expect(what);
        assert!(orders.robot.is_empty(), "{what}: nothing let on");
        assert_eq!(held(&link), Some((0, 1)), "{what}: the release held stays");
    }

    let orders = link.take_interrupt(&release(&link, &id, 2, 1, 3)).unwrap();
    assert!(!orders.robot.is_empty(), "the route held");
    assert_eq!(held(&link), Some((1, 3)));
}

/// The release the state frame says the robot holds, as its number and node.
fn held(link: &Link) -> Option<(u32, u32)> {
    state(link).release.map(|held| (held.revision, held.until))
}

/// `msg` released up to the route's node `until`.
fn released(msg: pb::DispatchRequest, until: u32) -> pb::DispatchRequest {
    pb::DispatchRequest {
        released_until: Some(until),
        ..msg
    }
}

/// A dispatch released part of its route starts the path released that far, the
/// release on the path's start, and says what it holds on the state frame.
#[test]
fn a_windowed_dispatch_releases_its_first_piece_ahead_of_the_path() {
    let on = row("f1");
    let mut link = ready(&on);
    let route = ["A", "B", "C", "D", "E"];
    let job = job(
        &mut link,
        &released(navigate(&task(1), MISSION, &route, &on.0), 2),
    );
    assert_eq!(job.released, Some(2));
    assert_eq!(job.last_node, 4);
    let [stage, path] = super::mqtt::path_commands(&job);
    assert!(stage.is_none());
    assert!(
        matches!(path, Some(ControlCommand::StartNavigation { task_id, released: Some(3), .. }) if task_id == job.path_id),
        "up to C, on the path's start: {path:?}"
    );
    assert_eq!(held(&link), Some((0, 2)));
}

/// A release lets the robot on only for the task and try it is on, only further
/// than it holds, and only within the route; the robot drives the piece it is on
/// as far, and says so.
#[test]
fn a_release_lets_the_robot_on_only_for_its_try_and_only_further() {
    let on = row("f1");
    let mut link = ready(&on);
    let route = ["A", "B", "C", "D", "E"];
    let job = job(
        &mut link,
        &released(navigate(&task(1), MISSION, &route, &on.0), 1),
    );
    let id = task(1);

    assert!(
        link.take_interrupt(&release(&link, &task(9), 2, 1, 3))
            .is_err(),
        "another task"
    );
    assert!(
        link.take_interrupt(&release(&link, &id, 1, 1, 3)).is_err(),
        "an earlier try"
    );
    assert_eq!(held(&link), Some((0, 1)));

    let orders = link.take_interrupt(&release(&link, &id, 2, 1, 3)).unwrap();
    assert_eq!(
        orders.robot,
        [RobotOrder::Release {
            path: job.path_id,
            count: 4
        }]
    );
    assert_eq!(held(&link), Some((1, 3)));
    assert!(link.released_through(3) && !link.released_through(4));

    for (again, why) in [
        (release(&link, &id, 2, 1, 3), "a repeat"),
        (release(&link, &id, 2, 2, 2), "a smaller one"),
        (
            release(&link, &id, 2, 0, 3),
            "an older number that reaches no further",
        ),
    ] {
        let orders = link.take_interrupt(&again).unwrap();
        assert!(orders.robot.is_empty(), "{why} is dropped: {orders:?}");
    }
    assert_eq!(held(&link), Some((1, 3)));
    assert!(
        link.take_interrupt(&release(&link, &id, 2, 3, 5))
            .unwrap_err()
            .contains("past the route's last node")
    );
}

/// A release that goes further is taken whatever its number, and the state frame
/// says the number it came with: a fleet that numbers on from a stale reading must
/// not have a farther release dropped.
#[test]
fn a_farther_release_is_taken_whatever_its_number() {
    let on = row("f1");
    let mut link = ready(&on);
    let route = ["A", "B", "C", "D", "E"];
    job(
        &mut link,
        &released(navigate(&task(1), MISSION, &route, &on.0), 1),
    );
    let id = task(1);

    assert!(link.take_interrupt(&release(&link, &id, 2, 5, 2)).is_ok());
    assert_eq!(held(&link), Some((5, 2)));
    let orders = link.take_interrupt(&release(&link, &id, 2, 1, 3)).unwrap();
    assert!(!orders.robot.is_empty(), "a lower number, farther on");
    assert_eq!(held(&link), Some((1, 3)));
}

/// The robot stops on nodes and does not announce a stop between them, so a
/// release or a dispatch that asks for one is refused and changes nothing.
#[test]
fn a_release_between_two_nodes_is_refused() {
    let on = row("f1");
    let mut link = ready(&on);
    let route = ["A", "B", "C", "D", "E"];
    let dispatch = released(navigate(&task(1), MISSION, &route, &on.0), 1);
    let beyond = pb::DispatchRequest {
        released_beyond_mm: 300,
        ..dispatch.clone()
    };
    assert!(refusal(&mut link, &beyond).contains("released_beyond_mm"));
    job(&mut link, &dispatch);
    let id = task(1);

    let between = pb::InterruptRequest {
        released_beyond_mm: 300,
        ..release(&link, &id, 2, 1, 2)
    };
    assert!(
        link.take_interrupt(&between)
            .unwrap_err()
            .contains("released_beyond_mm")
    );
    assert_eq!(held(&link), Some((0, 1)), "nothing taken");
}

/// The route the robot holds as its dispatch named it: the try, the layout the
/// route was planned on, the two flags and the port's hash of them with the nodes.
fn held_route_of(msg: &pb::DispatchRequest) -> pb::HeldRoute {
    let layout = msg
        .layout
        .as_ref()
        .and_then(probe_fleet_interface_conduit::layout_from_pb);
    pb::HeldRoute {
        attempt: msg.attempt,
        hash: probe_fleet_interface::route_hash(
            layout.as_ref(),
            msg.starts_on_link,
            msg.rejoin,
            &msg.route,
        ),
        layout: msg.layout.clone(),
        starts_on_link: msg.starts_on_link,
        rejoin: msg.rejoin,
    }
}

/// Every state frame says what route the robot holds: none while it is idle or
/// once its task is over, and the route of the dispatch it took while it is on
/// it. Not saying would read as a robot that does not speak of its route.
#[test]
fn the_state_frame_says_the_route_held_and_that_none_is_held() {
    let on = row("f1");
    let mut link = ready(&on);
    let none = Some(pb::HeldRouteReport { route: None });
    assert_eq!(state(&link).held_route, none, "idle");

    let msg = navigate(&task(1), MISSION, &["A", "B", "C"], &on.0);
    let run = take(&mut link, &msg);
    assert_eq!(
        state(&link).held_route,
        Some(pb::HeldRouteReport {
            route: Some(held_route_of(&msg)),
        }),
        "on the task"
    );

    assert!(link.completed(run));
    assert_eq!(state(&link).held_route, none, "the task is over");
}

/// Asked, the robot says the route it holds with its nodes, as its state frame
/// says it; holding none, it says so. The answer goes out on the event topic.
#[test]
fn a_question_about_the_route_is_answered_with_its_nodes() {
    let on = row("f1");
    let mut link = ready(&on);
    let idle = link
        .take_interrupt(&interrupt(pb::InterruptKind::SayRoute, ""))
        .expect("answered while idle");
    assert_eq!(
        idle.report.as_deref(),
        Some(&pb::RouteReport {
            task_id: String::new(),
            route: None,
            nodes: Vec::new(),
        })
    );
    assert!(idle.robot.is_empty(), "a question orders nothing");

    let msg = navigate(&task(1), MISSION, &["A", "B", "C"], &on.0);
    take(&mut link, &msg);
    let on_it = link
        .take_interrupt(&interrupt(pb::InterruptKind::SayRoute, ""))
        .expect("answered on the task");
    assert_eq!(
        on_it.report.as_deref(),
        Some(&pb::RouteReport {
            task_id: task(1),
            route: Some(held_route_of(&msg)),
            nodes: vec!["A".into(), "B".into(), "C".into()],
        })
    );
    assert_eq!(
        on_it.report.and_then(|report| report.route),
        state(&link).held_route.and_then(|held| held.route),
        "the answer and the frame name the same route"
    );
}

/// A dispatch of the task the robot is on that names another route is refused:
/// taken as a copy, the robot would drive the old route while the fleet reads
/// the new one. A copy of the same route is still a copy, and one of a task the
/// robot finished is answered as it was.
#[test]
fn a_dispatch_of_the_task_under_way_with_another_route_is_refused() {
    let on = row("f1");
    let mut link = ready(&on);
    let msg = navigate(&task(1), MISSION, &["A", "B", "C"], &on.0);
    let run = take(&mut link, &msg);

    let other = navigate(&task(1), MISSION, &["A", "B", "D"], &on.0);
    assert_eq!(
        refusal(&mut link, &other),
        probe_fleet_interface::ROUTE_DIFFERS
    );
    assert_eq!(
        state(&link).held_route.and_then(|held| held.route),
        Some(held_route_of(&msg)),
        "the route held is the first"
    );
    assert!(matches!(link.offer(&msg), Dispatch::Held), "a copy");

    assert!(link.completed(run));
    assert!(
        matches!(link.offer(&other), Dispatch::Held),
        "a task finished is answered as before"
    );
}

/// A task the robot gave up holds no route: the frame and an answer say none.
/// The next try of that task is new work, taken with the route it brings.
#[test]
fn a_task_given_up_holds_no_route_and_its_next_try_brings_its_own() {
    let on = row("f1");
    let mut link = ready(&on);
    take(
        &mut link,
        &navigate(&task(1), MISSION, &["A", "B", "C"], &on.0),
    );
    let stopped = link
        .take_interrupt(&interrupt(pb::InterruptKind::EmergencyStop, ""))
        .unwrap();
    assert!(stopped.ended.is_some(), "the task is given up");
    assert_eq!(
        state(&link).held_route,
        Some(pb::HeldRouteReport { route: None })
    );
    let asked = link
        .take_interrupt(&interrupt(pb::InterruptKind::SayRoute, ""))
        .unwrap();
    assert_eq!(
        asked.report.as_deref(),
        Some(&pb::RouteReport::default()),
        "none held"
    );

    let next = pb::DispatchRequest {
        attempt: 3,
        ..navigate(&task(1), MISSION, &["A", "B", "C", "D"], &on.0)
    };
    take(&mut link, &next);
    assert_eq!(
        state(&link).held_route.and_then(|held| held.route),
        Some(held_route_of(&next))
    );
}

/// No release ends inside a door's pass, where the door would close on the robot;
/// the robot begins the door's stages only once the route is released past it.
#[test]
fn a_release_never_ends_inside_a_door_pass() {
    assert!(
        super::release_refused(2, 5, &[(1, 3)])
            .is_some_and(|why| why.contains("inside a door's pass"))
    );
    assert_eq!(super::release_refused(3, 5, &[(1, 3)]), None);

    let on = row("f1");
    let route = ["A", "B", "C", "D", "E"];
    let mut link = ready(&on);
    let job = job(
        &mut link,
        &released(
            through_doors(&route, &[door("door-1", "B", "C", "RF")], &on.0),
            1,
        ),
    );
    assert_eq!((job.doors[0].before, job.doors[0].after), (1, 2));
    assert!(!link.released_through(2), "the door's stages wait");
    link.take_interrupt(&release(&link, &task(1), 2, 1, 2))
        .unwrap();
    assert!(link.released_through(2), "released past the door");
}

/// A door's pass is where the route runs straight from the node before it to the
/// node past it, not where the route first meets either: a robot on the link
/// beside a door, routed back over the door's node first, is released up to that
/// node and drives on, and a route that meets the node past the door first is
/// still taken.
#[test]
fn a_door_pass_is_read_where_the_route_runs_through_it() {
    let on = row("f1");
    let mut link = ready(&on);
    let back_over = pb::DispatchRequest {
        starts_on_link: true,
        ..released(
            through_doors(
                &["B", "A", "B", "C", "D"],
                &[door("door-1", "B", "C", "RF")],
                &on.0,
            ),
            1,
        )
    };
    let taken = job(&mut link, &back_over);
    assert_eq!((taken.doors[0].before, taken.doors[0].after), (2, 3));
    assert_eq!(taken.released, Some(1));

    let mut link = ready(&on);
    let past_first = through_doors(
        &["C", "B", "A", "B", "C"],
        &[door("door-1", "B", "C", "RF")],
        &on.0,
    );
    let job = job(&mut link, &past_first);
    assert_eq!((job.doors[0].before, job.doors[0].after), (3, 4));
}

/// A dispatch released behind the link the robot stands on, or past its route's
/// end, is refused before the robot moves.
#[test]
fn a_dispatch_released_behind_its_first_link_or_past_its_end_is_refused() {
    let on = row("f1");
    let route = ["A", "B", "C", "D", "E"];
    let mut link = ready(&on);
    let joined = pb::DispatchRequest {
        starts_on_link: true,
        ..released(navigate(&task(1), MISSION, &route, &on.0), 0)
    };
    assert!(refusal(&mut link, &joined).contains("behind the link it stands on"));
    assert!(
        refusal(
            &mut link,
            &released(navigate(&task(1), MISSION, &route, &on.0), 5)
        )
        .contains("past the route's last node")
    );
}

/// A route dispatched whole, as a fleet that does not release sends it, has
/// nothing left to release, and the state frame says nothing of a release.
#[test]
fn a_route_dispatched_whole_takes_no_release() {
    let on = row("f1");
    let mut link = ready(&on);
    let job = job(
        &mut link,
        &navigate(&task(1), MISSION, &["A", "B", "C"], &on.0),
    );
    assert_eq!(job.released, None);
    let orders = link
        .take_interrupt(&release(&link, &task(1), 2, 1, 2))
        .unwrap();
    assert!(orders.robot.is_empty());
    assert_eq!(held(&link), None);
    assert!(link.released_through(2));
}

/// The frame carries the field reach in whole millimetres rounded up, so the
/// fleet never reads the fields shorter than they are; a robot without field
/// sets says nothing.
#[test]
fn the_frame_carries_the_field_reach_rounded_up() {
    let link = link();
    let reach = |field_stand_reach_m| {
        link.state(
            &Observed {
                pose: Pose::new(1.0, 2.0, 0.5),
                velocity: RobotVelocity::ZERO,
                duty: duty(),
                alarms: &ActiveAlarms::NONE,
                load: None,
                slot_loads: &[],
                utc_offset_s: 0,
                self_check: None,
                drive: None,
                field_stand_reach_m,
                counters_revision: None,
                alarm_params: None,
                link: None,
                ending_for_system_reset: false,
            },
            WALL_MS,
        )
        .field_stand_reach_mm
    };
    assert_eq!(reach(Some(0.8001)), Some(801));
    assert_eq!(reach(Some(0.81)), Some(810));
    assert_eq!(reach(Some(-0.2)), Some(0), "behind the body front");
    assert_eq!(reach(Some(f64::NAN)), None);
    assert_eq!(reach(None), None);
}

/// A raised alarm carries the params set for its code; one with none set, or a
/// state frame read without the table, carries none.
#[test]
fn a_raised_alarm_carries_its_code_s_params() {
    let link = link_with(&[]);
    let params = crate::alarm_params::AlarmParams::default();
    params.set(
        codes::RT_TICKS_LATE,
        std::collections::BTreeMap::from([("window_s".to_owned(), "10".to_owned())]),
    );
    let mut alarms = ActiveAlarms::NONE;
    alarms.raise(codes::RT_TICKS_LATE);
    alarms.raise(codes::HOST_MEMORY_DANGER);
    let reported = |sent: &pb::RobotState, code: probe_robot::AlarmCode| {
        sent.alarms
            .iter()
            .find(|a| a.code == code.name())
            .expect("reported")
            .params
            .clone()
    };
    let sent = frame_with(&link, duty(), &alarms, Some(&params));
    let late = reported(&sent, codes::RT_TICKS_LATE);
    assert_eq!(late.get("window_s").map(String::as_str), Some("10"));
    assert!(reported(&sent, codes::HOST_MEMORY_DANGER).is_empty());
    let without = frame(&link, duty(), &alarms);
    assert!(reported(&without, codes::RT_TICKS_LATE).is_empty());
}

/// A handover from the same fleet run with a cancel verdict on the task held.
fn cancel_verdict(task_id: &str) -> pb::InitRobot {
    pb::InitRobot {
        reclaim: vec![pb::ReclaimVerdict {
            task_id: task_id.to_owned(),
            action: pb::ReclaimAction::Cancel.into(),
        }],
        ..this_boot()
    }
}

/// A handover's cancel verdict ends the task as safely as the fleet's cancel
/// does: a driving robot stands first, and the task ends when the runtime says
/// so.
#[test]
fn a_cancel_verdict_on_a_driving_robot_waits_for_it_to_stand() {
    let on = layout("f1", 2.0);
    let mut link = ready(&on);
    let one = take(&mut link, &navigate(&task(1), MISSION, &["B"], &on.0));

    let orders = taken(link.take_init(&cancel_verdict(&task(1))));
    assert_eq!(orders.robot, [RobotOrder::CancelTask]);
    assert_eq!(orders.ended, None, "the task ends once the robot stands");
    assert_eq!(state(&link).executing_task, task(1));
    let ended = link.failed(one, CANCELLED, None, None).unwrap();
    assert_eq!(ended.error, CANCELLED);
}

/// A handover's cancel verdict at a door calls the pass off, as the fleet's
/// cancel does: the robot clears the door before the task ends.
#[test]
fn a_cancel_verdict_at_a_door_calls_the_pass_off() {
    let on = row("f1");
    let mut link = ready(&on);
    let job = job(
        &mut link,
        &through_doors(&["A", "B", "C"], &[door("door-1", "B", "C", "RF")], &on.0),
    );
    let call_off = link.begin_door(job.run).unwrap();

    let orders = taken(link.take_init(&cancel_verdict(&task(1))));
    assert_eq!((orders.robot.as_slice(), orders.ended), (&[][..], None));
    assert!(call_off.load(std::sync::atomic::Ordering::Acquire));
    assert_eq!(state(&link).executing_task, task(1));
}

/// A handover's cancel verdict during a charge winds the charge down, as the
/// fleet's cancel does, instead of being left.
#[test]
fn a_cancel_verdict_during_a_charge_stops_it() {
    let on = docked("f1");
    let mut link = ready(&on);
    let Dispatch::Take(job) = link.offer(&charge(&task(1), &on.0)) else {
        panic!("a robot with a charge contactor takes a charge");
    };
    assert!(link.begin_handshake(job.run));
    let stop = link.charge_stop();

    let orders = taken(link.take_init(&cancel_verdict(&task(1))));
    assert!(stop.load(std::sync::atomic::Ordering::Acquire));
    assert_eq!((orders.robot.as_slice(), orders.ended), (&[][..], None));
    link.end_handshake(job.run);
}

/// An emergency stop in a handshake ends the task at once, but the handshake
/// holds the PIO module and the port until it has wound down: until then no new
/// work is taken, and the fleet's next layout does not switch on under it.
#[test]
fn an_emergency_stop_in_a_handshake_takes_no_work_until_the_handshake_ends() {
    let on = layout("f1", 2.0);
    let new = layout("f1", 5.0);
    let mut link = ready(&on);
    let one = take(&mut link, &navigate(&task(1), MISSION, &["B"], &on.0));
    link.path_driven(one);
    assert!(link.begin_handshake(one));
    taken(link.take_init(&pb::InitRobot {
        layout_current: Some(notice_pb(&new.0)),
        ..this_boot()
    }));
    assert!(!link.receive_layout(&new.0, &new.1).unwrap());

    let stopped = link
        .take_interrupt(&interrupt(pb::InterruptKind::EmergencyStop, ""))
        .unwrap();
    assert_eq!(stopped.ended.unwrap().error, EMERGENCY_STOP);
    assert_eq!(
        state(&link).layout_active.unwrap().layout,
        Some(layout_ref(&on.0)),
        "the handshake still runs on the layout it began on"
    );
    assert!(
        matches!(link.offer(&navigate(&task(2), MISSION, &["A"], &on.0)), Dispatch::Refuse(ref r) if r == BUSY),
        "no work while the handshake winds down"
    );

    link.end_handshake(one);
    assert_eq!(
        state(&link).layout_active.unwrap().layout,
        Some(layout_ref(&new.0))
    );
    assert!(matches!(
        link.offer(&navigate(&task(2), MISSION, &["A"], &new.0)),
        Dispatch::Take(_)
    ));
}

/// Back on its broker after the link dropped, the robot takes the fleet's
/// handover whole though it comes from the same fleet run: a pause set or a hold
/// verdict reached while it was off its broker stands it, as the fleet's pause
/// sent meanwhile was lost with the connection. A copy on the same connection
/// still sets no hold.
#[test]
fn a_handover_after_the_link_dropped_sets_the_hold_though_from_the_same_fleet_run() {
    let on = layout("f1", 2.0);
    for paused in [true, false] {
        let mut link = ready(&on);
        link.offer(&navigate(&task(1), MISSION, &["B"], &on.0));
        let handover = || pb::InitRobot {
            paused,
            reclaim: vec![pb::ReclaimVerdict {
                task_id: task(1),
                action: if paused {
                    pb::ReclaimAction::Continue
                } else {
                    pb::ReclaimAction::Hold
                }
                .into(),
            }],
            ..this_boot()
        };
        link.connection_lost();
        let orders = taken(link.take_init(&handover()));
        assert_eq!(orders.robot, [RobotOrder::Hold(true)], "paused {paused}");
        let again = taken(link.take_init(&handover()));
        assert!(again.robot.is_empty(), "a copy on the same connection");
    }
}

/// A door passed counts its piece driven: standing past the door for more of the
/// route, the robot reports itself past it, and the fleet's cancel ends the task
/// at once instead of waiting on a runtime that has nothing left to cancel.
#[test]
fn a_door_passed_counts_its_piece_driven() {
    let on = row("f1");
    let mut link = ready(&on);
    let job = job(
        &mut link,
        &through_doors(&["A", "B", "C"], &[door("door-1", "B", "C", "RF")], &on.0),
    );
    let leg = &job.doors[0];
    link.piece(job.run, Uuid::new_v4(), leg.through_route_of.clone());
    link.begin_door(job.run).unwrap();
    assert!(link.door_passed(job.run));

    assert!(
        frame(&link, idle_automatic(), &ActiveAlarms::NONE).route_next > Some(leg.before),
        "past the door"
    );
    let orders = link
        .take_interrupt(&interrupt(pb::InterruptKind::CancelTask, &task(1)))
        .unwrap();
    assert_eq!(orders.ended.map(|e| e.error), Some(CANCELLED.to_owned()));
}

/// A door pass whose task an emergency stop ended while the door was being opened
/// or closed sends the robot no further: once the stop is reset, the door run's
/// end must not start the route past the door on a task no longer the robot's.
#[test]
fn a_door_passed_on_a_task_left_to_an_emergency_stop_drives_no_further() {
    let on = row("f1");
    let mut link = ready(&on);
    let job = job(
        &mut link,
        &through_doors(
            &["A", "B", "C", "D"],
            &[door("door-1", "B", "C", "RF")],
            &on.0,
        ),
    );
    link.piece(
        job.run,
        Uuid::new_v4(),
        job.doors[0].through_route_of.clone(),
    );
    link.begin_door(job.run).unwrap();
    let stopped = link
        .take_interrupt(&interrupt(pb::InterruptKind::EmergencyStop, ""))
        .unwrap();
    assert_eq!(stopped.ended.unwrap().error, EMERGENCY_STOP);

    assert!(!link.door_passed(job.run), "the robot left the task");
    assert_eq!(link.work(), None, "the pass is over");
}

/// A door passed on a task the robot still holds lets it drive on past the door.
#[test]
fn a_door_passed_on_the_task_held_drives_on() {
    let on = row("f1");
    let mut link = ready(&on);
    let job = job(
        &mut link,
        &through_doors(
            &["A", "B", "C", "D"],
            &[door("door-1", "B", "C", "RF")],
            &on.0,
        ),
    );
    link.piece(
        job.run,
        Uuid::new_v4(),
        job.doors[0].through_route_of.clone(),
    );
    link.begin_door(job.run).unwrap();

    assert!(link.door_passed(job.run));
}

/// The work the link tells the host it holds: the task while on it, nothing by
/// name while a handshake it left winds down, and none once that has ended.
#[test]
fn the_work_the_link_holds_names_the_task_and_a_handshake_left_running() {
    let on = layout("f1", 2.0);
    let mut link = ready(&on);
    assert_eq!(link.work(), None);
    let one = take(&mut link, &navigate(&task(1), MISSION, &["B"], &on.0));
    assert_eq!(link.work(), Some(task(1)));
    link.path_driven(one);
    assert!(link.begin_handshake(one));
    link.take_interrupt(&interrupt(pb::InterruptKind::EmergencyStop, ""))
        .unwrap();
    assert_eq!(link.work(), Some(String::new()), "the handshake still runs");
    link.end_handshake(one);
    assert_eq!(link.work(), None);
}

/// A robot that may not drive out of the dock it stands in refuses the drive that starts
/// out of it, saying why, and no other.
#[test]
fn a_drive_out_of_a_dock_is_refused_while_the_robot_may_not_leave_it() {
    use crate::port_work::StaysInDock;
    let on = docked("f1");
    let mut link = ready(&on);
    link.sense_dock(Some(StaysInDock::PayloadBetween));
    match link.offer(&navigate(&task(1), "m1", &["B", "A"], &on.0)) {
        Dispatch::Refuse(reason) => assert_eq!(reason, StaysInDock::PayloadBetween.to_string()),
        other => panic!("the drive out is refused, got {other:?}"),
    }
    link.sense_dock(None);
    let out = take(&mut link, &navigate(&task(1), "m1", &["B", "A"], &on.0));
    assert!(link.completed(out));
    link.sense_device(true);
    let refused = refusal(&mut link, &navigate(&task(2), "m1", &["B", "A"], &on.0));
    assert_eq!(refused, StaysInDock::DeviceMoves.to_string());
    take(&mut link, &navigate(&task(2), "m1", &["A", "B"], &on.0));
}

/// Work at the dock the robot stands in is taken from its contact node, where the robot
/// comes out by itself, and refused by a route from the entry node, which would have it set
/// off with a turn in the equipment.
#[test]
fn work_at_the_dock_the_robot_stands_in_is_taken_only_from_its_contact_node() {
    let on = docked("f1");
    let mut link = ready(&on);
    let contact = link
        .layouts
        .node(Some(&bundle_ref(&on.0)), "B")
        .expect("the contact node");
    link.sense_pose(Pose::new(contact.0, contact.1, 0.0));
    let work = pick(&task(1), Some(rf_protocol()), &on.0);
    match link.offer(&work) {
        Dispatch::Refuse(reason) => assert_eq!(reason, crate::port_work::IN_THE_DOCK),
        other => panic!("the route from the entry node is refused, got {other:?}"),
    }
    let Dispatch::Take(job) = link.offer(&pb::DispatchRequest {
        route: vec!["B".to_owned()],
        ..work
    }) else {
        panic!("the pick given again is taken");
    };
    assert!(job.path.is_empty() && job.dock.is_some());
}

/// A charge where the robot stands drives it out of the dock in the end, so it is refused
/// where a drive out would be. Work given again there is taken: it looks at its payload
/// itself before it comes out.
#[test]
fn a_robot_kept_in_the_dock_takes_no_charge_there() {
    use crate::port_work::StaysInDock;

    let on = docked("f1");
    let mut link = ready(&on);
    link.sense_pose(Pose::new(5.0, 0.0, 0.0));
    let here = pb::DispatchRequest {
        route: vec!["B".to_owned()],
        ..charge(&task(1), &on.0)
    };
    for stays in StaysInDock::ALL {
        link.sense_dock(Some(stays));
        let Dispatch::Refuse(reason) = link.offer(&here) else {
            panic!("{stays:?}: a charge was taken");
        };
        assert_eq!(reason, stays.to_string());
    }
    let protocol = PinnedProtocol::new("p-1".into(), 2, "RF".into(), false, transfer_protocol());
    let again = pb::DispatchRequest {
        route: vec!["B".to_owned()],
        ..port_task(&task(2), TransferDirection::Receive, Some(protocol), &on.0)
    };
    assert!(!job(&mut link, &again).drives());

    let mut link = ready(&on);
    link.sense_pose(Pose::new(5.0, 0.0, 0.0));
    link.sense_dock(None);
    assert!(!job(&mut link, &here).drives(), "charges where it stands");
}

/// A pick or drop to finish from midway is taken by a robot that stands docked at the port,
/// its load sensor reading either way, and refused with a route to drive, off the dock, not
/// knowing its place, or where the port's protocol takes none up.
#[test]
fn a_transfer_is_finished_from_midway_only_docked_and_where_the_protocol_takes_it_up() {
    use crate::port_work::{MIDWAY_NOT_DOCKED, MIDWAY_NOT_TAKEN_UP};
    let on = docked("f1");
    let work = |direction: TransferDirection, route: &[&str], taken_up: bool| {
        let mut protocol = match direction {
            TransferDirection::Receive => transfer_protocol(),
            TransferDirection::Deliver => {
                probe_world::protocol::seeded_body(SEED, "Probe standard load IR").unwrap()
            }
        };
        protocol.finish_midway = taken_up;
        let protocol = PinnedProtocol::new("p-1".into(), 2, "RF".into(), false, protocol);
        let mut request = port_task(&task(1), direction, Some(protocol), &on.0);
        let mut step = equipment_from_pb(request.equipment.as_ref().unwrap()).unwrap();
        step.midway = true;
        request.equipment = Some(equipment_to_pb(&step));
        request.route = route.iter().map(|&node| node.to_owned()).collect();
        request
    };
    for direction in [TransferDirection::Receive, TransferDirection::Deliver] {
        let mut link = ready(&on);
        let place = |link: &Link, node: &str| {
            let (x, y) = link
                .layouts
                .node(Some(&bundle_ref(&on.0)), node)
                .expect("a node of the layout");
            Pose::new(x, y, 0.0)
        };
        let refused = |link: &mut Link, request: &pb::DispatchRequest| match link.offer(request) {
            Dispatch::Refuse(reason) => reason,
            other => panic!("{direction:?}: refused, got {other:?}"),
        };
        let here = work(direction, &["B"], true);

        assert_eq!(
            refused(&mut link, &here),
            MIDWAY_NOT_DOCKED,
            "no place known"
        );
        let entry = place(&link, "A");
        link.sense_pose(entry);
        assert_eq!(refused(&mut link, &here), MIDWAY_NOT_DOCKED, "at the entry");
        let way_in = work(direction, &["A", "B"], true);
        assert_eq!(refused(&mut link, &way_in), MIDWAY_NOT_DOCKED);

        let contact = place(&link, "B");
        link.sense_pose(contact);
        let round = work(direction, &["B", "A", "B"], true);
        assert_eq!(refused(&mut link, &round), MIDWAY_NOT_DOCKED);
        let deaf = work(direction, &["B"], false);
        assert_eq!(refused(&mut link, &deaf), MIDWAY_NOT_TAKEN_UP);
        for (n, aboard) in (2..).zip([Some(false), Some(true), None]) {
            link.load = aboard;
            let next = pb::DispatchRequest {
                task_id: task(n),
                ..here.clone()
            };
            let taken = take(&mut link, &next);
            assert!(
                link.completed(taken),
                "{direction:?}, the sensor reading {aboard:?}"
            );
        }
    }
}

/// While the robot may not leave the dock it stands in, every drive is refused: a rejoin, a
/// route that starts through a door and one from another node as much as a drive out.
#[test]
fn no_drive_takes_the_robot_out_of_a_dock_it_may_not_leave() {
    use crate::port_work::StaysInDock;
    let on = docked("f1");
    let mut link = curving_at(&on, Pose::new(1.4, 0.0, 0.0));
    let on_the_link = pb::DispatchRequest {
        starts_on_link: true,
        ..navigate(&task(1), "m1", &["A", "B"], &on.0)
    };
    let through = through_doors(&["B", "A"], &[door("door-1", "B", "A", "RF")], &on.0);
    for (drive, what) in [
        (rejoin_onto_b(1, &on.0), "a rejoin"),
        (through, "through a door"),
        (on_the_link, "on the link"),
    ] {
        link.sense_dock(Some(StaysInDock::PayloadBetween));
        let refused = refusal(&mut link, &drive);
        assert_eq!(refused, StaysInDock::PayloadBetween.to_string(), "{what}");
        link.sense_dock(None);
        let taken = take(&mut link, &drive);
        assert!(link.completed(taken), "{what}");
    }
}

/// Work at a port offered to a robot that stands on the link into its dock is refused for
/// where the robot stands, not for the shape of its route.
#[test]
fn work_offered_part_way_into_the_dock_is_refused_as_in_the_dock() {
    let on = docked("f1");
    let mut link = ready(&on);
    link.sense_pose(Pose::new(1.0, 0.0, 0.0));
    let work = pb::DispatchRequest {
        starts_on_link: true,
        ..pick(&task(1), Some(rf_protocol()), &on.0)
    };
    assert_eq!(refusal(&mut link, &work), crate::port_work::IN_THE_DOCK);
}

/// Part way into the dock the robot is sent out to the entry node and in again: it leaves as
/// any drive out of a dock does, kept in by whatever keeps that in, and stops at the entry node
/// for the handshake.
#[test]
fn work_given_part_way_into_the_dock_is_taken_by_the_way_out_and_in_again() {
    use crate::port_work::StaysInDock;

    let on = docked("f1");
    let mut link = ready(&on);
    link.sense_pose(Pose::new(1.0, 0.0, 0.0));
    let work = pick(&task(1), Some(rf_protocol()), &on.0);
    let drive = pb::DispatchRequest {
        equipment: work.equipment.clone(),
        ..navigate(&task(2), MISSION, &[], &on.0)
    };
    for msg in [work, drive, charge(&task(3), &on.0)] {
        let kind = msg.task_type.clone();
        let msg = pb::DispatchRequest {
            route: ["B", "A", "B"].map(str::to_owned).into(),
            starts_on_link: true,
            ..msg
        };
        link.sense_dock(Some(StaysInDock::PayloadBetween));
        let kept = StaysInDock::PayloadBetween.to_string();
        assert_eq!(refusal(&mut link, &msg), kept, "{kind}");
        link.sense_dock(None);
        let Dispatch::Take(job) = link.offer(&msg) else {
            panic!("{kind} is taken");
        };
        assert!(job.undocks, "{kind}");
        let to: Vec<(f64, f64)> = job.path.iter().map(|w| (w.x, w.y)).collect();
        assert_eq!(to, [(0.0, 0.0)], "{kind}: no farther than the entry node");
        assert!(link.completed(job.run));
    }
}
