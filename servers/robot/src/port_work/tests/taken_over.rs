//! Transfers on a robot whose operating switch leaves automatic on the way, turned by
//! a person or no longer read, and on one a fault stops in the dock. The runtime
//! refuses a path off automatic and stands on the one it drives. See ADR-085.

use std::sync::atomic::Ordering;

use probe_fleet_interface::equipment::{
    EquipmentStep, HandshakeCause, HandshakeFailure, TransferDirection, TransferPhase,
};
use probe_handshake::{Scenario, dispatch};
use probe_robot::{RobotFaultState, RobotModeState, WorkStage};
use probe_world::protocol::TakenOver;

use super::fork::rack;
use super::{
    CONTACT, CYCLE_MS, DOCK, GIVE_UP_MS, PortSpec, PortWork, SimRobot, port, seeded_bodies, step,
};

/// Longer than any step of the standard transfer may take, in ms.
const AWAY_MS: u64 = 600_000;

fn transfer_port() -> PortSpec {
    let [transfer, _, _] = seeded_bodies();
    port(transfer, true)
}

/// Whether the robot shows its error signal on the lines of `step`'s protocol.
fn shows_error(robot: &SimRobot, step: &EquipmentStep) -> bool {
    let plan = dispatch::plan_for(step).unwrap().unwrap();
    let error = plan.roles.robot_error;
    assert_ne!(error, 0, "the protocol has the robot's error signal");
    robot.pio_out.peer.is_some() && plan.to_lines(robot.pio_out.lines) & error != 0
}

/// A run with what happens to the robot on the way.
struct Run {
    result: Result<(), HandshakeFailure>,
    faulted: bool,
}

/// Runs `step` to its end, `on` told of the robot and the time after each cycle.
fn run_with(
    robot: &mut SimRobot,
    step: &EquipmentStep,
    mut on: impl FnMut(&mut SimRobot, &PortWork, u64),
) -> Run {
    let mut work = robot.begin(step, 0);
    let mut faulted = false;
    let mut now = 0;
    while now < 3 * GIVE_UP_MS {
        if let Some(result) = robot.cycle(&mut work, now, &mut faulted) {
            return Run { result, faulted };
        }
        on(robot, &work, now);
        now += CYCLE_MS;
    }
    panic!("the handshake did not end");
}

/// The switch leaves automatic for `mode` once `when` first holds, and reads automatic
/// again [`AWAY_MS`] later.
struct Away {
    mode: RobotModeState,
    since: Option<u64>,
}

impl Away {
    const fn to(mode: RobotModeState) -> Self {
        Self { mode, since: None }
    }

    fn turn(&mut self, robot: &mut SimRobot, now: u64, when: bool) {
        match self.since {
            None if when => {
                self.since = Some(now);
                robot.duty.mode = self.mode;
            }
            Some(since) if now >= since + AWAY_MS => robot.duty.mode = RobotModeState::Automatic,
            _ => {}
        }
    }

    /// Whether the switch is away as of `now`.
    fn away(&self, now: u64) -> bool {
        self.since.is_some_and(|since| now < since + AWAY_MS)
    }
}

/// A person turning the switch as the conveyor moves the payload stops the conveyor
/// and raises the robot's error signal; the run ends as failed during the transfer,
/// the robot standing in the dock.
#[test]
fn a_person_turning_the_switch_during_a_transfer_stops_the_conveyor_under_the_error_signal() {
    let spec = transfer_port();
    let step = step(&spec, TransferDirection::Receive, 0);
    for mode in [RobotModeState::Manual, RobotModeState::Maintenance] {
        let mut robot = SimRobot::new(&spec, false);
        let run = run_with(&mut robot, &step, |r, _, _| {
            if r.conveyor.is_some() {
                r.duty.mode = mode;
            }
        });

        let failure = run.result.unwrap_err();
        assert_eq!(failure.phase, TransferPhase::During, "{mode:?}");
        assert_eq!(failure.cause, Some(HandshakeCause::RobotAction), "{mode:?}");
        assert!(run.faulted, "{mode:?}: the transfer fault is raised");
        assert_eq!(robot.conveyor, None, "{mode:?}: the conveyor is stopped");
        assert!(shows_error(&robot, &step), "{mode:?}");
        assert_eq!(robot.legs.len(), 1, "{mode:?}: in, and not out");
    }
}

