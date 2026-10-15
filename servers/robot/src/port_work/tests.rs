//! Whole handshakes through [`PortWork`] on a simulated robot: the robot's PIO
//! module talks to the world's equipment, a path takes a few cycles, and the
//! conveyor moves the payload in four, crossing halfway.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use probe_device::{Connectable, DeviceDriver, PioCapability, PioPort};
use probe_device_pio_virtual::VirtualPio;
use probe_device_pio_virtual::world::{EquipmentWorld, PortSpec, WorldPio};
use probe_fleet_interface::equipment::{
    DockPose, DockTolerance, EquipmentStep, HandshakeCause, HandshakeFailure, PayloadHolder,
    TransferDirection, TransferPhase,
};
use probe_handshake::Scenario;
use probe_robot::types::{Attitude, Leg, Pose, Waypoint};
use probe_robot::{RobotRunState, WorkStage};
use probe_runtime::attachment_runtime::AttachmentCommand;
use probe_runtime::control_runtime::RuntimeMode;
use probe_runtime::control_thread::DutySample;
use probe_runtime::pio_binding::PioHeard;
use probe_runtime::teleop::AttachmentAction;
use probe_world::protocol::{PinnedProtocol, ProtocolBody};
use uuid::Uuid;

use super::{CYCLE_MS, DockingModel, Place, PortWork, Sensed, undock_goal};
use crate::layout_store::Dock;
use probe_fleet_interface::equipment::dock_refusal::{CANNOT_DRIVE_ENTRY, TRANSFER_SIDE_AWAY};

/// Longer than any standard protocol's run, retries and all.
const GIVE_UP_MS: u64 = 600_000;
const CONTACT: Pose = Pose {
    x: 0.0,
    y: 0.0,
    theta: 0.0,
};
/// The port, facing the contact node: a robot docks there heading +x.
const DOCK: DockPose = DockPose {
    x: 1.5,
    y: 0.0,
    theta: std::f64::consts::PI,
};
const TIGHT: DockTolerance = DockTolerance {
    position_m: 0.01,
    heading_rad: 0.02,
};

/// Transfer, load and bidirectional, as seeded.
fn seeded_bodies() -> [ProtocolBody; 3] {
    const SEED: &str =
        include_str!("../../../../servers/solution/migrations/0099_standard_protocols_v2.sql");
    let bodies: Vec<ProtocolBody> = SEED
        .split("$j$")
        .skip(1)
        .step_by(2)
        .map(|json| serde_json::from_str(json).unwrap())
        .collect();
    bodies.try_into().unwrap()
}

fn port(body: ProtocolBody, material: bool) -> PortSpec {
    PortSpec {
        id: "A1".into(),
        protocol: PinnedProtocol::new("p-1".into(), 2, "RF".into(), false, body),
        comm_id: Some("STK02A".into()),
        material,
    }
}

fn step(spec: &PortSpec, direction: TransferDirection, retries: u8) -> EquipmentStep {
    EquipmentStep {
        equipment_id: "stocker-1".into(),
        port: spec.id.clone(),
        contact_node: "N1".into(),
        level: None,
        dock_pose: Some(DOCK),
        contact_offset: None,
        dock_tolerance: Some(TIGHT),
        direction: Some(direction),
        protocol: Some(spec.protocol.clone()),
        comm_id: spec.comm_id.clone(),
        retries,
        height_mm: None,
    }
}

