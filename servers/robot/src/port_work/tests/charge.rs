//! Charges at a simulated charger, as the robot server works them: the charge
//! contactor follows the request a cycle later, and the battery fills once the
//! charger has delivered power into the closed contactor for a while.

use std::sync::atomic::Ordering;

use probe_device_pio_virtual::world::ChargerLink;
use probe_fleet_interface::equipment::dock_refusal::TRANSFER_SIDE_AWAY;
use probe_fleet_interface::equipment::{
    EquipmentStep, HandshakeCause, HandshakeFailure, TransferDirection, TransferPhase,
};
use probe_handshake::Scenario;
use probe_robot::types::{Pose, TransferSide};
use probe_robot::{RobotModeState, WorkStage};
use probe_world::protocol::ProtocolBody;

use probe_robot::steer_check::{SteerFailure, SteerOutcome, SteerUnconfirmed};

use super::super::{
    CHARGE_SIDE_AWAY, CONTACTOR_CHECK_MS, ChargeStop, ContactorCheck, DockingModel, IN_THE_DOCK,
    PortWork, STEER_REPORT_WAIT_MS, check_alarms, steer_alarms,
};
use super::{
    Aux, CONTACT, CYCLE_MS, DOCK, GIVE_UP_MS, STEER_BOUND_MS, SimRobot, TIGHT, drawn_dock, port,
    step,
};

/// Cycles of power into the closed contactor that fill the battery.
const FILLS_IN: u32 = 150;

/// The standard charger as the Solution seeds it.
fn charger_body() -> ProtocolBody {
    const SEED: &str = probe_world::seeded::SOLUTION_MIGRATIONS;
    probe_world::protocol::seeded_body(SEED, "Probe standard charger").unwrap()
}

/// A robot in automatic before a charger, and the charge step.
pub(super) fn at_charger() -> (SimRobot, EquipmentStep, ChargerLink) {
    at_charger_keeping(charger_body())
}

/// As [`at_charger`], at a charger keeping `body`.
fn at_charger_keeping(body: ProtocolBody) -> (SimRobot, EquipmentStep, ChargerLink) {
    let spec = port(body, false);
    let mut robot = SimRobot::new(&spec, false);
    robot.duty.mode = RobotModeState::Automatic;
    let link = robot.world.charger(&spec.id).unwrap();
    let mut charge = step(&spec, TransferDirection::Receive, 0);
    charge.direction = None;
    (robot, charge, link)
}

/// What one charge did.
pub(super) struct Run {
    pub(super) result: Result<(), HandshakeFailure>,
    pub(super) work: PortWork,
    /// How many cycles the charger delivered power into the closed contactor.
    powered: u32,
}