/// [`transfer_port`] whose protocol lets a person finish the transfer by hand.
fn waiting_port() -> PortSpec {
    let [mut transfer, _, _] = seeded_bodies();
    transfer.taken_over = TakenOver::Wait;
    port(transfer, true)
}

/// Where the protocol lets a person finish the transfer, the conveyor stops with no error
/// signal. With the payload aboard and the switch back on automatic the robot drives out
/// with it, its conveyor not run again; with the payload where it was, it is the same
/// error as elsewhere.
#[test]
fn a_person_finishes_a_transfer_by_hand_where_the_protocol_lets_them() {
    let spec = waiting_port();
    let step = step(&spec, TransferDirection::Receive, 0);
    for finishes in [true, false] {
        let mut robot = SimRobot::new(&spec, false);
        let (mut turned, mut runs) = (None, 0);
        let run = run_with(&mut robot, &step, |r, _, now| match turned {
            None if r.conveyor.is_some() => {
                turned = Some(now);
                r.duty.mode = RobotModeState::Manual;
            }
            Some(at) if now > at + CYCLE_MS && now < at + 30_000 => {
                assert_eq!(r.conveyor, None, "stopped");
                assert!(!shows_error(r, &step));
                assert!((r.pose.x - DOCK.0).abs() < 1e-9, "it stays docked");
            }
            Some(at) if now == at + 30_000 => {
                r.loaded = finishes;
                r.material.store(!finishes, Ordering::Release);
                r.duty.mode = RobotModeState::Automatic;
            }
            Some(at) if now > at + 30_000 => runs += u32::from(r.conveyor.is_some()),
            _ => {}
        });

        assert!(turned.is_some());
        assert_eq!(runs, 0, "not run again");
        if finishes {
            assert_eq!(run.result, Ok(()));
            assert!(robot.loaded && !run.faulted);
            assert_eq!(robot.pose, CONTACT, "back out");
        } else {
            let failure = run.result.unwrap_err();
            assert_eq!(failure.phase, TransferPhase::During);
            assert_eq!(failure.cause, Some(HandshakeCause::RobotAction));
            assert!(run.faulted && shows_error(&robot, &step));
        }
        assert!(robot.stage_timeouts.is_empty());
    }
}

/// At a rack that trades no signals nothing tells how long to wait, whatever a protocol
/// saved elsewhere asks: a person's hand ends the transfer there.
#[test]
fn a_rack_never_waits_for_a_person() {
    let mut spec = rack(true);
    spec.protocol.body.taken_over = TakenOver::Wait;
    let mut robot = SimRobot::new(&spec, false);
    let run = run_with(
        &mut robot,
        &step(&spec, TransferDirection::Receive, 0),
        |r, _, _| {
            if r.conveyor.is_some() {
                r.duty.mode = RobotModeState::Manual;
            }
        },
    );
    assert_eq!(run.result.unwrap_err().phase, TransferPhase::During);
}

/// The same at a rack that trades no signals: there is no error signal to raise, and
/// the robot's own alarm tells.
#[test]
fn a_person_turning_the_switch_during_a_transfer_at_a_rack_stops_the_robots_own_device() {
    let spec = rack(true);
    let mut robot = SimRobot::new(&spec, false);
    let run = run_with(
        &mut robot,
        &step(&spec, TransferDirection::Receive, 0),
        |r, _, _| {
            if r.conveyor.is_some() {
                r.duty.mode = RobotModeState::Manual;
            }
        },
    );

    assert_eq!(run.result.unwrap_err().phase, TransferPhase::During);
    assert!(robot.load_mismatch, "its alarm is raised");
    assert_eq!(robot.conveyor, None, "the conveyor is stopped");
    assert_eq!(robot.legs.len(), 1, "in, and not out");
}

/// A switch no longer read is nobody's hand on the robot: the payload goes all the
/// way, and the drive out waits for automatic.
#[test]
fn a_switch_no_longer_read_during_a_transfer_lets_it_end_and_holds_the_drive_out() {
    let spec = transfer_port();
    let mut robot = SimRobot::new(&spec, false);
    let mut away = Away::to(RobotModeState::Unknown);
    let run = run_with(
        &mut robot,
        &step(&spec, TransferDirection::Receive, 0),
        |r, _, now| {
            let moving = r.conveyor.is_some();
            away.turn(r, now, moving);
            assert!(
                !away.away(now) || r.pose.x > DOCK.0 - 1e-9,
                "it stays docked"
            );
        },
    );

    assert_eq!(run.result, Ok(()));
    assert!(!run.faulted);
    assert!(robot.loaded);
    assert_eq!(robot.pose, CONTACT, "back out");
    assert!(robot.stage_timeouts.is_empty());
}