/// A robot around [`PortWork`], with knobs for the ways its own parts fail.
#[allow(
    clippy::struct_excessive_bools,
    reason = "each knob is an independent way a part fails"
)]
struct SimRobot {
    pio: VirtualPio<WorldPio>,
    reads: u64,
    pose: Pose,
    duty: DutySample,
    loaded: bool,
    /// The port's material.
    material: Arc<AtomicBool>,
    world: Arc<EquipmentWorld>,
    /// The path in progress: its id, goal and cycles left.
    path: Option<(Uuid, Pose, u32)>,
    completed: Vec<Uuid>,
    /// The conveyor's run: forward or not, and cycles left.
    conveyor: Option<(bool, u32)>,
    mode: RuntimeMode,
    /// Lands this far off the docking pose along x.
    dock_off_m: f64,
    /// The runtime never takes a path up.
    refuses_paths: bool,
    /// The runtime refuses every path and says so.
    refuses_aloud: bool,
    dropped: Vec<Uuid>,
    /// When the handshake ended, ms.
    ended_ms: u64,
    /// The runtime drops completion events.
    loses_completions: bool,
    /// Every path ends short of its goal, where it began, with no completion.
    stops_short: bool,
    /// The conveyor stops without the payload moving.
    conveyor_stalls: bool,
    /// The equipment falls silent once the conveyor starts.
    silent_while_moving: bool,
    /// The leg of every path the robot was told to drive, in order.
    legs: Vec<Leg>,
    /// Every path the robot was told to drive, in order.
    paths: Vec<Vec<Waypoint>>,
    /// Where the layout places the contact node, when it does.
    contact: Option<(f64, f64)>,
    /// Where it docks from, when the layout draws the dock.
    place: Option<Place>,
    /// Every change of the stage of work, in order.
    stages: Vec<Option<WorkStage>>,
    /// The charge contactor reads closed: it follows the request a cycle later.
    charge_closed: bool,
    /// The work holds the robot at a charger.
    held: bool,
    /// An alarm on which the robot ends a charge itself.
    stops_charge: Option<probe_robot::AlarmCode>,
    /// Every change of [`PortWork::on_dock`], from its first value.
    on_dock: Vec<bool>,
    /// [`PortWork::on_dock`] as each path was ordered.
    on_dock_at_paths: Vec<bool>,
    /// The robot model the work starts with.
    model: DockingModel,
    /// The robot's lift, when it has one in place of the conveyor.
    lift: Option<SimLift>,
    /// Paths take this many cycles.
    path_cycles: u32,
    /// The robot moves along a path a step a cycle rather than landing at its end.
    glides: bool,
    /// Where the path in progress began.
    path_from: Pose,
    /// The work holds the robot on its path, as of the last cycle.
    work_held: bool,
    /// Where the robot stood on each cycle the work held it on its path.
    held_at: Vec<Pose>,
    /// Every lift height the robot was told to go to, in order.
    lift_orders: Vec<i32>,
    /// The work reported the lift short of its height.
    lift_short: bool,
    /// The cycle the handshake ended on stopped the path in progress.
    cancelled_at_end: bool,
}

/// A lift moving a fixed step a cycle toward its target, in mm.
#[derive(Debug, Clone, Copy)]
struct SimLift {
    mm: i32,
    target: i32,
    rate_mm: i32,
    /// The lift stops here on its way, whatever its target.
    stalls_at: Option<i32>,
    /// The move under way is the transfer: the payload moves once it ends.
    transfer: bool,
}

impl SimRobot {
    fn new(spec: &PortSpec, loaded: bool) -> Self {
        let world = Arc::new(EquipmentWorld::new([spec.clone()]).unwrap());
        Self::in_world(world, spec, loaded)
    }

    /// A robot working at `spec` in a world other robots share.
    fn in_world(world: Arc<EquipmentWorld>, spec: &PortSpec, loaded: bool) -> Self {
        let mut pio = VirtualPio::new(
            "pio",
            PioCapability::IR | PioCapability::RF,
            2,
            world.robot(),
        );
        pio.connect(Duration::ZERO).unwrap();
        Self {
            pio,
            reads: 0,
            pose: CONTACT,
            duty: DutySample {
                run: RobotRunState::Idle,
                ..DutySample::START
            },
            loaded,
            material: world.material(&spec.id).unwrap(),
            world,
            path: None,
            completed: Vec::new(),
            conveyor: None,
            mode: RuntimeMode::Idle,
            dock_off_m: 0.0,
            legs: Vec::new(),
            paths: Vec::new(),
            contact: None,
            place: None,
            stages: Vec::new(),
            refuses_paths: false,
            refuses_aloud: false,
            dropped: Vec::new(),
            ended_ms: 0,
            loses_completions: false,
            stops_short: false,
            conveyor_stalls: false,
            silent_while_moving: false,
            charge_closed: false,
            held: false,
            stops_charge: None,
            on_dock: Vec::new(),
            on_dock_at_paths: Vec::new(),
            model: DockingModel::default(),
            lift: None,
            path_cycles: 3,
            glides: false,
            path_from: CONTACT,
            work_held: false,
            held_at: Vec::new(),
            lift_orders: Vec::new(),
            lift_short: false,
            cancelled_at_end: false,
        }
    }

    /// Runs `step` to its end; returns the result and whether the transfer fault was
    /// raised.
    fn run(&mut self, step: &EquipmentStep) -> (Result<(), HandshakeFailure>, bool) {
        let mut now = 0;
        let mut work = self.begin(step, now);
        let mut faulted = false;
        while now < GIVE_UP_MS {
            if let Some(result) = self.cycle(&mut work, now, &mut faulted) {
                return (result, faulted);
            }
            now += CYCLE_MS;
        }
        panic!("the handshake did not end in {GIVE_UP_MS} ms");
    }

