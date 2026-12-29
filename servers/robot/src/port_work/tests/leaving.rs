//! What a robot looks at before it drives out of the dock: the payload and the lift as people
//! who had the robot left them, and the height its fork stands at in the port.

use std::sync::atomic::Ordering;

use probe_device::{PioLink, PioSample};
use probe_fleet_interface::equipment::{HandshakeCause, HandshakeFailure, TransferDirection};
use probe_fleet_interface::types::LoadAboard;
use probe_handshake::Scenario;
use probe_robot::RobotModeState::{Automatic, Manual};
use probe_runtime::control_runtime::RuntimeMode;
use probe_runtime::pio_binding::PioHeard;

use crate::port_work::{AboutToLeave, StaysInDock};

use super::again::{docked_at, rack};
use super::fork::{FORK, OVER, UNDER, fork_step, forked};
use super::{
    CONTACT, CYCLE_MS, DOCK, GIVE_UP_MS, PortSpec, PortWork, SimRobot, port, seeded_bodies, step,
};

/// How long people have the robot, in ms.
const TAKEN_MS: u64 = 3_000;

/// Runs `work` until `when`, has people take the robot over and leave it as `leave` does,
/// standing where it stood, and runs it on to its end. Returns the end, `None` for a run
/// still under way a minute on.
fn taken_over(
    robot: &mut SimRobot,
    work: &mut PortWork,
    when: impl Fn(&SimRobot, &PortWork) -> bool,
    leave: impl FnOnce(&mut SimRobot),
) -> Option<Result<(), HandshakeFailure>> {
    let (mut now, mut faulted) = (0, false);
    let mut docked = robot.pose;
    while !when(robot, work) {
        assert!(now < GIVE_UP_MS);
        if work.docked() {
            docked = robot.pose;
        }
        let ended = robot.cycle(work, now, &mut faulted);
        assert!(ended.is_none(), "{ended:?}");
        now += CYCLE_MS;
    }
    // People have it stand where it docked, if it had only just been told to go.
    let stood = if (robot.pose.x - DOCK.0).abs() < 0.1 {
        docked
    } else {
        robot.pose
    };
    robot.duty.mode = Manual;
    leave(robot);
    let until = now + TAKEN_MS;
    while now < until {
        robot.pose = stood;
        if let Some(ended) = robot.cycle(work, now, &mut faulted) {
            return Some(ended);
        }
        now += CYCLE_MS;
    }
    robot.pose = stood;
    robot.duty.mode = Automatic;
    let until = now + 60_000;
    while now < until {
        if let Some(ended) = robot.cycle(work, now, &mut faulted) {
            return Some(ended);
        }
        now += CYCLE_MS;
    }
    None
}

/// People take the robot over between its transfer and its drive out, while the equipment has
/// yet to let it go. A payload they left half way keeps it in the dock, as one they moved a
/// moment later does; one they put back whole has the equipment let it go no more.
#[test]
fn a_robot_taken_over_before_it_is_let_go_looks_at_its_payload_before_it_goes() {
    let [transfer, load, _] = seeded_bodies();
    let pick = TransferDirection::Receive;
    let drop = TransferDirection::Deliver;
    let (astray, unanswered) = (HandshakeCause::LoadMismatch, HandshakeCause::EquipmentDelay);
    for (direction, own, at_port, why) in [
        (pick, false, true, unanswered),
        (pick, false, false, astray),
        (drop, true, false, unanswered),
        (drop, true, true, astray),
    ] {
        let case = format!("{direction:?}, robot {own}, port {at_port}");
        let body = if direction == pick { &transfer } else { &load };
        let spec = port(body.clone(), direction == pick);
        let mut robot = SimRobot::new(&spec, direction == drop);
        let mut work = robot.begin(&step(&spec, direction, 0), 0);
        let ended = taken_over(
            &mut robot,
            &mut work,
            |_, work| work.landed(),
            |robot| {
                assert_eq!(robot.paths.len(), 1, "not yet told to drive out");
                robot.loaded = own;
                robot.material.store(at_port, Ordering::Release);
            },
        );
        let failure = ended.expect("it ends").expect_err(&case);
        assert_eq!(failure.cause, Some(why), "{case}");
        assert!((robot.pose.x - DOCK.0).abs() < 0.01, "{case}: it stays");
        assert_ne!(failure.stage, 0, "{case}: the stage it failed in");
    }
}