/// Before the way in the robot waits at the entry node for automatic, sending the
/// runtime no path to refuse, and works the port once it is back.
#[test]
fn the_drive_in_waits_for_automatic_at_the_entry_node() {
    for mode in [RobotModeState::Manual, RobotModeState::Unknown] {
        for spec in [transfer_port(), rack(true)] {
            let mut robot = SimRobot::new(&spec, false);
            robot.duty.mode = mode;
            let mut away = Away::to(mode);
            let run = run_with(
                &mut robot,
                &step(&spec, TransferDirection::Receive, 0),
                |r, work, now| {
                    away.turn(r, now, true);
                    if away.away(now) {
                        assert_eq!(r.pose, CONTACT, "{mode:?}");
                        assert!(!work.on_dock(), "{mode:?}: it never set off");
                    }
                },
            );

            assert_eq!(run.result, Ok(()), "{mode:?}");
            assert!(robot.loaded, "{mode:?}");
            assert!(robot.stage_timeouts.is_empty(), "{mode:?}");
        }
    }
}

/// A switch turned while a path waits in the runtime's queue has the runtime refuse
/// it: the drive, in or out, is sent again once the robot is back on automatic.
#[test]
fn a_path_refused_for_the_switch_is_sent_again_on_automatic() {
    let spec = transfer_port();
    for mode in [RobotModeState::Manual, RobotModeState::Unknown] {
        for legs in [0, 1] {
            let told = format!("{mode:?}, {} the dock", ["into", "out of"][legs]);
            let mut robot = SimRobot::new(&spec, false);
            robot.queue_ms = 3 * CYCLE_MS;
            let mut away = Away::to(mode);
            let run = run_with(
                &mut robot,
                &step(&spec, TransferDirection::Receive, 0),
                |r, work, now| {
                    let queued = r.legs.len() == legs && !r.queue.is_empty();
                    away.turn(r, now, queued);
                    if away.away(now) && legs == 1 {
                        assert!(work.on_dock(), "{told}: it stands in the dock");
                        let stage = r.stages.last().copied().flatten();
                        assert_eq!(stage, Some(WorkStage::Undocking), "{told}: its fields");
                    }
                },
            );

            assert_eq!(run.result, Ok(()), "{told}");
            assert!(away.since.is_some(), "{told}: turned");
            assert_eq!(robot.legs.len(), 2, "{told}: each driven once");
            assert_eq!(robot.pose, CONTACT, "{told}");
            assert!(robot.stage_timeouts.is_empty(), "{told}");
        }
    }
}

/// A task the robot left while it was off automatic is no longer its own to drive: a
/// path refused for the switch is not sent again, and the run ends at the entry node
/// with its lines down.
#[test]
fn a_task_the_robot_left_off_automatic_is_not_driven_once_it_is_back() {
    let spec = transfer_port();
    let mut robot = SimRobot::new(&spec, false);
    robot.queue_ms = 3 * CYCLE_MS;
    let mut away = Away::to(RobotModeState::Manual);
    let run = run_with(
        &mut robot,
        &step(&spec, TransferDirection::Receive, 0),
        |r, _, now| {
            let queued = !r.queue.is_empty();
            away.turn(r, now, queued);
            r.left |= away.since.is_some();
        },
    );

    assert!(run.result.is_err());
    assert!(robot.ended_ms < AWAY_MS, "nothing to wait for");
    assert!(robot.legs.is_empty(), "never drove");
    assert!(!robot.loaded);
    assert_eq!(robot.pio_out.lines, 0, "its lines are down");
}