    fn begin(&self, step: &EquipmentStep, now: u64) -> PortWork {
        PortWork::start(
            step,
            self.pose,
            &self.place.clone().unwrap_or(Place::Legacy(self.contact)),
            &self.model,
            now,
        )
        .unwrap()
        .unwrap()
    }

    /// One cycle at `now`; the handshake's result once it ends.
    fn cycle(
        &mut self,
        work: &mut PortWork,
        now: u64,
        faulted: &mut bool,
    ) -> Option<Result<(), HandshakeFailure>> {
        {
            self.pio.write().unwrap();
            self.pio.read().unwrap();
            self.reads += 1;
            let sensed = Sensed {
                now_ms: now,
                pio: PioHeard {
                    sample: self.pio.latest_sample(),
                    reads: self.reads,
                    refused: false,
                },
                own_load: Some(self.loaded),
                pose: self.pose,
                duty: self.duty,
                completed: &self.completed,
                dropped: &self.dropped,
                transfer_device: Some(self.mode),
                lift_mm: self.lift.map(|lift| lift.mm),
                charge_contactor: Some(self.charge_closed),
                stops_charge: self.stops_charge,
            };
            let commands = work.cycle(&sensed);
            if self.on_dock.last() != Some(&work.on_dock()) {
                self.on_dock.push(work.on_dock());
            }
            if commands.navigate.is_some() {
                self.on_dock_at_paths.push(work.on_dock());
            }
            self.completed.clear();
            self.dropped.clear();
            *faulted |= commands.transfer_fault;
            self.lift_short |= commands.lift_short;
            self.charge_closed = commands.charger.close;
            self.held = commands.charger.hold;
            self.work_held = commands.fork.hold;
            if let Some(mm) = commands.fork.lift {
                self.lift_to(mm, false);
            }
            if let Some(result) = commands.finished {
                self.ended_ms = now;
                self.cancelled_at_end = commands.cancel_navigation;
                return Some(result);
            }
            self.pio.select_peer(commands.pio.peer).unwrap();
            self.pio.set_outputs(commands.pio.lines);
            if let Some((id, _)) = &commands.navigate
                && self.refuses_aloud
            {
                self.dropped.push(*id);
            } else if let Some((id, waypoints)) = commands.navigate
                && !self.refuses_paths
            {
                let goal = waypoints.last().unwrap();
                self.legs.push(goal.leg);
                self.paths.push(waypoints.clone());
                let goal = Pose {
                    x: goal.x,
                    y: goal.y,
                    theta: goal.theta.unwrap(),
                };
                self.path = Some((id, goal, self.path_cycles));
                self.path_from = self.pose;
                self.duty.task = Some(id);
                self.duty.run = RobotRunState::Navigating;
            }
            if self.stages.last() != Some(&commands.stage) {
                self.stages.push(commands.stage);
            }
            if commands.cancel_navigation {
                self.path = None;
                self.duty.task = None;
                self.duty.run = RobotRunState::Idle;
            }
            match commands.transfer {
                Some(AttachmentCommand::Action(AttachmentAction::ConveyorForward)) => {
                    self.conveyor = Some((true, 4));
                }
                Some(AttachmentCommand::Action(AttachmentAction::ConveyorReverse)) => {
                    self.conveyor = Some((false, 4));
                }
                Some(AttachmentCommand::Action(AttachmentAction::LiftTo { height_mm })) => {
                    self.lift_to(height_mm, true);
                }
                Some(AttachmentCommand::Cancel) => {
                    self.conveyor = None;
                    if let Some(lift) = &mut self.lift {
                        lift.target = lift.mm;
                    }
                }
                Some(other) => panic!("unexpected transfer command {other:?}"),
                None => {}
            }
            self.advance();
        }
        None
    }

    /// Sends the lift to `mm`, for the transfer or not.
    fn lift_to(&mut self, mm: i32, transfer: bool) {
        self.lift_orders.push(mm);
        let lift = self.lift.as_mut().expect("a robot with a lift");
        lift.target = mm;
        lift.transfer = transfer;
    }

