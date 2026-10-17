//! Charges at a simulated charger, as the robot server works them: the charge
//! contactor follows the request a cycle later, and the battery fills once the
//! charger has delivered power into the closed contactor for a while.

use std::sync::atomic::Ordering;

use probe_device_pio_virtual::world::ChargerLink;
use probe_fleet_interface::equipment::dock_refusal::TRANSFER_SIDE_AWAY;
use probe_fleet_interface::equipment::{
    EquipmentStep, HandshakeCause, HandshakeFailure, TransferDirection, TransferPhase,
};
use probe_robot::RobotModeState;
use probe_robot::types::TransferSide;
use probe_world::protocol::ProtocolBody;

use super::super::{CHARGE_SIDE_AWAY, ChargeStop, DockingModel, PortWork};
use super::{CONTACT, CYCLE_MS, GIVE_UP_MS, SimRobot, drawn_dock, port, step};

/// Cycles of power into the closed contactor that fill the battery.
const FILLS_IN: u32 = 150;

/// The standard charger as the Solution seeds it.
fn charger_body() -> ProtocolBody {
    const SEED: &str =
        include_str!("../../../../../servers/solution/migrations/0100_standard_charger_v2.sql");
    serde_json::from_str(SEED.split("$j$").nth(1).unwrap()).unwrap()
}

/// A robot in automatic before a charger, and the charge step.
fn at_charger() -> (SimRobot, EquipmentStep, ChargerLink) {
    let spec = port(charger_body(), false);
    let mut robot = SimRobot::new(&spec, false);
    robot.duty.mode = RobotModeState::Automatic;
    let link = robot.world.charger(&spec.id).unwrap();
    let mut charge = step(&spec, TransferDirection::Receive, 0);
    charge.direction = None;
    (robot, charge, link)
}

/// What one charge did.
struct Run {
    result: Result<(), HandshakeFailure>,
    work: PortWork,
    /// How many cycles the charger delivered power into the closed contactor.
    powered: u32,
}

/// Runs `step` to its end; `act` sees the robot and the work after each cycle,
/// with the cycles of power so far.
fn charge(
    robot: &mut SimRobot,
    step: &EquipmentStep,
    link: &ChargerLink,
    mut act: impl FnMut(&mut SimRobot, &mut PortWork, u32),
) -> Run {
    let mut now = 0;
    let mut work = robot.begin(step, now);
    let mut faulted = false;
    let mut powered = 0;
    while now < GIVE_UP_MS {
        if let Some(result) = robot.cycle(&mut work, now, &mut faulted) {
            assert!(!faulted, "a charge raises no transfer fault");
            return Run {
                result,
                work,
                powered,
            };
        }
        if link.output.load(Ordering::Acquire) && robot.charge_closed {
            powered += 1;
            if powered >= FILLS_IN {
                link.done.store(true, Ordering::Release);
            }
        }
        act(robot, &mut work, powered);
        now += CYCLE_MS;
    }
    panic!("the charge did not end in {GIVE_UP_MS} ms");
}

#[test]
fn a_charge_ends_once_the_battery_is_full_and_the_robot_drives_out() {
    let (mut robot, step, link) = at_charger();
    let run = charge(&mut robot, &step, &link, |_, _, _| {});
    assert_eq!(run.result, Ok(()));
    assert!(run.powered >= FILLS_IN);
    assert_eq!(run.work.stopped(), None);
    assert!(!run.work.moved_off());
    assert_eq!(robot.legs.len(), 2, "in and out");
    assert!(!robot.charge_closed);
}

/// A charger's dock turns the robot's charge contacts in, not a transfer side: a
/// robot that transfers through its back charges at a dock driven in forward,
/// where its contacts sit at the front, and not with its contacts at the back.
#[test]
fn a_chargers_dock_is_judged_by_the_robots_charge_contacts() {
    let back = TransferSide {
        angle_rad: std::f64::consts::PI,
    };
    let (mut robot, step, link) = at_charger();
    robot.model = DockingModel {
        sides: vec![back],
        ..DockingModel::default()
    };
    assert_eq!(
        robot.model.judge(&drawn_dock(), false),
        Err(TRANSFER_SIDE_AWAY)
    );
    let run = charge(&mut robot, &step, &link, |_, _, _| {});
    assert_eq!(
        run.result,
        Ok(()),
        "charged through its contacts at the front"
    );

    let rear_contacts = DockingModel {
        charge_sides: vec![back],
        ..DockingModel::default()
    };
    assert_eq!(
        rear_contacts.judge(&drawn_dock(), true),
        Err(CHARGE_SIDE_AWAY)
    );
    assert!(
        PortWork::start(&step, CONTACT, &drawn_dock(), &rear_contacts, 0).is_err(),
        "refused before anything moves"
    );
    assert_eq!(rear_contacts.judge(&drawn_dock(), false), Ok(0.0));
}