/// A run that fails while the robot waits at the entry node for automatic ends there and
/// then, its lines down: the robot never set off, and has no way back to wait for.
#[test]
fn a_failure_at_the_entry_node_off_automatic_ends_the_run_without_waiting() {
    let spec = transfer_port();
    for mode in [RobotModeState::Manual, RobotModeState::Unknown] {
        let mut robot = SimRobot::new(&spec, false);
        robot.duty.mode = mode;
        let run = run_with(
            &mut robot,
            &step(&spec, TransferDirection::Receive, 0),
            |r, _, now| {
                if now == 10_000 {
                    r.world.set_scenario("A1", Scenario::ErrorAt(0));
                }
            },
        );

        let failure = run.result.unwrap_err();
        assert_eq!(failure.cause, Some(HandshakeCause::Interlock), "{mode:?}");
        assert!(robot.ended_ms < 60_000, "{mode:?}: {} ms", robot.ended_ms);
        assert!(robot.legs.is_empty(), "{mode:?}");
        assert_eq!(robot.pio_out.lines, 0, "{mode:?}");
    }
}

/// A run that fails on the way in while the robot stands off automatic gives the way in
/// up at once, not only as the way out is sent: left in the runtime it would drive the
/// robot on into the equipment as the switch turns back.
#[test]
fn a_failure_on_the_way_in_off_automatic_takes_the_way_in_back_at_once() {
    let spec = transfer_port();
    for mode in [RobotModeState::Manual, RobotModeState::Unknown] {
        let mut robot = SimRobot::new(&spec, false);
        robot.glides = true;
        robot.path_cycles = 15;
        let mut away = Away::to(mode);
        let mut furthest: f64 = 0.0;
        let run = run_with(
            &mut robot,
            &step(&spec, TransferDirection::Receive, 0),
            |r, work, now| {
                let halfway = r.path.is_some() && r.pose.x > 0.5;
                away.turn(r, now, halfway);
                match away.since {
                    Some(at) if now == at + 1_000 => {
                        assert!(r.path.is_some(), "{mode:?}: it stands on its way in");
                        r.world.set_scenario("A1", Scenario::ErrorAt(0));
                    }
                    Some(at) if now > at + 1_200 && away.away(now) => {
                        assert!(r.path.is_none(), "{mode:?}: the way in is given up");
                        assert!(work.on_dock(), "{mode:?}: it stands part way in");
                    }
                    _ => {}
                }
                furthest = furthest.max(r.pose.x);
            },
        );

        assert_eq!(
            run.result.unwrap_err().cause,
            Some(HandshakeCause::Interlock),
            "{mode:?}"
        );
        assert!(furthest < DOCK.0 / 2.0 + 0.2, "{mode:?}: {furthest} m in");
        assert_eq!(robot.legs.len(), 2, "{mode:?}: in, and back out");
        assert_eq!(robot.pose, CONTACT, "{mode:?}");
    }
}

/// A fault that stops the robot in the dock shows the equipment the robot's error
/// signal at once, as an emergency stop does: its conveyor must not push on against
/// the robot's, which stands.
#[test]
fn a_fault_in_the_dock_raises_the_robots_error_signal_as_an_emergency_stop_does() {
    let spec = transfer_port();
    let step = step(&spec, TransferDirection::Receive, 0);
    for fault in [RobotFaultState::EmergencyStop, RobotFaultState::Fault] {
        let mut robot = SimRobot::new(&spec, false);
        let mut faulted_at = None;
        run_with(&mut robot, &step, |r, _, now| {
            if faulted_at.is_some() {
                assert!(shows_error(r, &step), "{fault:?}, {now} ms");
            } else if r.conveyor.is_some() {
                r.duty.fault = fault;
                faulted_at = Some(now);
            }
        });
        assert!(faulted_at.is_some());
    }
}