    fn advance(&mut self) {
        if self.work_held && self.path.is_some() {
            self.held_at.push(self.pose);
        } else if let Some((id, goal, left)) = self.path {
            if left == 0 && self.stops_short {
                self.path = None;
                self.duty.task = None;
                self.duty.run = RobotRunState::Idle;
            } else if left == 0 {
                self.pose = goal;
                if (goal.x - DOCK.x).abs() < 1e-9 {
                    self.pose.x += self.dock_off_m;
                }
                self.path = None;
                self.duty.task = None;
                self.duty.run = RobotRunState::Idle;
                if !self.loses_completions {
                    self.completed.push(id);
                }
            } else {
                self.path = Some((id, goal, left - 1));
                if self.glides {
                    let done = f64::from(self.path_cycles - left + 1) / f64::from(self.path_cycles);
                    self.pose = Pose {
                        x: self.path_from.x + (goal.x - self.path_from.x) * done,
                        y: self.path_from.y + (goal.y - self.path_from.y) * done,
                        theta: goal.theta,
                    };
                }
            }
        }
        self.mode = if let Some(lift) = &mut self.lift {
            lift.advance(&mut self.loaded, &self.material)
        } else if self.conveyor.is_some() {
            RuntimeMode::Active
        } else {
            RuntimeMode::Idle
        };
        if let Some((forward, left)) = self.conveyor {
            if self.silent_while_moving {
                self.world.set_scenario("A1", Scenario::Silent);
            }
            if left == 2 && !self.conveyor_stalls && self.loaded != forward {
                self.loaded = forward;
                self.material.store(!forward, Ordering::Release);
            }
            self.conveyor = left.checked_sub(1).map(|left| (forward, left));
        }
    }
}

#[test]
fn a_pick_docks_takes_the_payload_and_comes_back_to_the_contact_node() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);

    let (result, faulted) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert_eq!(result, Ok(()));
    assert!(!faulted);
    assert!(robot.loaded);
    assert!(!robot.material.load(Ordering::Acquire));
    assert_eq!(robot.pose, CONTACT);
}

#[test]
fn the_robot_is_on_the_dock_from_ordering_the_drive_in_until_the_drive_out_is_done() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);

    let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert_eq!(result, Ok(()));
    assert_eq!(robot.on_dock, [false, true, false]);
    // Set before the drive in is handed on, so the marker is written before the robot
    // moves; still set as the drive out starts.
    assert_eq!(robot.on_dock_at_paths, [true, true]);
}

#[test]
fn a_robot_halted_on_the_dock_stays_on_it() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.silent_while_moving = true;

    let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert!(result.is_err());
    assert_eq!(robot.on_dock, [false, true]);
}

#[test]
fn a_drop_at_a_bidirectional_port_hands_the_payload_over() {
    let [_, _, both] = seeded_bodies();
    let spec = port(both, false);
    let mut robot = SimRobot::new(&spec, true);

    let (result, _) = robot.run(&step(&spec, TransferDirection::Deliver, 0));

    assert_eq!(result, Ok(()));
    assert!(!robot.loaded);
    assert!(robot.material.load(Ordering::Acquire));
}

#[test]
fn equipment_raising_its_error_at_stage_four_fails_before_the_transfer_with_the_payload_on_it() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.world.set_scenario("A1", Scenario::ErrorAt(4));

    let (result, faulted) = robot.run(&step(&spec, TransferDirection::Receive, 2));

    let failure = result.unwrap_err();
    assert_eq!(
        (
            failure.phase,
            failure.stage,
            failure.cause,
            failure.payload,
            failure.retries_used
        ),
        (
            TransferPhase::Before,
            4,
            Some(HandshakeCause::Interlock),
            PayloadHolder::Equipment,
            0
        )
    );
    assert!(!faulted);
    assert!(robot.material.load(Ordering::Acquire));
}

#[test]
fn a_docking_outside_the_tolerance_backs_out_and_fails_on_the_pose() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.dock_off_m = 0.05;

    let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    let failure = result.unwrap_err();
    assert_eq!(failure.cause, Some(HandshakeCause::PoseTolerance));
    assert_eq!(failure.phase, TransferPhase::Before);
    assert_eq!(robot.pose, CONTACT, "backed out to the contact node");
}

#[test]
fn a_path_the_runtime_never_takes_up_fails_as_the_robots_own_action() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.refuses_paths = true;

    let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert_eq!(result.unwrap_err().cause, Some(HandshakeCause::RobotAction));
}

#[test]
fn a_path_the_runtime_refuses_fails_at_once_not_after_the_take_up_wait() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.refuses_aloud = true;

    let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert_eq!(result.unwrap_err().cause, Some(HandshakeCause::RobotAction));
    assert!(
        robot.ended_ms < super::DRIVE_TAKE_UP_MS,
        "ended at {} ms",
        robot.ended_ms
    );
}