/// Runs `step` to its end; `act` sees the robot and the work after each cycle,
/// with the cycles of power so far.
pub(super) fn charge(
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

/// A robot that checks its charge contactor after a charge drives out once the
/// contactor reads open with its auxiliary contact agreeing, however late within the
/// check's time the contact comes to agree, and waits on the charger until then.
#[test]
fn a_charge_contactor_seen_open_lets_the_robot_drive_out() {
    for after_ms in [0, CONTACTOR_CHECK_MS / 2, CONTACTOR_CHECK_MS - CYCLE_MS] {
        let (mut robot, step, link) = at_charger();
        robot.charge_aux = Aux::Agrees { after_ms };
        let mut left_unchecked = false;
        let run = charge(&mut robot, &step, &link, |robot, work, _| {
            work.check_contactor_after_charge();
            left_unchecked |= robot.legs.len() > 1 && robot.contactor_checks.is_empty();
        });
        assert_eq!(run.result, Ok(()), "after {after_ms} ms");
        assert_eq!(
            robot.contactor_checks,
            [ContactorCheck::Passed],
            "after {after_ms} ms"
        );
        assert_eq!(robot.legs.len(), 2, "in and out, after {after_ms} ms");
        assert!(
            !left_unchecked,
            "out only once checked, after {after_ms} ms"
        );
    }
}

/// A charge contactor whose auxiliary contact does not agree with it open by the
/// check's time fails the check, and the robot stays on the charger: the charge
/// itself is done.
#[test]
fn a_charge_contactor_not_seen_open_keeps_the_robot_on_the_charger() {
    let (mut robot, step, link) = at_charger();
    robot.charge_aux = Aux::Disagrees;
    let run = charge(&mut robot, &step, &link, |robot, work, _| {
        work.check_contactor_after_charge();
        // Its alarm ends a charge, and is up from the cycle after the failure.
        if !robot.contactor_checks.is_empty() {
            robot.stops_charge = Some(probe_robot::alarm::codes::CONTACTOR_AUX_FEEDBACK_MISMATCH);
        }
    });
    assert_eq!(run.result, Ok(()));
    assert_eq!(run.work.stopped(), None, "over, not stopped");
    assert_eq!(robot.contactor_checks, [ContactorCheck::Failed]);
    assert!(
        robot.ended_ms >= robot.contactor_checked_ms,
        "the charge ends with the failure, not before"
    );
    assert_eq!(robot.legs.len(), 1, "in only: it stays");
    assert!(!robot.charge_closed);
}

/// A failed check ends the charge at once, ahead of its alarm: the stay set at the
/// failure keeps the robot on the charger, and the alarm stands as it comes.
#[test]
fn a_failed_check_ends_the_charge_at_once_and_the_stay_keeps_the_robot_on_the_charger() {
    for steering in [false, true] {
        let (mut robot, step, link) = at_charger();
        if steering {
            robot.steer_answer = Some((REVERSED, 200));
        } else {
            robot.charge_aux = Aux::Disagrees;
        }
        let run = charge(&mut robot, &step, &link, |_, work, _| {
            if steering {
                work.check_steering_after_charge(STEER_LIMIT_MS);
            } else {
                work.check_contactor_after_charge();
            }
        });
        assert_eq!(run.result, Ok(()), "steering {steering}");
        assert_eq!(run.work.stopped(), None, "over, not stopped");
        let failed = if steering {
            let (at, found) = robot.steer_checks[0];
            assert_eq!(found, REVERSED);
            at
        } else {
            assert_eq!(robot.contactor_checks, [ContactorCheck::Failed]);
            robot.contactor_failed_ms.unwrap()
        };
        assert!(
            robot.ended_ms - failed <= CYCLE_MS,
            "steering {steering}: ended {} ms after the failure",
            robot.ended_ms - failed
        );
        assert_eq!(
            robot.legs.len(),
            1,
            "steering {steering}: in only, it stays"
        );
        assert!(!robot.charge_closed);
    }
}

/// An auxiliary contact that comes to agree only after the check's time fails the
/// check all the same: a contactor that slow is a fault, whatever it reports later.
#[test]
fn a_charge_contactor_seen_open_too_late_fails_the_check() {
    let (mut robot, step, link) = at_charger();
    robot.charge_aux = Aux::Agrees {
        after_ms: CONTACTOR_CHECK_MS + 5 * CYCLE_MS,
    };
    let run = charge(&mut robot, &step, &link, |_, work, _| {
        work.check_contactor_after_charge();
    });
    assert_eq!(run.result, Ok(()));
    assert_eq!(robot.contactor_checks, [ContactorCheck::Failed]);
    assert_eq!(robot.legs.len(), 1, "in only: it stays");
}

/// The warning an unconfirmed check leaves stops no next charge: that charge runs,
/// is checked, and its pass is what clears the warning.
#[test]
fn a_charge_after_an_unconfirmed_check_runs_and_is_checked() {
    let mut active = probe_robot::alarm::ActiveAlarms::NONE;
    active.raise(probe_robot::alarm::codes::CONTACTOR_OPEN_UNCONFIRMED);
    let (mut robot, step, link) = at_charger();
    robot.charge_aux = Aux::Agrees { after_ms: 0 };
    robot.stops_charge = probe_robot::AlarmTable::catalog().stops_charge(&active);
    let run = charge(&mut robot, &step, &link, |_, work, _| {
        work.check_contactor_after_charge();
    });
    assert_eq!(run.result, Ok(()));
    assert_eq!(run.work.stopped(), None, "not stopped by the warning");
    assert!(run.powered >= FILLS_IN, "charged");
    assert_eq!(robot.contactor_checks, [ContactorCheck::Passed]);
    assert_eq!(
        check_alarms(ContactorCheck::Passed),
        (None, false),
        "which clears it"
    );
}

/// At a charger whose protocol ends without an undocking step the check holds the
/// charge's end all the same, and a contactor not seen open fails it.
#[test]
fn a_protocol_without_an_undocking_waits_for_the_check_to_end() {
    let mut body = charger_body();
    body.stages.last_mut().unwrap().action = None;
    let (mut robot, step, link) = at_charger_keeping(body);
    robot.charge_aux = Aux::Disagrees;
    let run = charge(&mut robot, &step, &link, |_, work, _| {
        work.check_contactor_after_charge();
    });
    assert_eq!(run.result, Ok(()));
    assert_eq!(robot.contactor_checks, [ContactorCheck::Failed]);
    assert!(
        robot.ended_ms >= robot.contactor_checked_ms,
        "ended once the check found, not before"
    );
}

/// A bank that falls silent as the contactor opens leaves its last report, the
/// contactor closed, standing: the contactor is not seen open, so the check fails
/// by its time as any other does, and the robot stays on the charger. The bank's
/// comm-loss alarm stands beside the failure; it is no reason to go on.
#[test]
fn a_contactor_bank_fallen_silent_fails_the_check_and_keeps_the_robot_on_the_charger() {
    let (mut robot, step, link) = at_charger();
    robot.charge_aux = Aux::BankFallsSilent;
    let run = charge(&mut robot, &step, &link, |_, work, _| {
        work.check_contactor_after_charge();
    });
    assert_eq!(run.result, Ok(()));
    assert_eq!(robot.contactor_checks, [ContactorCheck::Failed]);
    let opened = robot
        .charge_opened_at
        .expect("the contactor was asked open");
    let failed = robot.contactor_failed_ms.expect("the check failed");
    assert!(
        failed - opened <= CONTACTOR_CHECK_MS + CYCLE_MS,
        "failed {} ms after the opening, by the check's time",
        failed - opened
    );
    assert_eq!(robot.legs.len(), 1, "in only: it stays");
    assert!(!robot.charge_closed);
}

/// An auxiliary contact that says nothing leaves the check unconfirmed, and the
/// robot drives out.
#[test]
fn a_charge_contactor_whose_aux_contact_says_nothing_is_unconfirmed() {
    let (mut robot, step, link) = at_charger();
    robot.charge_aux = Aux::Silent;
    let run = charge(&mut robot, &step, &link, |_, work, _| {
        work.check_contactor_after_charge();
    });
    assert_eq!(run.result, Ok(()));
    assert_eq!(robot.contactor_checks, [ContactorCheck::Unconfirmed]);
    assert_eq!(robot.legs.len(), 2, "in and out");
}

/// A failed check reports its fault, and every check but an unconfirmed one clears
/// the warning one before it left.
#[test]
fn a_check_after_a_charge_tells_the_safety_loop_what_it_found() {
    use probe_runtime::safety_thread::WorkFault;
    assert_eq!(
        check_alarms(ContactorCheck::Failed),
        (Some(WorkFault::ChargeContactorNotOpen), false)
    );
    assert_eq!(check_alarms(ContactorCheck::Passed), (None, false));
    assert_eq!(check_alarms(ContactorCheck::Unconfirmed), (None, true));
}

/// A robot that does not check its charge contactor drives out whatever its
/// auxiliary contact says, and one kept on the charger checks before the charge
/// ends there.
#[test]
fn only_a_robot_that_checks_its_charge_contactor_waits_for_it() {
    let (mut robot, step, link) = at_charger();
    robot.charge_aux = Aux::Disagrees;
    let run = charge(&mut robot, &step, &link, |_, _, _| {});
    assert_eq!(run.result, Ok(()));
    assert!(robot.contactor_checks.is_empty());
    assert_eq!(robot.legs.len(), 2, "in and out");

    let (mut robot, step, link) = at_charger();
    robot.charge_aux = Aux::Agrees {
        after_ms: CONTACTOR_CHECK_MS / 2,
    };
    let run = charge(&mut robot, &step, &link, |_, work, _| {
        work.stay_docked();
        work.check_contactor_after_charge();
    });
    assert_eq!(run.result, Ok(()));
    assert_eq!(robot.contactor_checks, [ContactorCheck::Passed]);
    assert_eq!(robot.legs.len(), 1, "in only: it stays");
}

/// A charge the fleet keeps on the charger ends with the robot on the contact: it
/// docks, charges and disconnects, and does not drive out.
#[test]
fn a_charge_kept_on_the_charger_ends_with_the_robot_on_the_contact() {
    let (mut robot, step, link) = at_charger();
    let run = charge(&mut robot, &step, &link, |_, work, _| {
        work.stay_docked();
    });
    assert_eq!(run.result, Ok(()));
    assert!(run.powered >= FILLS_IN);
    assert_eq!(robot.legs.len(), 1, "in only: it stays");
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

/// The charger falling out of reach as the fleet stops the charge tells nothing of
/// its output: the contactor stays closed, and once the disconnecting step's time
/// has run out the work says the charger is left live, short of the alarm that
/// halts a robot in the dock, and nothing times out. Heard again, its output off,
/// the contactor opens and the work no longer says so. See ADR-108.
#[test]
fn a_charger_out_of_reach_after_the_stop_keeps_the_contactor_closed_and_says_so() {
    // The standard charger's disconnecting step: 60 s of cycles.
    const DISCONNECT_CYCLES: u32 = 3_000;
    let (mut robot, step, link) = at_charger();
    let mut since_stop: Option<u32> = None;
    let mut live_from: Option<u32> = None;
    let mut heard_again = false;
    charge(&mut robot, &step, &link, |robot, work, powered| {
        if let Some(cycles) = &mut since_stop {
            *cycles += 1;
            assert!(
                robot.charge_closed,
                "opened unheard, {cycles} cycles after the stop"
            );
            if robot.charger_live && live_from.is_none() {
                live_from = Some(*cycles);
            }
            if *cycles == 2 * DISCONNECT_CYCLES {
                assert!(robot.charger_live, "said for as long as it lasts");
                assert!(!robot.halted_in_dock);
                assert!(
                    robot.stage_timeouts.is_empty(),
                    "{:?}",
                    robot.stage_timeouts
                );
                robot.world.set_scenario("A1", Scenario::Normal);
                since_stop = None;
                heard_again = true;
            }
        } else if powered == 10 && !heard_again {
            work.stop_charge(ChargeStop::Fleet);
            robot.world.set_scenario("A1", Scenario::Silent);
            since_stop = Some(0);
        }
    });
    let live_from = live_from.expect("the charger was never said to be left live");
    assert!(
        live_from.abs_diff(DISCONNECT_CYCLES) <= 2,
        "said live {live_from} cycles after the stop"
    );
    assert!(heard_again);
    assert!(!robot.charge_closed);
    assert!(!robot.charger_live);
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

/// A switch not heard from is nobody taking the robot over: the charge goes on to the
/// full, and only the drive out waits until the switch reads automatic again. People
/// who do take it over while it is unheard get the robot once it is read.
#[test]
fn a_mode_not_known_does_not_stop_the_charge_as_people_do() {
    let (mut robot, step, link) = at_charger();
    let mut waited = 0;
    let run = charge(&mut robot, &step, &link, |r, _, powered| {
        if powered == 10 {
            r.duty.mode = RobotModeState::Unknown;
        } else if powered >= FILLS_IN && !r.charge_closed && waited < 30_000 {
            waited += 1;
            assert_eq!(r.legs.len(), 1, "it waits at the charger");
            if waited == 30_000 {
                r.duty.mode = RobotModeState::Automatic;
            }
        }
    });
    assert_eq!(run.result, Ok(()));
    assert_eq!(waited, 30_000, "it waited as long as the switch was silent");
    assert_eq!(run.work.stopped(), None);
    assert!(run.powered >= FILLS_IN, "charged to the full");
    assert_eq!(robot.legs.len(), 2, "in and out");

    let (mut robot, step, link) = at_charger();
    let run = charge(&mut robot, &step, &link, |r, _, powered| match powered {
        10 => r.duty.mode = RobotModeState::Unknown,
        20 => r.duty.mode = RobotModeState::Manual,
        _ => {}
    });
    assert_eq!(run.work.stopped(), Some(ChargeStop::Person));
    assert_eq!(robot.legs.len(), 1, "in only: people move it out");
}

/// A robot halted at the charger is let go by people taking it over, not by its
/// switch falling silent: the charger's contacts may still be out.
#[tokio::test]
async fn a_robot_held_at_the_charger_waits_for_people_not_for_a_lost_switch() {
    use probe_runtime::control_thread::DutySample;

    let duty = |mode| DutySample {
        mode,
        ..DutySample::START
    };
    let (says, hears) = tokio::sync::watch::channel(duty(RobotModeState::Automatic));
    let mut taken = tokio::spawn(super::super::taken_over(hears));
    for mode in [RobotModeState::Unknown, RobotModeState::Automatic] {
        says.send_replace(duty(mode));
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
        assert!(!taken.is_finished(), "{mode}");
    }
    says.send_replace(duty(RobotModeState::Manual));
    (&mut taken).await.unwrap();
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

/// A power alarm ends a charge the fleet keeps on the charger with the robot left
/// on the contact: the contactor opens, and the robot does not drive out.
#[test]
fn a_power_alarm_ends_a_charge_kept_on_the_charger_with_the_robot_on_the_contact() {
    use probe_robot::alarm::codes;

    let (mut robot, step, link) = at_charger();
    let run = charge(&mut robot, &step, &link, |r, work, powered| {
        work.stay_docked();
        if powered == 10 {
            r.stops_charge = Some(codes::CHARGE_NO_CURRENT);
        }
    });
    assert_eq!(run.result, Ok(()));
    assert!(run.powered < FILLS_IN);
    assert_eq!(
        run.work.stopped(),
        Some(ChargeStop::Robot(codes::CHARGE_NO_CURRENT))
    );
    assert_eq!(robot.legs.len(), 1, "in only: it stays");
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
    assert!(
        !robot.halted_in_dock,
        "people have the robot, its lines down"
    );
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

/// Where the robot stands docked at the charger.
const DOCKED: Pose = Pose {
    x: DOCK.0,
    y: DOCK.1,
    theta: 0.0,
};

/// A robot standing docked at the charger it is sent to charge at, as after a
/// charge people stopped, charges where it stands and only drives out.
#[test]
fn a_robot_docked_at_its_charger_charges_where_it_stands() {
    let (mut robot, step, link) = at_charger();
    robot.pose = DOCKED;
    let run = charge(&mut robot, &step, &link, |_, _, _| {});
    assert_eq!(run.result, Ok(()));
    assert!(run.powered >= FILLS_IN);
    assert_eq!(robot.legs.len(), 1, "out only");
    assert!(!robot.charge_closed);
    assert_eq!(
        robot.stages.first(),
        Some(&Some(WorkStage::Transfer)),
        "the safety fields know the robot stands in the equipment from the start"
    );
}

/// A robot restarted on the charger mid-charge, its contactor still closed and the
/// charger still giving power, starts over from the first step where it stands:
/// the charger's output goes off and the contactor opens before it charges again.
#[test]
fn a_robot_restarted_mid_charge_charges_again_where_it_stands() {
    let (mut robot, step, link) = at_charger();
    let mut work = robot.begin(&step, 0);
    let mut faulted = false;
    let mut now = 0;
    while !(link.output.load(Ordering::Acquire) && robot.charge_closed) {
        assert!(robot.cycle(&mut work, now, &mut faulted).is_none());
        now += CYCLE_MS;
        assert!(now < GIVE_UP_MS, "the charge never began");
    }
    drop(work);

    let mut both_off = false;
    let run = charge(&mut robot, &step, &link, |r, _, _| {
        both_off |= !link.output.load(Ordering::Acquire) && !r.charge_closed;
    });
    assert_eq!(run.result, Ok(()));
    assert!(both_off, "the output went off and the contactor opened");
    assert!(run.powered >= FILLS_IN);
    assert_eq!(robot.legs.len(), 2, "in before the restart, out after");
}

/// Only a charge at the charger the robot stands docked at starts inside the dock:
/// on its contact node, within the node's arrival radius and turned no farther off
/// than a leg may start without a turn. Halfway in, or turned away, it is refused.
#[test]
fn only_a_robot_docked_at_its_charger_starts_a_charge_inside_the_dock() {
    let (_, step, _) = at_charger();
    let from = |x: f64, theta: f64| {
        let at = Pose { x, y: 0.0, theta };
        PortWork::start(&step, at, &drawn_dock(), &DockingModel::default(), 0)
            .map(|work| work.is_some())
    };
    assert_eq!(from(DOCK.0, 0.0), Ok(true), "docked");
    assert_eq!(
        from(DOCK.0 - 0.15, 0.0),
        Ok(true),
        "within the arrival radius"
    );
    assert_eq!(
        from(DOCK.0 / 2.0, 0.0),
        Err(IN_THE_DOCK.to_owned()),
        "halfway in"
    );
    assert_eq!(
        from(DOCK.0, 0.2),
        Err(IN_THE_DOCK.to_owned()),
        "turned off its heading"
    );
}

/// Off its docked pose by more than the docking tolerance, the robot drives out
/// rather than charge there, as after a docking that missed; a retry docks from
/// the entry node as any other.
#[test]
fn a_robot_off_its_docked_pose_at_the_charger_drives_out_rather_than_charge() {
    let off = Pose {
        x: DOCK.0 - 0.05,
        ..DOCKED
    };
    let (mut robot, step, link) = at_charger();
    robot.model.tolerance = Some(TIGHT);
    robot.pose = off;
    let run = charge(&mut robot, &step, &link, |_, _, _| {});
    let failure = run.result.unwrap_err();
    assert_eq!(failure.cause, Some(HandshakeCause::PoseTolerance));
    assert_eq!(run.powered, 0);
    assert_eq!(robot.legs.len(), 1, "out only");

    let (mut robot, mut step, link) = at_charger();
    step.retries = 1;
    robot.model.tolerance = Some(TIGHT);
    robot.pose = off;
    let run = charge(&mut robot, &step, &link, |_, _, _| {});
    assert_eq!(run.result, Ok(()));
    assert_eq!(robot.legs.len(), 3, "out, in again and out");
}

/// A charger that never answers a robot docked at it leaves the robot there,
/// stopped for people, with nothing driven.
#[test]
fn a_charger_that_never_answers_a_robot_docked_at_it_leaves_the_robot_there() {
    let (mut robot, step, link) = at_charger();
    robot.pose = DOCKED;
    robot.world.set_scenario("A1", Scenario::Silent);
    let run = charge(&mut robot, &step, &link, |_, _, _| {});
    assert!(run.result.is_err());
    assert!(robot.halted_in_dock, "stopped in the dock for a person");
    assert!(robot.legs.is_empty());
}

/// The states the check after the charge went through as the work showed it, each
/// once, in order.
fn shown_states(robot: &SimRobot) -> Vec<probe_robot::StepState> {
    let mut states: Vec<_> = robot
        .shown_checks
        .iter()
        .map(|(_, check)| check.steps()[0].state)
        .collect();
    states.dedup();
    states
}

/// The check after a charge shows from the cycle the charge asks its contactor open,
/// runs against the check's time, and stands, finished, once it has found what it
/// finds.
#[test]
fn the_check_after_a_charge_shows_from_the_opening_until_it_finds() {
    use probe_robot::{CheckItem, CheckOccasion, StepState};
    let (mut robot, step, link) = at_charger();
    robot.charge_aux = Aux::Agrees {
        after_ms: CONTACTOR_CHECK_MS / 2,
    };
    let run = charge(&mut robot, &step, &link, |_, work, _| {
        work.check_contactor_after_charge();
    });
    assert_eq!(run.result, Ok(()));
    let (first_ms, first) = robot.shown_checks[0];
    assert_eq!(Some(first_ms), robot.charge_opened_at, "from the opening");
    assert_eq!(first.occasion, CheckOccasion::AfterCharge);
    assert!(!first.finished);
    let opening = first.steps()[0];
    assert_eq!(opening.item, CheckItem::ChargeContactorOpen);
    assert_eq!(
        (opening.elapsed_ms, opening.limit_ms),
        (Some(0), u32::try_from(CONTACTOR_CHECK_MS).ok())
    );
    assert_eq!(
        shown_states(&robot),
        [StepState::Running, StepState::Passed]
    );
    let (_, last) = robot.shown_checks.last().copied().unwrap();
    assert!(last.finished);
    assert_eq!(last.steps()[0].code, None);
}

/// A contactor not seen open runs against the check's time, never longer, and fails
/// with its alarm named; one whose contact says nothing is unconfirmed with its
/// warning named.
#[test]
fn the_check_after_a_charge_names_the_alarm_it_ends_on() {
    use probe_robot::StepState;
    use probe_robot::alarm::codes;
    let (mut robot, step, link) = at_charger();
    robot.charge_aux = Aux::Disagrees;
    charge(&mut robot, &step, &link, |_, work, _| {
        work.check_contactor_after_charge();
    });
    assert_eq!(
        shown_states(&robot),
        [StepState::Running, StepState::Failed]
    );
    let longest = robot
        .shown_checks
        .iter()
        .filter_map(|(_, check)| check.steps()[0].limit_ms)
        .max();
    assert_eq!(
        longest,
        u32::try_from(CONTACTOR_CHECK_MS).ok(),
        "runs against the check's time"
    );
    let (_, last) = robot.shown_checks.last().copied().unwrap();
    assert_eq!(
        last.steps()[0].code,
        Some(codes::CONTACTOR_AUX_FEEDBACK_MISMATCH)
    );
    assert!(last.finished);

    let (mut robot, step, link) = at_charger();
    robot.charge_aux = Aux::Silent;
    charge(&mut robot, &step, &link, |_, work, _| {
        work.check_contactor_after_charge();
    });
    let (_, last) = robot.shown_checks.last().copied().unwrap();
    assert_eq!(last.steps()[0].state, StepState::Unconfirmed);
    assert_eq!(
        last.steps()[0].code,
        Some(codes::CONTACTOR_OPEN_UNCONFIRMED)
    );
}

/// A robot that does not check its contactor after a charge shows no check.
#[test]
fn a_charge_without_the_check_shows_none() {
    let (mut robot, step, link) = at_charger();
    charge(&mut robot, &step, &link, |_, _, _| {});
    assert!(robot.shown_checks.is_empty());
}

// ── The steering's check after a charge ──────────────────────────────────────

/// How long the runtime's steering check may take, in ms.
const STEER_LIMIT_MS: u64 = 3_000;

/// A wheel that turned the other way, as the runtime's check reports it.
const REVERSED: SteerOutcome = SteerOutcome::Failed {
    wheel: 1,
    failure: SteerFailure::Reversed,
    asked_rad: 0.17,
    read_rad: -0.05,
};

/// A robot that checks its steering after a charge asks for the check once, where
/// the run would leave with the charger done with it, and drives out only once the
/// check passed.
#[test]
fn a_robot_checking_its_steering_drives_out_once_the_check_passed() {
    let (mut robot, step, link) = at_charger();
    let mut asked_at_charge = false;
    let mut left_unchecked = false;
    let run = charge(&mut robot, &step, &link, |robot, work, _| {
        work.check_steering_after_charge(STEER_LIMIT_MS);
        asked_at_charge |= robot.steer_asks > 0 && robot.charge_closed;
        left_unchecked |= robot.legs.len() > 1 && robot.steer_checks.is_empty();
    });
    assert_eq!(run.result, Ok(()));
    assert_eq!(robot.steer_asks, 1);
    assert_eq!(robot.steer_checks.len(), 1);
    assert_eq!(robot.steer_checks[0].1, SteerOutcome::Passed);
    assert!(!asked_at_charge, "asked while charging");
    assert!(!left_unchecked, "out before the check found");
    assert_eq!(robot.legs.len(), 2, "in and out");
}

/// The steering is checked once the contactor's check has passed, not alongside it.
#[test]
fn the_steering_is_checked_after_the_contactor() {
    let (mut robot, step, link) = at_charger();
    robot.charge_aux = Aux::Agrees {
        after_ms: CONTACTOR_CHECK_MS / 2,
    };
    let mut asked_before = false;
    let run = charge(&mut robot, &step, &link, |robot, work, _| {
        work.check_contactor_after_charge();
        work.check_steering_after_charge(STEER_LIMIT_MS);
        asked_before |= robot.steer_asks > 0 && robot.contactor_checks.is_empty();
    });
    assert_eq!(run.result, Ok(()));
    assert_eq!(robot.contactor_checks, [ContactorCheck::Passed]);
    assert_eq!(robot.steer_checks[0].1, SteerOutcome::Passed);
    assert!(!asked_before, "asked before the contactor's check found");
}

/// A runtime that never reports the check leaves it unconfirmed past the check's
/// limit and the wait for its report, and the robot goes on.
#[test]
fn a_steering_check_never_reported_is_unconfirmed_and_the_robot_goes_on() {
    let (mut robot, step, link) = at_charger();
    robot.steer_answer = None;
    let mut asked = None;
    let run = charge(&mut robot, &step, &link, |robot, work, _| {
        work.check_steering_after_charge(STEER_LIMIT_MS);
        if robot.steer_asks > 0 && asked.is_none() {
            asked = robot.steer_asked_at;
        }
    });
    assert_eq!(run.result, Ok(()));
    let (at, found) = robot.steer_checks[0];
    assert_eq!(
        found,
        SteerOutcome::Unconfirmed(SteerUnconfirmed::Interrupted)
    );
    let waited = at - asked.unwrap();
    assert!(
        waited > STEER_LIMIT_MS + STEER_REPORT_WAIT_MS
            && waited <= STEER_LIMIT_MS + STEER_REPORT_WAIT_MS + 2 * CYCLE_MS,
        "unconfirmed {waited} ms after the ask"
    );
    assert_eq!(robot.legs.len(), 2, "in and out");
}

/// A check the runtime keeps counting on past the check's limit and the wait for
/// its report, as with a start warning first or on a loaded host, is waited for:
/// it passes, and the robot goes on.
#[test]
fn a_steering_check_the_runtime_still_counts_on_is_waited_for() {
    let (mut robot, step, link) = at_charger();
    let slow = STEER_LIMIT_MS + STEER_REPORT_WAIT_MS + 2_000;
    robot.steer_answer = Some((SteerOutcome::Passed, slow));
    let run = charge(&mut robot, &step, &link, |_, work, _| {
        work.check_steering_after_charge(STEER_LIMIT_MS);
    });
    assert_eq!(run.result, Ok(()));
    assert_eq!(robot.steer_checks[0].1, SteerOutcome::Passed);
    assert_eq!(robot.legs.len(), 2, "in and out");
}

/// A report from a round before the one asked for is not this check's: it waits
/// for its own.
#[test]
fn a_steering_report_of_an_earlier_round_is_not_this_checks() {
    let (mut robot, step, link) = at_charger();
    robot.duty.steer_check.round = 4;
    robot.duty.steer_check.outcome = Some(REVERSED);
    let run = charge(&mut robot, &step, &link, |_, work, _| {
        work.check_steering_after_charge(STEER_LIMIT_MS);
    });
    assert_eq!(run.result, Ok(()));
    assert_eq!(robot.steer_checks[0].1, SteerOutcome::Passed);
}

/// A robot whose contactor's check failed stays on the charger and checks no
/// steering; one that does not check its steering never asks for it.
#[test]
fn no_steering_is_checked_after_a_failed_contactor_or_for_a_robot_that_does_not() {
    let (mut robot, step, link) = at_charger();
    robot.charge_aux = Aux::Disagrees;
    let run = charge(&mut robot, &step, &link, |_, work, _| {
        work.check_contactor_after_charge();
        work.check_steering_after_charge(STEER_LIMIT_MS);
    });
    assert_eq!(run.result, Ok(()));
    assert_eq!(robot.contactor_checks, [ContactorCheck::Failed]);
    assert_eq!((robot.steer_asks, robot.steer_checks.len()), (0, 0));
    let (_, last) = robot.shown_checks.last().unwrap();
    assert_eq!(last.steps().len(), 1, "a check not run is not shown");

    let (mut robot, step, link) = at_charger();
    let run = charge(&mut robot, &step, &link, |_, _, _| {});
    assert_eq!(run.result, Ok(()));
    assert_eq!(robot.steer_asks, 0);
}

/// People taking the robot out of automatic during the charge leave its steering
/// unchecked: the check is not asked for and finds nothing.
#[test]
fn people_stopping_the_charge_leave_the_steering_unconfirmed() {
    let (mut robot, step, link) = at_charger();
    let run = charge(&mut robot, &step, &link, |r, work, powered| {
        work.check_steering_after_charge(STEER_LIMIT_MS);
        if powered == 10 {
            r.duty.mode = RobotModeState::Manual;
        }
    });
    assert_eq!(run.result, Ok(()));
    assert_eq!(run.work.stopped(), Some(ChargeStop::Person));
    assert_eq!(robot.steer_asks, 0);
    assert_eq!(
        robot.steer_checks.iter().map(|c| c.1).collect::<Vec<_>>(),
        [SteerOutcome::Unconfirmed(SteerUnconfirmed::Interrupted)]
    );
}

/// The check after a charge shows the steering's step after the contactor's: it
/// waits from the opening, runs from the ask against the check's limit and the
/// wait for its report, and the check is finished once both have found. The run
/// already stands where it leaves as the contactor passes, so the steering is asked
/// for on that cycle.
#[test]
fn the_check_after_a_charge_shows_the_steering_after_the_contactor() {
    use probe_robot::{CheckItem, StepState};
    let (mut robot, step, link) = at_charger();
    robot.charge_aux = Aux::Agrees {
        after_ms: CONTACTOR_CHECK_MS / 2,
    };
    let run = charge(&mut robot, &step, &link, |_, work, _| {
        work.check_contactor_after_charge();
        work.check_steering_after_charge(STEER_LIMIT_MS);
    });
    assert_eq!(run.result, Ok(()));
    let mut states: Vec<_> = robot
        .shown_checks
        .iter()
        .map(|(_, check)| {
            assert_eq!(check.steps()[1].item, CheckItem::SteerDirection);
            (
                check.steps()[0].state,
                check.steps()[1].state,
                check.finished,
            )
        })
        .collect();
    states.dedup();
    assert_eq!(
        states,
        [
            (StepState::Running, StepState::Waiting, false),
            (StepState::Passed, StepState::Running, false),
            (StepState::Passed, StepState::Passed, true),
        ]
    );
    let running = robot
        .shown_checks
        .iter()
        .find(|(_, check)| check.steps()[1].state == StepState::Running)
        .unwrap()
        .1
        .steps()[1];
    assert_eq!(
        running.limit_ms,
        u32::try_from(STEER_LIMIT_MS + STEER_REPORT_WAIT_MS).ok(),
        "asked, before the runtime takes it"
    );
    // Taken up, it shows the runtime's own clock against the runtime's bound.
    let taken: Vec<_> = robot
        .shown_checks
        .iter()
        .map(|(_, check)| check.steps()[1])
        .filter(|step| step.state == StepState::Running)
        .skip(1)
        .collect();
    assert!(!taken.is_empty(), "shown while the runtime runs it");
    for step in &taken {
        assert_eq!(step.limit_ms, u32::try_from(STEER_BOUND_MS).ok());
        assert!(step.elapsed_ms <= step.limit_ms, "{step:?}");
    }
    assert!(
        taken.windows(2).all(|w| w[0].elapsed_ms <= w[1].elapsed_ms),
        "counted on"
    );
}

/// A failed steering check reports its fault, and every finding but an unconfirmed
/// one clears the warning one before it left.
#[test]
fn a_steering_check_tells_the_safety_loop_what_it_found() {
    use probe_runtime::safety_thread::WorkFault;
    assert_eq!(
        steer_alarms(REVERSED),
        (Some(WorkFault::SteerCheckFailed), false)
    );
    assert_eq!(steer_alarms(SteerOutcome::Passed), (None, false));
    assert_eq!(
        steer_alarms(SteerOutcome::Unconfirmed(SteerUnconfirmed::NoSwitches)),
        (None, true)
    );
}

/// A charge whose task the robot left to an emergency stop, docked at the charger
/// before its contactor closed, is no longer the robot's: once the stop is reset,
/// the contactor is not closed for it and the robot does not drive out.
#[test]
fn a_charge_on_a_task_the_robot_left_closes_no_contactor() {
    let (mut robot, step, link) = at_charger();
    robot.pose = DOCKED;
    robot.left = true;
    let run = charge(&mut robot, &step, &link, |_, _, _| {});
    assert_eq!(run.powered, 0, "no charge");
    assert_eq!(run.work.stopped(), Some(ChargeStop::Person));
    assert!(robot.legs.is_empty(), "never drove");
    assert!(!robot.charge_closed);
}

/// A charge whose task the robot left while it charged stops as one people stop:
/// it charges no further, the steering is not turned to check it, and the robot
/// is left where it stands.
#[test]
fn a_charge_left_while_it_charges_stops_and_checks_no_steering() {
    let (mut robot, step, link) = at_charger();
    let run = charge(&mut robot, &step, &link, |r, work, powered| {
        work.check_steering_after_charge(STEER_LIMIT_MS);
        if powered == 10 {
            r.left = true;
        }
    });
    assert!(run.powered < FILLS_IN, "charged no further");
    assert_eq!(run.work.stopped(), Some(ChargeStop::Person));
    assert_eq!(robot.steer_asks, 0);
    assert_eq!(robot.legs.len(), 1, "in only");
    assert!(!robot.charge_closed);
}