/// People who have the robot have its lift too. One they left between the heights the fork
/// drives there with keeps the robot in the dock, whether it was told to drive out before
/// they took it over or not.
#[test]
fn a_fork_whose_lift_people_moved_stays_in_the_dock() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let astray = [i32::midpoint(UNDER, OVER), UNDER];
    for (told_out, mm) in [false, true]
        .into_iter()
        .flat_map(|out| astray.map(|mm| (out, mm)))
    {
        let mut robot = forked(&spec, false, FORK, 2_000);
        robot.path_cycles = 40;
        robot.glides = true;
        let mut work = robot.begin(&fork_step(&spec, TransferDirection::Receive), 0);
        let ended = taken_over(
            &mut robot,
            &mut work,
            |robot, work| {
                if told_out {
                    robot.paths.len() == 2
                } else {
                    work.landed()
                }
            },
            |robot| {
                let lift = robot.lift.as_mut().unwrap();
                (lift.mm, lift.target) = (mm, mm);
            },
        );
        assert!(
            (robot.pose.x - DOCK.0).abs() < 0.05,
            "told out {told_out}: it drove out, {ended:?}"
        );
        assert!(ended.is_none_or(|e| e.is_err()), "told out {told_out}");
        let left = work.stands_with(None).expect("in the dock");
        let stays = left.stays(&lift_at(mm));
        assert_eq!(
            stays,
            Some(StaysInDock::LiftBetween),
            "told out {told_out}, {mm} mm"
        );
    }
}

/// People take a fork over on its way out of the dock and give it back there: it drives on
/// only with its lift where it was as it set off. Moved, wherever to, the robot stands under
/// the lift's alarm with its path let go, and does not move before that is known. Out of the
/// equipment already, it ends its way out whatever the lift does.
#[test]
fn a_fork_taken_over_on_its_way_out_drives_on_only_with_its_lift_as_it_was() {
    let [transfer, load, _] = seeded_bodies();
    let (pick, drop) = (TransferDirection::Receive, TransferDirection::Deliver);
    let between = i32::midpoint(UNDER, OVER);
    for (direction, set_off, other_end) in [(pick, OVER, UNDER), (drop, UNDER, OVER)] {
        for (at_x, to, goes) in [
            (0.9, set_off, true),
            (0.9, set_off + FORK.tolerance_mm, true),
            (0.9, between, false),
            (0.9, other_end, false),
            (0.9, OVER + 100, false),
            (0.1, between, true),
        ] {
            let case = format!("{direction:?} at {at_x} m, lift from {set_off} to {to}");
            let body = if direction == pick { &transfer } else { &load };
            let spec = port(body.clone(), direction == pick);
            let mut robot = forked(&spec, direction == drop, FORK, 2_000);
            robot.path_cycles = 60;
            robot.glides = true;
            let mut work = robot.begin(&fork_step(&spec, direction), 0);
            let mut stood = None;
            let ended = taken_over(
                &mut robot,
                &mut work,
                |robot, _| robot.paths.len() == 2 && robot.pose.x <= at_x,
                |robot| {
                    stood = Some(robot.pose);
                    let lift = robot.lift.as_mut().unwrap();
                    (lift.mm, lift.target) = (to, to);
                },
            );
            let ended = ended.expect("it ends").map_err(|failure| failure.cause);
            if goes {
                assert_eq!(ended, Ok(()), "{case}");
                assert_eq!(robot.pose, CONTACT, "{case}");
                assert!(!robot.lift_short, "{case}");
            } else {
                assert_eq!(ended, Err(Some(HandshakeCause::LiftHeight)), "{case}");
                assert_eq!(Some(robot.pose), stood, "{case}: it does not move");
                assert!(robot.lift_short, "{case}: says why");
                assert!(robot.path.is_none(), "{case}: nothing left to drive on");
                // Reset with the lift as people left it, no other drive takes it out.
                let left = work.stands_with(None).expect("in the dock");
                let stays = |mm| {
                    left.stays(&AboutToLeave {
                        own_load: Some(robot.loaded),
                        told: LoadAboard::Unknown,
                        ..lift_at(mm)
                    })
                };
                let astray = Some(StaysInDock::LiftBetween);
                assert_eq!(stays(to), astray, "{case}");
                assert_ne!(stays(set_off), astray, "{case}");
            }
        }
    }
}