#[test]
fn a_missed_completion_still_counts_once_the_robot_rests_at_the_goal() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.loses_completions = true;

    let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert_eq!(result, Ok(()));
    assert!(robot.loaded);
}

#[test]
fn without_a_tolerance_a_path_dropped_short_of_the_dock_fails_and_nothing_is_transferred() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut dispatch = step(&spec, TransferDirection::Receive, 0);
    dispatch.dock_tolerance = None;
    let mut robot = SimRobot::new(&spec, false);
    robot.stops_short = true;

    let (result, _) = robot.run(&dispatch);

    assert_eq!(result.unwrap_err().cause, Some(HandshakeCause::RobotAction));
    assert!(!robot.loaded);
    assert!(robot.material.load(Ordering::Acquire));
}

#[test]
fn without_a_tolerance_a_dropped_dock_path_is_no_completion_wherever_the_robot_rests() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut dispatch = step(&spec, TransferDirection::Receive, 0);
    dispatch.dock_tolerance = None;
    let mut work = PortWork::start(
        &dispatch,
        CONTACT,
        &Place::Legacy(None),
        &DockingModel::default(),
        0,
    )
    .unwrap()
    .unwrap();
    work.drive = Some(super::Drive {
        order: 1,
        to: probe_handshake::DriveTo::Dock,
        path: Uuid::new_v4(),
        since: 0,
        taken_up: true,
        progress: probe_handshake::Progress::Running,
    });
    for pose in [CONTACT, work.way.dock] {
        work.drive.as_mut().unwrap().progress = probe_handshake::Progress::Running;
        work.watch_drive(&Sensed {
            now_ms: CYCLE_MS,
            pio: PioHeard::default(),
            own_load: Some(false),
            pose,
            duty: DutySample {
                run: RobotRunState::Idle,
                task: None,
                ..DutySample::START
            },
            completed: &[],
            dropped: &[],
            transfer_device: Some(RuntimeMode::Idle),
            lift_mm: None,
            charge_contactor: None,
            stops_charge: None,
        });
        assert_eq!(
            work.drive.unwrap().progress,
            probe_handshake::Progress::Failed(probe_handshake::ActionFailure::Blocked),
            "resting at {pose:?}"
        );
    }
}

#[test]
fn without_a_tolerance_a_completed_docking_is_not_judged() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut dispatch = step(&spec, TransferDirection::Receive, 0);
    dispatch.dock_tolerance = None;
    let mut robot = SimRobot::new(&spec, false);
    robot.dock_off_m = 0.05;

    let (result, _) = robot.run(&dispatch);

    assert_eq!(result, Ok(()));
    assert!(robot.loaded);
}

#[test]
fn a_conveyor_that_stops_short_of_its_goal_fails_the_transfer_as_the_robots_own_action() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.conveyor_stalls = true;

    let (result, faulted) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert_eq!(result.unwrap_err().cause, Some(HandshakeCause::RobotAction));
    assert!(!faulted);
    assert!(robot.material.load(Ordering::Acquire), "nothing moved");
}

#[test]
fn equipment_falling_silent_while_the_payload_moves_raises_the_transfer_fault() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.silent_while_moving = true;

    let (result, faulted) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert_eq!(result.unwrap_err().phase, TransferPhase::During);
    assert!(faulted);
}

#[test]
fn the_robot_docks_on_a_fixed_heading_and_backs_out_on_it_without_turning() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);

    let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert_eq!(result, Ok(()));
    let held = Attitude::Fixed { heading: 0.0 };
    assert_eq!(
        robot.legs,
        [
            Leg {
                attitude: held,
                turn_at_start: true,
                precise: true,
            },
            Leg {
                attitude: held,
                turn_at_start: false,
                precise: true,
            },
        ]
    );
}

/// A drive to a node ends near it, not on it: a robot that stopped off the
/// contact node, turned away and to the side of the docking axis, drives to the
/// node first, turns onto the axis there and docks straight in, and backs out to
/// the node. See ADR-089.
#[test]
fn a_robot_stopped_off_the_contact_node_drives_to_it_before_docking() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.pose = Pose {
        x: 0.05,
        y: 0.3,
        theta: 2.25,
    };
    robot.contact = Some((CONTACT.x, CONTACT.y));

    let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert_eq!(result, Ok(()));
    let into = &robot.paths[0];
    assert_eq!(into.len(), 2, "{into:?}");
    assert_eq!((into[0].x, into[0].y), (CONTACT.x, CONTACT.y));
    assert_eq!(
        into[0].leg,
        Leg {
            attitude: Attitude::Tangent { offset: 0.0 },
            turn_at_start: true,
            precise: true,
        }
    );
    assert_eq!(into[1].leg.attitude, Attitude::Fixed { heading: 0.0 });
    assert!(into[1].leg.turn_at_start, "turns onto the axis at the node");
    let out = robot.paths.last().unwrap();
    assert_eq!(out.len(), 1);
    assert!(out[0].x.abs() < 1e-9 && out[0].y.abs() < 1e-9, "{out:?}");
}