/// A fault that takes the robot as it reaches the contact node ends the docking: no
/// payload is asked for. One that takes it as it reaches the entry node on the way out
/// changes nothing, as the robot is out.
#[test]
fn a_fault_at_the_goal_ends_a_docking_and_not_a_drive_out() {
    let spec = transfer_port();
    let step = step(&spec, TransferDirection::Receive, 0);

    // The robot's state may show the fault ahead of the event that ends its path, or
    // without it.
    for loses_stops in [false, true] {
        let mut robot = SimRobot::new(&spec, false);
        robot.faults_at_x = Some(DOCK.0);
        robot.loses_stops = loses_stops;
        let run = run_with(&mut robot, &step, |r, work, _| {
            assert!(r.conveyor.is_none(), "no transfer");
            assert!(!work.docked(), "never taken for docked");
        });
        let failure = run.result.unwrap_err();
        assert_eq!(failure.cause, Some(HandshakeCause::RobotAction));
        assert_eq!(failure.phase, TransferPhase::Before);
        assert!(robot.material.load(Ordering::Acquire), "nothing moved");
    }

    let mut robot = SimRobot::new(&spec, false);
    robot.faults_at_x = Some(CONTACT.x);
    let mut work = robot.begin(&step, 0);
    let mut faulted = false;
    let mut now = 0;
    while robot.duty.fault.is_clear() {
        assert!(robot.cycle(&mut work, now, &mut faulted).is_none());
        now += CYCLE_MS;
    }
    robot.cycle(&mut work, now, &mut faulted);
    assert!(robot.loaded);
    assert!(!work.on_dock(), "it is out");
}

/// A person who moved the robot off its way in the dock and turned it back to
/// automatic: it drives neither on nor out by itself, stopped for a person where it
/// is, and the handshake fails as one the robot could not carry out.
#[test]
fn a_robot_moved_off_its_way_in_the_dock_is_stopped_for_a_person() {
    for spec in [transfer_port(), rack(true)] {
        let step = step(&spec, TransferDirection::Receive, 0);
        let mut robot = SimRobot::new(&spec, false);
        let run = run_with(&mut robot, &step, |r, work, _| {
            if work.on_dock() && r.path.is_some() {
                r.duty.awaits_route = true;
            }
        });

        let failure = run.result.unwrap_err();
        assert_eq!(failure.cause, Some(HandshakeCause::RobotAction));
        assert!(robot.moved_off_way, "PATH_DEVIATION is raised");
        assert_eq!(robot.legs.len(), 1, "in, and not out");
        assert_eq!(robot.conveyor, None, "nothing is transferred");
    }
}

/// Moved by a person from the entry node while it waited there for the equipment, the
/// robot is not sent into the dock from where it stands: the work ends with nothing
/// done, to be begun anew. Moved a little, it drives in.
#[test]
fn a_robot_moved_from_in_front_of_the_dock_is_not_sent_in() {
    for spec in [transfer_port(), rack(true)] {
        let step = step(&spec, TransferDirection::Receive, 0);
        for (moved, sent_in) in [(0.1, true), (1.0, false)] {
            let mut robot = SimRobot::new(&spec, false);
            let began = robot.pose;
            let mut work = robot.begin(&step, 0);
            robot.duty.mode = RobotModeState::Manual;
            robot.pose.y += moved;
            let mut faulted = false;
            let mut now = 0;
            let result = loop {
                if let Some(result) = robot.cycle(&mut work, now, &mut faulted) {
                    break result;
                }
                if now == 30_000 {
                    assert!(robot.legs.is_empty(), "waits off automatic");
                    robot.duty.mode = RobotModeState::Automatic;
                }
                now += CYCLE_MS;
                assert!(now < 3 * GIVE_UP_MS, "the handshake did not end");
            };
            assert_eq!(work.turned_back(), !sent_in, "{moved} m from {began:?}");
            assert_eq!(result.is_ok(), sent_in, "{moved} m: {result:?}");
            assert_eq!(robot.legs.is_empty(), !sent_in, "{moved} m");
            assert!(!robot.moved_off_way && !robot.halted_in_dock);
            assert_eq!(robot.pio_out.lines, 0, "{moved} m: its lines are down");
        }
    }
}

/// When a person turns the switch of a robot in the dock, to move it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Moved {
    /// The conveyor runs, and they finish the transfer.
    Transferring,
    /// The payload landed, the equipment yet to say so.
    Landed,
    /// The robot drives in, and the equipment fails there.
    DrivingIn,
}

