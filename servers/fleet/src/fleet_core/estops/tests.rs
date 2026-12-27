use super::super::tests::{announcing, core_with_world, crossing, input, on_boot, sent_to};
use super::super::{DEFAULT_TICK_DT_MS, HOLD_RESEND_EVERY_MS, Interrupt};
use super::*;
use crate::estop_latch::{EstopLatch, LatchCause, Person, StopScope};
use probe_fleet_interface::ReleaseHeld;

/// Whether `core` resumes `robot` over well more than the time it takes to see that a robot
/// holds a pause it should not.
fn resumed(core: &mut FleetCore, robot: &RobotInput) -> bool {
    (0..=3 * HOLD_RESEND_EVERY_MS / DEFAULT_TICK_DT_MS).any(|_| {
        let decision = core.begin_tick(std::slice::from_ref(robot));
        core.finish_tick();
        sent_to(&decision, robot.robot_id, &Interrupt::Resume)
    })
}

/// A robot let go of the fleet's stop stands in a pause traffic does not hold, which the
/// fleet would end as one left over. It does not before the resume; after it, that is how
/// the robot is told to go on, unless traffic has it wait.
#[test]
fn a_released_robot_is_not_resumed_as_one_left_paused() {
    let robot = Uuid::new_v4();
    let mut stands = input(robot, 0.0, 0.0, false);
    stands.paused = true;
    let mut core = core_with_world();
    core.keep_stopped(HashSet::from([robot]), HashSet::new(), false);
    assert_eq!(core.held_by(&stands), None);
    assert!(!resumed(&mut core, &stands));
    core.keep_stopped(HashSet::new(), HashSet::new(), false);
    assert!(resumed(&mut core, &stands));

    core.paused.insert(robot);
    assert_eq!(core.held_by(&stands), Some(PauseEnds::ByItself));
    assert!(!resumed(&mut core, &stands), "traffic holds it");
    assert_eq!(core.paused.len(), 1);
}

/// The pause a robot is in as the fleet stops it may end by what traffic decides meanwhile.
/// That word is not lost: the robot is told once the stop is over.
#[test]
fn a_robot_traffic_let_go_under_the_stop_is_resumed_after_it() {
    let robot = Uuid::new_v4();
    let mut stands = input(robot, 0.0, 0.0, false);
    stands.paused = true;
    let mut core = core_with_world();
    core.keep_stopped(HashSet::from([robot]), HashSet::new(), false);
    core.released.insert(robot);
    assert!(!resumed(&mut core, &stands));
    core.keep_stopped(HashSet::new(), HashSet::new(), false);
    assert!(resumed(&mut core, &stands));
}

/// A handover names the pause of a robot that stands for the fleet's stop, or it would let
/// it go. While the stored stops are not read, that is every robot that says it stands, and
/// one that has not said so is not handed over yet.
#[test]
fn a_handover_leaves_a_stopped_robot_standing() {
    let robot = Uuid::new_v4();
    let heard = |paused: bool| {
        let mut robot = announcing(on_boot(input(robot, 0.0, 0.0, true), "b1", None), "b1");
        robot.paused = paused;
        robot
    };
    let named = |core: &mut FleetCore, robot: RobotInput| -> Vec<bool> {
        let inits = core.begin_tick(&[robot]).inits;
        inits.iter().map(|init| init.paused).collect()
    };
    for unread in [false, true] {
        let mut core = core_with_world();
        core.keep_stopped(HashSet::from([robot]), HashSet::new(), unread);
        assert_eq!(named(&mut core, heard(true)), [true]);
        let mut core = core_with_world();
        core.keep_stopped(HashSet::from([robot]), HashSet::new(), unread);
        let mut silent = heard(false);
        silent.handover.heard_wall_ms = None;
        let expected: &[bool] = if unread { &[] } else { &[false] };
        assert_eq!(named(&mut core, silent), expected);
    }
    let mut core = core_with_world();
    assert_eq!(named(&mut core, heard(true)), [false]);
}

/// The history has each act with who did it, and the robot where the stop is of one.
#[test]
fn what_is_done_to_a_stop_is_recorded() {
    let robot = Uuid::new_v4();
    let person = |sub: &str, role: &str| Person {
        sub: sub.to_owned(),
        role: role.to_owned(),
    };
    let latch = EstopLatch::default();
    let operator = person("u-1", "Operator");
    let cause = LatchCause::RobotStoppedByPerson;
    let (one, _) = latch.stop(StopScope::Robot(robot), cause, operator.into());
    let cause = LatchCause::ImmediateStop {
        solution: "line".to_owned(),
    };
    let nobody = crate::estop_latch::StoppedBy::unknown();
    let (all, _) = latch.stop(StopScope::Fleet, cause, nobody);
    let admin = person("u-2", "Administrator");
    latch.release(Some(all), admin.clone()).unwrap();
    latch.release(Some(one), admin.clone()).unwrap();
    latch.resume(admin).unwrap();

    let mut core = core_with_world();
    for act in latch.take_acts() {
        core.note_stop_act(act);
    }
    let events: Vec<serde_json::Value> = core
        .take_events()
        .iter()
        .map(|event| {
            let mut event = serde_json::to_value(event).unwrap();
            event.as_object_mut().unwrap().remove("envelope");
            event
        })
        .collect();
    assert_eq!(
        events,
        [
            serde_json::json!({
                "type": "EstopEngaged", "stop_id": one, "scope": "robot", "robot_id": robot,
                "cause": "robot_stopped_by_person", "actor": "person", "by": "u-1",
                "role": "Operator",
            }),
            serde_json::json!({
                "type": "EstopEngaged", "stop_id": all, "scope": "fleet",
                "cause": "immediate_stop", "actor": "unknown",
            }),
            serde_json::json!({
                "type": "EstopReleased", "stop_id": all, "scope": "fleet",
                "by": "u-2", "role": "Administrator",
            }),
            serde_json::json!({
                "type": "EstopReleased", "stop_id": one, "scope": "robot", "robot_id": robot,
                "by": "u-2", "role": "Administrator",
            }),
            serde_json::json!({
                "type": "EstopResumed", "by": "u-2", "role": "Administrator",
            }),
        ]
    );
}

/// Let on before the fleet stopped it, with the word lost on the way, a robot is not sent
/// that word again while it is stopped, whether it takes the stop or drives on. Once the
/// stop is over it is: it does not stand short of what it was let on to.
#[test]
fn a_lost_release_is_not_sent_again_until_the_stop_is_over() {
    let (mut core, [robot, _], mut inputs) = crossing(-6.0, false);
    let release = core.releases.get_mut(&robot).unwrap();
    (release.revision, release.until) = (1, 1);
    inputs[0].release = Some(ReleaseHeld::dispatched(0));
    let stopped = HashSet::from([robot]);
    let let_on = |core: &mut FleetCore| {
        (0..3 * HOLD_RESEND_EVERY_MS / DEFAULT_TICK_DT_MS)
            .filter(|_| {
                let decision = core.begin_tick(&inputs);
                core.finish_tick();
                let mut to_it = decision.interrupts.iter().filter(|i| i.robot_id == robot);
                to_it.any(|i| matches!(i.interrupt, Interrupt::Release { .. }))
            })
            .count()
    };
    core.keep_stopped(stopped.clone(), stopped, false);
    assert_eq!(let_on(&mut core), 0);
    core.keep_stopped(HashSet::new(), HashSet::new(), false);
    assert!(let_on(&mut core) > 0);
}