#[test]
fn a_robot_backs_out_along_the_docking_axis_or_the_side_it_came_in_from() {
    let dock = Pose {
        x: 2.0,
        y: 1.0,
        theta: std::f64::consts::FRAC_PI_2,
    };
    let near = |a: Pose, b: Pose| {
        (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9 && (a.theta - b.theta).abs() < 1e-9
    };
    // Came in from behind, 3 cm beside the axis: backs out on the axis.
    let behind = Pose {
        x: 2.03,
        y: 0.0,
        theta: 0.0,
    };
    assert!(near(
        undock_goal(dock, behind),
        Pose {
            x: 2.0,
            y: 0.0,
            theta: dock.theta,
        }
    ));
    // Came in sideways: backs out to where it began.
    let beside = Pose {
        x: 1.0,
        y: 1.02,
        theta: dock.theta,
    };
    assert!(near(
        undock_goal(dock, beside),
        Pose {
            x: 1.0,
            y: 1.02,
            theta: dock.theta,
        }
    ));
}

#[test]
fn a_robot_with_two_sides_docks_with_the_one_that_needs_the_least_turn() {
    use probe_robot::types::TransferSide;
    use std::f64::consts::{FRAC_PI_2, PI};

    let model = DockingModel {
        sides: vec![
            TransferSide {
                angle_rad: FRAC_PI_2,
                reach_m: 0.3,
            },
            TransferSide {
                angle_rad: -FRAC_PI_2,
                reach_m: 0.3,
            },
        ],
        ..DockingModel::default()
    };
    let port = Pose {
        x: 5.0,
        y: 2.0,
        theta: PI,
    };
    let at = |theta| Pose {
        x: 4.7,
        y: 0.0,
        theta,
    };

    // Heading about −y: the left side goes against the port.
    let left = model.docking_pose(port, at(-FRAC_PI_2 + 0.1)).unwrap();
    assert!((left.theta + FRAC_PI_2).abs() < 1e-9, "{left:?}");
    // Heading about +y: the right side does.
    let right = model.docking_pose(port, at(FRAC_PI_2 - 0.1)).unwrap();
    assert!((right.theta - FRAC_PI_2).abs() < 1e-9, "{right:?}");
    assert!((right.x - 4.7).abs() < 1e-9 && (right.y - 2.0).abs() < 1e-9);
}

#[test]
fn a_robot_docks_only_through_a_side_its_kinematics_drives_straight_into() {
    use probe_robot::types::{KinematicsModel, TransferSide};
    use std::f64::consts::{FRAC_PI_2, PI};

    let left = TransferSide {
        angle_rad: FRAC_PI_2,
        reach_m: 0.3,
    };
    let port = Pose {
        x: 5.0,
        y: 0.0,
        theta: PI,
    };
    // In front of the port, facing it.
    let at = Pose {
        x: 3.0,
        y: 0.0,
        theta: -FRAC_PI_2,
    };
    let sideways = DockingModel {
        sides: vec![left],
        ..DockingModel::default()
    };
    assert_eq!(
        sideways.docking_pose(port, at),
        None,
        "a differential robot"
    );
    assert!(!sideways.can_dock(port, (at.x, at.y)));
    let omni = DockingModel {
        kinematics: KinematicsModel::Mecanum,
        ..sideways.clone()
    };
    assert!(omni.can_dock(port, (at.x, at.y)), "slides sideways in");

    // The left side needs the least turn from this heading, but only the front
    // can be driven into.
    let both = DockingModel {
        sides: vec![left, TransferSide::FRONT],
        ..DockingModel::default()
    };
    let dock = both.docking_pose(port, at).unwrap();
    assert!(
        dock.theta.abs() < 1e-9 && (dock.x - 5.0).abs() < 1e-9,
        "{dock:?}"
    );
}

#[test]
fn a_port_the_robot_cannot_drive_into_from_where_it_stands_is_refused() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut beside = step(&spec, TransferDirection::Receive, 0);
    beside.dock_pose.as_mut().unwrap().theta = std::f64::consts::FRAC_PI_2;
    let at = Pose {
        x: 0.0,
        y: 0.0,
        theta: 0.0,
    };
    assert_eq!(
        PortWork::start(
            &beside,
            at,
            &Place::Legacy(None),
            &DockingModel::default(),
            0
        )
        .err(),
        Some(super::CANNOT_DOCK.to_owned())
    );
    let ahead = step(&spec, TransferDirection::Receive, 0);
    assert!(matches!(
        PortWork::start(
            &ahead,
            at,
            &Place::Legacy(None),
            &DockingModel::default(),
            0
        ),
        Ok(Some(_))
    ));
}