/// What came of a robot left at `to`, m, and back on automatic there: how the work
/// ended, and how many paths it was sent.
fn left_at(when: Moved, to: (f64, f64)) -> (SimRobot, Result<(), HandshakeFailure>) {
    let spec = if when == Moved::Transferring {
        waiting_port()
    } else {
        transfer_port()
    };
    let mut robot = SimRobot::new(&spec, false);
    if when == Moved::DrivingIn {
        robot.glides = true;
        robot.path_cycles = 15;
    }
    let (mut turned, mut landed) = (None, 0);
    let step = step(&spec, TransferDirection::Receive, 0);
    let run = run_with(&mut robot, &step, |r, _, now| {
        landed += u32::from(r.loaded && r.conveyor.is_none());
        let turns = match when {
            Moved::Transferring => r.conveyor.is_some(),
            Moved::Landed => landed == 3,
            Moved::DrivingIn => r.path.is_some() && r.pose.x > 0.5,
        };
        match turned {
            None if turns => {
                turned = Some(now);
                r.duty.mode = RobotModeState::Manual;
            }
            Some(at) if now == at + 1_000 && when == Moved::DrivingIn => {
                r.world.set_scenario("A1", Scenario::ErrorAt(0));
            }
            Some(at) if now == at + 30_000 => {
                if when == Moved::Transferring {
                    r.loaded = true;
                    r.material.store(false, Ordering::Release);
                }
                (r.pose.x, r.pose.y) = to;
                r.duty.mode = RobotModeState::Automatic;
            }
            _ => {}
        }
    });
    assert!(turned.is_some());
    (robot, run.result)
}

/// A robot a person moved while it stood in the dock is sent nowhere from where they left
/// it: off the way out it stands there under its alarm. On the way out it drives out, and
/// with the way out behind it, it is out.
#[test]
fn a_robot_moved_in_the_dock_drives_out_only_along_the_way_out() {
    for when in [Moved::Transferring, Moved::Landed, Moved::DrivingIn] {
        for to in [(1.4, 0.15), (-2.0, 3.0), (-1.0, 0.0), (1.7, 0.0)] {
            let (robot, result) = left_at(when, to);
            let told = format!("{when:?}, left at {to:?}: {result:?}");
            assert_eq!(robot.paths.len(), 1, "{told}: only the way in");
            assert!(robot.moved_off_way, "{told}: says why it stands");
            assert!(result.is_err(), "{told}");
        }
        for (to, paths) in [((1.2, 0.03), 2), ((0.1, 0.1), 1)] {
            let (robot, result) = left_at(when, to);
            let told = format!("{when:?}, left at {to:?}: {result:?}");
            assert_eq!(robot.paths.len(), paths, "{told}");
            assert!(!robot.moved_off_way && !robot.halted_in_dock, "{told}");
            assert_eq!(result.is_ok(), when != Moved::DrivingIn, "{told}");
            assert_eq!(robot.on_dock.last(), Some(&false), "{told}");
        }
    }
}

/// The switch turned as the drive in ends, before the payload may move: a robot moved off
/// its docked pose does not transfer there. Moved back along the way it docks anew.
#[test]
fn a_robot_moved_off_its_docked_pose_does_not_transfer_there() {
    let spec = transfer_port();
    for (aside, back, docks_anew) in [(0.4, 0.0, false), (0.0, 0.3, true)] {
        let mut robot = SimRobot::new(&spec, false);
        let (mut turned, mut ran_at) = (None, None);
        let step = step(&spec, TransferDirection::Receive, 1);
        let run = run_with(&mut robot, &step, |r, _, now| {
            match turned {
                None if !r.completed.is_empty() => {
                    turned = Some(now);
                    r.duty.mode = RobotModeState::Manual;
                }
                Some(at) if now == at + 30_000 => {
                    r.pose.x -= back;
                    r.pose.y += aside;
                    r.duty.mode = RobotModeState::Automatic;
                }
                _ => {}
            }
            if r.conveyor.is_some() {
                ran_at.get_or_insert((r.pose.x, r.pose.y));
            }
        });
        assert!(turned.is_some());
        assert_eq!(ran_at, docks_anew.then_some(DOCK), "{:?}", run.result);
        assert_eq!(run.result.is_ok(), docks_anew, "{:?}", run.result);
        assert_eq!(robot.moved_off_way, !docks_anew);
    }
}

/// A drive out of the dock the runtime refuses leaves the robot there under its alarm.
#[test]
fn a_way_out_refused_says_the_robot_stands_in_the_dock() {
    let spec = transfer_port();
    let mut robot = SimRobot::new(&spec, false);
    let step = step(&spec, TransferDirection::Receive, 0);
    let run = run_with(&mut robot, &step, |r, _, _| r.refuses_aloud |= r.loaded);
    assert_eq!(run.result.unwrap_err().phase, TransferPhase::After);
    assert!(robot.halted_in_dock);
}