/// Work at another level of a rack begins with the fork still in the level the work before
/// failed at: the lift does not go to its height in there, with or without word of that work.
#[test]
fn a_fork_does_not_rise_to_another_level_inside_a_rack() {
    let spec = rack(true);
    for known in [true, false] {
        let mut robot = forked(&spec, false, FORK, 2_000);
        robot.pose = docked_at(&spec, false).pose;
        let lift = robot.lift.as_mut().unwrap();
        (lift.mm, lift.target) = (UNDER, UNDER);
        let below = fork_step(&spec, TransferDirection::Receive);
        let mut above = below.clone();
        above.contact_offset.as_mut().unwrap().z_mm += 300;
        let before = robot.begin(&below, 0).left_in_dock().unwrap();
        let mut work = robot.begin(&above, 0);
        if known {
            work.goes_on_from(&before, LoadAboard::Empty);
        }
        let (mut now, mut faulted) = (0, false);
        let mut ended = None;
        while now < 20_000 && robot.pose.x > DOCK.0 - 0.1 && ended.is_none() {
            ended = robot.cycle(&mut work, now, &mut faulted);
            let mm = robot.lift.unwrap().mm;
            assert_eq!(mm, UNDER, "known {known}: moved in the level below");
            now += CYCLE_MS;
        }
        // Known to stand at a height it drives there with, it comes out as it is and goes on.
        // Not known, it stays for a person to see to.
        assert_eq!(ended.is_none(), known, "{ended:?}");
        assert_eq!(robot.lift_short, !known);
    }
}

/// What a robot in the dock reads with its lift at `mm` and nothing aboard, as the fleet says.
fn lift_at(mm: i32) -> AboutToLeave {
    AboutToLeave {
        device: Some(RuntimeMode::Idle),
        lift_mm: Some(mm),
        own_load: Some(false),
        pio: PioHeard::default(),
        told: LoadAboard::Empty,
    }
}

/// A fork left at neither height of the level below, between them or beyond, stays there, for
/// work at another level as for a drive.
#[test]
fn a_fork_at_neither_height_of_a_level_does_not_come_out_for_another() {
    for mm in [i32::midpoint(UNDER, OVER), OVER + 100, 500] {
        stays_for_another_level(mm);
    }
}

fn stays_for_another_level(mm: i32) {
    let spec = rack(true);
    let mut robot = forked(&spec, false, FORK, 2_000);
    robot.pose = docked_at(&spec, false).pose;
    let lift = robot.lift.as_mut().unwrap();
    (lift.mm, lift.target) = (mm, mm);
    let below = fork_step(&spec, TransferDirection::Receive);
    let mut above = below.clone();
    above.contact_offset.as_mut().unwrap().z_mm += 300;
    let before = robot.begin(&below, 0).left_in_dock().unwrap();
    let mut work = robot.begin(&above, 0);
    work.goes_on_from(&before, LoadAboard::Empty);
    let (mut now, mut faulted) = (0, false);
    let ended = loop {
        assert!(now < GIVE_UP_MS);
        if let Some(ended) = robot.cycle(&mut work, now, &mut faulted) {
            break ended;
        }
        assert!(robot.paths.is_empty(), "at {mm} mm: it drove out");
        now += CYCLE_MS;
    };
    let cause = ended.unwrap_err().cause;
    assert_eq!(cause, Some(HandshakeCause::LiftHeight), "at {mm} mm");
    assert!(robot.paths.is_empty() && robot.lift_short, "at {mm} mm");
    let stands = work.stands_with(Some(&before)).expect("in the dock");
    let stays = stands.stays(&lift_at(mm));
    assert_eq!(stays, Some(StaysInDock::LiftBetween), "at {mm} mm");
}

/// Work given again in the dock stays while another slot may hold a payload that hangs there,
/// what its own slot reads notwithstanding.
#[test]
fn work_in_the_dock_waits_for_what_every_slot_holds() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    for agree in [true, false] {
        let mut robot = docked_at(&spec, false);
        robot.others_agree = agree;
        let (result, _) = robot.run(&step(&spec, TransferDirection::Receive, 0));
        let ended = result.map_err(|failure| failure.cause);
        let astray = Err(Some(HandshakeCause::LoadMismatch));
        assert_eq!(ended, if agree { Ok(()) } else { astray });
        assert_eq!(robot.paths.is_empty(), !agree);
    }
}