/// A robot that stopped a millimetre beside where it docks, as a drive ends,
/// docks: so short a leg has no direction to judge it by.
#[test]
fn a_robot_stopped_just_beside_its_docking_pose_docks() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let work = step(&spec, TransferDirection::Receive, 0);
    let model = DockingModel::default();
    let origin = Pose {
        x: 0.0,
        y: 0.0,
        theta: 0.0,
    };
    let dock = model
        .docking_pose(super::port_pose(&work).unwrap(), origin)
        .expect("docks from the origin");
    let beside = Pose {
        y: dock.y + 0.001,
        ..dock
    };
    assert!(matches!(
        PortWork::start(&work, beside, &Place::Legacy(None), &model, 0),
        Ok(Some(_))
    ));
}

#[test]
fn the_handshake_reports_each_stage_of_work_in_turn() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);

    let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert_eq!(result, Ok(()));
    // Docked from the end of the drive in to the start of the drive out, with no gap
    // between the steps that move the payload. `run` clears the stage once the work
    // ends.
    assert_eq!(
        robot.stages,
        [
            None,
            Some(WorkStage::Docking),
            Some(WorkStage::Transfer),
            Some(WorkStage::Undocking),
        ]
    );
}

#[test]
fn a_port_another_robot_is_working_answers_nothing_and_the_second_robot_moves_nothing() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let world = Arc::new(EquipmentWorld::new([spec.clone()]).unwrap());
    let mut first = SimRobot::in_world(Arc::clone(&world), &spec, false);
    let mut second = SimRobot::in_world(Arc::clone(&world), &spec, false);
    let step = step(&spec, TransferDirection::Receive, 0);

    // The second robot starts while the first holds the port.
    let late = 100;
    let mut first_work = first.begin(&step, 0);
    let mut second_work = None;
    let (mut first_faulted, mut second_faulted) = (false, false);
    let (mut first_result, mut second_result) = (None, None);
    let mut now = 0;
    while now < GIVE_UP_MS && (first_result.is_none() || second_result.is_none()) {
        if first_result.is_none() {
            first_result = first.cycle(&mut first_work, now, &mut first_faulted);
        }
        if now >= late && second_result.is_none() {
            let work = second_work.get_or_insert_with(|| second.begin(&step, now));
            second_result = second.cycle(work, now, &mut second_faulted);
        }
        now += CYCLE_MS;
    }

    assert_eq!(first_result, Some(Ok(())), "the first robot is undisturbed");
    assert!(first.ended_ms > late, "the two overlapped");
    assert!(first.loaded);
    let refused = second_result
        .expect("the second handshake ends")
        .unwrap_err();
    // It heard no signal: the port answered only the first robot, then had no payload
    // to hand over.
    assert_eq!(refused.cause, Some(HandshakeCause::NoSignal), "{refused:?}");
    assert!(second.legs.is_empty(), "it never drove in");
    assert!(!second.loaded);
    assert!(!first_faulted && !second_faulted);
    assert!(!first.material.load(Ordering::Acquire), "taken once");
}

mod charge;
mod fork;

impl SimLift {
    /// One cycle of the lift; returns its mode. A transfer move that ends moves the
    /// payload: onto the robot when it went up, off it when it went down.
    fn advance(&mut self, loaded: &mut bool, material: &AtomicBool) -> RuntimeMode {
        let goal = self.stalls_at.map_or(self.target, |stall| {
            if (self.mm..=self.target).contains(&stall) || (self.target..=self.mm).contains(&stall)
            {
                stall
            } else {
                self.target
            }
        });
        let before = self.mm;
        self.mm += (goal - self.mm).clamp(-self.rate_mm, self.rate_mm);
        if self.transfer && self.mm == self.target {
            self.transfer = false;
            if self.mm != before {
                *loaded = self.mm > before;
            }
            material.store(!*loaded, Ordering::Release);
        }
        if self.mm != goal {
            RuntimeMode::Active
        } else if self.mm > 0 {
            RuntimeMode::Holding
        } else {
            RuntimeMode::Idle
        }
    }
}