/// The robot is held at the charger from the touch of its contacts until it lets
/// the robot go, and not while it drives in or out.
#[test]
fn the_robot_is_held_at_the_charger_from_touch_to_release() {
    let (mut robot, step, link) = at_charger();
    let mut held = vec![false];
    let mut work_held = |r: &mut SimRobot, _: &mut PortWork, _: u32| {
        let now = r.held;
        if held.last() != Some(&now) {
            held.push(now);
        }
    };
    let run = charge(&mut robot, &step, &link, &mut work_held);
    assert_eq!(run.result, Ok(()));
    assert_eq!(held, vec![false, true, false], "held once, for the charge");
}

/// The fleet's stop drops the request, opens the contactor and drives out once the
/// charger lets the robot go.
#[test]
fn a_charge_the_fleet_stops_ends_the_usual_way_out() {
    let (mut robot, step, link) = at_charger();
    let run = charge(&mut robot, &step, &link, |_, work, powered| {
        if powered == 10 {
            work.stop_charge(ChargeStop::Fleet);
        }
    });
    assert_eq!(run.result, Ok(()));
    assert!(run.powered < FILLS_IN);
    assert_eq!(run.work.stopped(), Some(ChargeStop::Fleet));
    assert_eq!(robot.legs.len(), 2, "in and out");
}

/// Taking the robot out of automatic at the charger stops the charge; once the
/// charger lets it go, the robot is left where it stands for people to move.
#[test]
fn people_taking_the_robot_out_of_automatic_stop_the_charge_and_get_the_robot() {
    let (mut robot, step, link) = at_charger();
    let run = charge(&mut robot, &step, &link, |r, _, powered| {
        if powered == 10 {
            r.duty.mode = RobotModeState::Manual;
        }
    });
    assert_eq!(run.result, Ok(()));
    assert!(run.powered < FILLS_IN);
    assert_eq!(run.work.stopped(), Some(ChargeStop::Person));
    assert_eq!(robot.legs.len(), 1, "in only: people move it out");
    assert!(!robot.charge_closed);
}

/// A power alarm ends the charge at the robot's own word, the usual way out with
/// the robot driving out once released.
#[test]
fn a_power_alarm_ends_the_charge_the_usual_way_out() {
    use probe_robot::alarm::codes;

    let (mut robot, step, link) = at_charger();
    let run = charge(&mut robot, &step, &link, |r, _, powered| {
        if powered == 10 {
            r.stops_charge = Some(codes::CHARGE_NO_CURRENT);
        }
    });
    assert_eq!(run.result, Ok(()));
    assert_eq!(
        run.work.stopped(),
        Some(ChargeStop::Robot(codes::CHARGE_NO_CURRENT))
    );
    assert_eq!(robot.legs.len(), 2, "in and out");
    assert!(!robot.charge_closed);
}

/// A robot pulled off the charger while charging ends the charge at once: the
/// contactor opens and nothing drives.
#[test]
fn a_robot_pulled_off_the_charger_ends_the_charge_at_once() {
    let (mut robot, step, link) = at_charger();
    let mut pulled_at = None;
    let run = charge(&mut robot, &step, &link, |r, _, powered| {
        if powered == 10 && pulled_at.is_none() {
            r.pose.x += 0.5;
            pulled_at = Some(());
        }
    });
    let Err(failure) = run.result else {
        panic!("a pulled-off charge fails");
    };
    assert_eq!(failure.cause, Some(HandshakeCause::MovedOff));
    assert_eq!(failure.phase, TransferPhase::During);
    assert!(run.work.moved_off());
    assert_eq!(robot.legs.len(), 1, "nothing drives after");
    assert!(!robot.charge_closed);
}

/// A pose that jumps off the dock for less than a second is no pull.
#[test]
fn a_moment_off_the_dock_is_no_pull() {
    let (mut robot, step, link) = at_charger();
    let docked = std::cell::Cell::new(None);
    let run = charge(&mut robot, &step, &link, |r, _, powered| match powered {
        10 if docked.get().is_none() => {
            docked.set(Some(r.pose));
            r.pose.x += 0.5;
        }
        30 => {
            if let Some(pose) = docked.take() {
                r.pose = pose;
            }
        }
        _ => {}
    });
    assert_eq!(run.result, Ok(()));
    assert!(!run.work.moved_off());
}

/// People taking the robot out of automatic after the fleet stopped the charge
/// still get it where it stands; the fleet stays the one that stopped it.
#[test]
fn people_taking_over_after_the_fleet_stopped_the_charge_get_the_robot() {
    let (mut robot, step, link) = at_charger();
    let run = charge(&mut robot, &step, &link, |r, work, powered| {
        if powered == 10 {
            work.stop_charge(ChargeStop::Fleet);
            r.duty.mode = RobotModeState::Manual;
        }
    });
    assert_eq!(run.result, Ok(()));
    assert_eq!(run.work.stopped(), Some(ChargeStop::Fleet));
    assert_eq!(robot.legs.len(), 1, "in only: people move it out");
    assert!(!robot.charge_closed);
}