/// The module listening to the port again tells of it from its first answer on: what it heard
/// of the equipment in between tells nothing.
#[test]
fn a_port_listened_to_again_tells_from_its_first_answer_on() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let other = PortSpec {
        comm_id: Some("STK09Z".into()),
        ..spec.clone()
    };
    let receive = TransferDirection::Receive;
    let robot = docked_at(&spec, false);
    let hangs = robot.begin(&step(&spec, receive, 0), 0).left_in_dock();
    let hangs = hangs.unwrap();
    let mut elsewhere = docked_at(&other, false);
    let mut work = elsewhere.begin(&step(&other, receive, 0), 0);
    work.goes_on_from(&hangs, LoadAboard::Unknown);
    let (mut now, mut faulted) = (0, false);
    while elsewhere.cycle(&mut work, now, &mut faulted).is_none() {
        assert!(now < GIVE_UP_MS);
        now += CYCLE_MS;
    }
    let mut left = work.stands_with(Some(&hangs)).expect("in the dock");
    let stays = |left: &super::super::LeftInDock, stale: bool| {
        left.stays(&AboutToLeave {
            device: Some(RuntimeMode::Idle),
            lift_mm: None,
            own_load: Some(true),
            pio: PioHeard {
                sample: Some(PioSample {
                    inputs: 0,
                    link: PioLink::Connected,
                }),
                stale,
                ..PioHeard::default()
            },
            told: LoadAboard::Unknown,
        })
    };
    let between = Some(StaysInDock::PayloadBetween);
    assert!(left.is_unheard());
    assert_eq!(stays(&left, false), between, "the other port's");
    left.heard_again();
    assert_eq!(stays(&left, true), between, "from before it answers");
    assert_eq!(stays(&left, false), None);
}

/// A robot that stands docked as far as its work given again tells, a few centimetres off
/// where a docking ends, is taken over as it sets off: it looks at its payload as one does
/// that stands to the millimetre.
#[test]
fn a_robot_a_little_off_its_docked_place_looks_again_too() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = docked_at(&spec, false);
    robot.pose.x -= 0.03;
    robot.path_cycles = 40;
    robot.glides = true;
    let mut work = robot.begin(&step(&spec, TransferDirection::Receive, 0), 0);
    let ended = taken_over(
        &mut robot,
        &mut work,
        |robot, _| robot.paths.len() == 1,
        |robot| robot.loaded = true,
    );
    let failure = ended.expect("it ends").expect_err("left half way");
    assert_eq!(failure.cause, Some(HandshakeCause::LoadMismatch));
}

/// People take a fork over just as it is told to back out, before its runtime has the path,
/// and leave its lift between its heights: the robot stays, and goes on standing in the dock.
#[test]
fn a_fork_taken_over_before_it_backs_out_stands_in_the_dock_still() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut robot = forked(&spec, false, FORK, 2_000);
    robot.world.set_scenario("A1", Scenario::ErrorAt(4));
    robot.queue_ms = 200;
    let between = i32::midpoint(UNDER, OVER);
    let mut work = robot.begin(&fork_step(&spec, TransferDirection::Receive), 0);
    let ended = taken_over(
        &mut robot,
        &mut work,
        |robot, _| (robot.pose.x - DOCK.0).abs() < 0.01 && !robot.queue.is_empty(),
        |robot| {
            let lift = robot.lift.as_mut().unwrap();
            (lift.mm, lift.target) = (between, between);
        },
    );
    assert!(ended.expect("it ends").is_err());
    assert_eq!(robot.paths.len(), 1, "the way in alone");
    assert!((robot.pose.x - DOCK.0).abs() < 0.01 && robot.lift_short);
    assert!(work.on_dock(), "the dock marker stays");
    let left = work.stands_with(None).expect("in the dock");
    let stays = left.stays(&lift_at(between));
    assert_eq!(stays, Some(StaysInDock::LiftBetween));
}