/// A dock the layout draws: the entry node at the origin and the contact node
/// where the port's dock lies, driven in forward and backed out.
fn drawn_dock() -> Dock {
    Dock {
        entry: (CONTACT.x, CONTACT.y),
        into: Waypoint::new(DOCK.x, 0.0).with_leg(drawn(0.0, true)),
        out: Waypoint::new(CONTACT.x, CONTACT.y).with_leg(drawn(std::f64::consts::PI, false)),
    }
}

fn drawn(offset: f64, turn_at_start: bool) -> Leg {
    Leg {
        attitude: Attitude::Tangent { offset },
        turn_at_start,
        precise: true,
    }
}

#[test]
fn through_a_drawn_dock_the_robot_drives_its_links_in_and_out() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.place = Some(Place::Dock(drawn_dock()));

    let (result, faulted) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert_eq!(result, Ok(()));
    assert!(!faulted);
    assert!(robot.loaded);
    let dock = drawn_dock();
    assert_eq!(
        robot.paths,
        [
            vec![Waypoint {
                theta: Some(0.0),
                ..dock.into
            }],
            vec![Waypoint {
                theta: Some(0.0),
                ..dock.out
            }],
        ],
        "the links' legs, no docking pose worked out"
    );
    assert_eq!(robot.pose, CONTACT, "back on the entry node");
}

#[test]
fn a_failure_in_a_drawn_dock_backs_out_by_its_link_to_the_entry_node() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.place = Some(Place::Dock(drawn_dock()));
    robot.dock_off_m = 0.05;

    let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    let failure = result.unwrap_err();
    assert_eq!(failure.cause, Some(HandshakeCause::PoseTolerance));
    assert_eq!(robot.legs.last(), Some(&drawn_dock().out.leg));
    assert_eq!(robot.pose, CONTACT, "backed out to the entry node");
}

/// A drive to a node ends near it: a robot that stopped off the entry node steps
/// onto it before the link in, so it enters on the link's line.
#[test]
fn a_robot_stopped_off_the_entry_node_steps_onto_it_before_the_way_in() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = SimRobot::new(&spec, false);
    robot.place = Some(Place::Dock(drawn_dock()));
    robot.pose = Pose {
        x: -0.1,
        y: 0.05,
        theta: 1.0,
    };

    let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 0));

    assert_eq!(result, Ok(()));
    let onto = &robot.paths[0][0];
    assert_eq!((onto.x, onto.y), (CONTACT.x, CONTACT.y));
    assert!(onto.leg.precise);
    assert!((robot.paths[0][1].x - DOCK.x).abs() < 1e-12);
}

#[test]
fn a_drawn_dock_is_judged_by_its_links_and_the_robots_sides() {
    use std::f64::consts::{FRAC_PI_2, PI};
    let front = DockingModel::default();
    assert_eq!(front.judge(&drawn_dock()), Ok(0.0));

    let backed_in = Dock {
        into: Waypoint::new(DOCK.x, 0.0).with_leg(drawn(PI, true)),
        out: Waypoint::new(0.0, 0.0).with_leg(drawn(0.0, false)),
        ..drawn_dock()
    };
    assert_eq!(
        front.judge(&backed_in),
        Err(TRANSFER_SIDE_AWAY),
        "the device at the front would face out of the dock"
    );
    let rear = DockingModel {
        sides: vec![probe_robot::types::TransferSide {
            angle_rad: PI,
            reach_m: 0.0,
        }],
        ..DockingModel::default()
    };
    assert!(
        rear.judge(&backed_in)
            .is_ok_and(|heading| probe_math::angle::delta_theta(heading, PI).abs() < 1e-9)
    );

    let out_forward = Dock {
        out: Waypoint::new(0.0, 0.0).with_leg(drawn(0.0, false)),
        ..drawn_dock()
    };
    assert_eq!(
        front.judge(&out_forward),
        Err(CANNOT_DRIVE_ENTRY),
        "it would have to turn in the dock"
    );
    let sideways = Dock {
        into: Waypoint::new(DOCK.x, 0.0).with_leg(drawn(FRAC_PI_2, true)),
        ..drawn_dock()
    };
    assert_eq!(front.judge(&sideways), Err(CANNOT_DRIVE_ENTRY));

    let free_in = Dock {
        into: Waypoint::new(DOCK.x, 0.0),
        ..drawn_dock()
    };
    assert_eq!(
        front.judge(&free_in),
        Ok(0.0),
        "a way in without a rule is forward"
    );
}