/// A fork that stopped on its way out is given its work again there: with its lift where it set
/// off it comes out as it stands, its lift not moved until it is out, and does its work. At
/// its other height it stays, as a drive would.
#[test]
fn a_fork_stopped_on_its_way_out_comes_out_at_the_height_it_set_off_with() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let pick = fork_step(&spec, TransferDirection::Receive);
    let start = || {
        let mut robot = forked(&spec, false, FORK, 2_000);
        robot.path_cycles = 60;
        robot.glides = true;
        robot
    };
    // Its equipment fails before the transfer, and it stops as it begins to back out.
    let mut robot = start();
    robot.world.set_scenario("A1", Scenario::ErrorAt(4));
    let mut work = robot.begin(&pick, 0);
    let (mut now, mut faulted) = (0, false);
    while robot.paths.len() < 2 || robot.pose.x > DOCK.0 - 0.05 {
        assert!(now < GIVE_UP_MS);
        assert!(robot.cycle(&mut work, now, &mut faulted).is_none());
        now += CYCLE_MS;
    }
    robot
        .dropped
        .push(robot.path.take().expect("on its way out").0);
    while robot.cycle(&mut work, now, &mut faulted).is_none() {
        assert!(now < GIVE_UP_MS);
        now += CYCLE_MS;
    }
    let before = work.stands_with(None).expect("in the dock");
    assert_eq!(before.stays(&lift_at(UNDER)), None);
    let lift = Some(StaysInDock::LiftBetween);
    assert_eq!(
        before.stays(&lift_at(OVER)),
        lift,
        "not the height it set off with"
    );

    for (mm, goes) in [(UNDER, true), (OVER, false)] {
        let stands = robot.pose;
        let mut robot = start();
        robot.pose = stands;
        let lift = robot.lift.as_mut().unwrap();
        (lift.mm, lift.target) = (mm, mm);
        let mut work = robot.begin(&pick, 0);
        work.goes_on_from(&before, LoadAboard::Empty);
        let (mut now, mut faulted) = (0, false);
        let ended = loop {
            assert!(now < GIVE_UP_MS);
            if let Some(ended) = robot.cycle(&mut work, now, &mut faulted) {
                break ended;
            }
            if robot.pose.x > 0.3 && robot.paths.len() < 2 {
                assert_eq!(robot.lift.unwrap().mm, mm, "moved on its way out");
            }
            now += CYCLE_MS;
        };
        assert_eq!(ended.is_ok(), goes, "{mm} mm: {ended:?}");
        assert_eq!(robot.paths.is_empty(), !goes, "{mm} mm");
        assert_eq!(robot.lift_short, !goes, "{mm} mm");
    }
}

/// Work given again at the level the lift was left at may move it to where it drives in with.
/// Kept from setting off after that, the robot may leave with it there.
#[test]
fn a_lift_the_next_work_moved_is_no_longer_held_to_where_it_was_left() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let pick = fork_step(&spec, TransferDirection::Receive);
    let mut robot = forked(&spec, false, FORK, 2_000);
    robot.pose = docked_at(&spec, false).pose;
    let lift = robot.lift.as_mut().unwrap();
    (lift.mm, lift.target) = (OVER, OVER);
    robot.refuses_aloud = true;
    let before = robot.begin(&pick, 0).left_in_dock().unwrap();
    let mut work = robot.begin(&pick, 0);
    work.goes_on_from(&before, LoadAboard::Empty);
    let (mut now, mut faulted) = (0, false);
    while robot.cycle(&mut work, now, &mut faulted).is_none() {
        assert!(now < GIVE_UP_MS);
        now += CYCLE_MS;
    }
    assert!(robot.paths.is_empty(), "it never set off");
    assert_eq!(robot.lift.unwrap().mm, UNDER);
    let stands = work.stands_with(Some(&before)).expect("in the dock");
    let astray = Some(StaysInDock::LiftBetween);
    assert_ne!(stands.stays(&lift_at(UNDER)), astray);
}

/// A robot is out of a dock once it stands at its entry node, however near the two nodes of a
/// shallow dock are drawn.
#[test]
fn a_robot_at_the_entry_node_is_out_of_a_shallow_dock() {
    let [transfer, _, _] = seeded_bodies();
    let spec = port(transfer, true);
    let mut left = docked_at(&spec, false)
        .begin(&fork_free(&spec), 0)
        .left_in_dock()
        .unwrap();
    for depth in [2.0, 0.5, 0.2, 0.1] {
        let contact = left.dock.into.clone();
        left.dock.entry = (contact.x - depth, contact.y);
        let at = |out: f64| probe_robot::Pose {
            x: contact.x - out,
            y: contact.y,
            theta: 0.0,
        };
        assert!(left.holds(at(0.0)), "{depth} m deep, docked");
        assert!(!left.holds(at(depth)), "{depth} m deep, at its entry node");
    }
}

fn fork_free(spec: &PortSpec) -> probe_fleet_interface::equipment::EquipmentStep {
    step(spec, TransferDirection::Receive, 0)
}
