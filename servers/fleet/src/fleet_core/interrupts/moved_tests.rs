//! The work of a robot a person took over or moved: who says so, and whose it stays.

use super::super::tests::{
    core_with_world, handed_over, input, loader, steps_order, through_the_ledger, transport_order,
    transport_past_the_pickup, with_upstream,
};
use super::super::{FleetCore, Interrupt, MissionState, RobotInput, TickDecision, Uuid};
use probe_fleet_interface::{
    AboardPayload, CANCELLED, CONTRACT_VERSION, LoadAboard, PATH_DROPPED, RobotTaskEvent,
    TAKEN_OVER,
};
use probe_host_interface::HostStepKind;
use std::collections::BTreeSet;

fn ends(core: &mut FleetCore, mut input: RobotInput, task: Uuid, error: &str) -> RobotInput {
    input.task_events = vec![RobotTaskEvent::TaskFailed {
        robot_id: input.robot_id,
        task_id: task,
        attempt: core.find_task_mut(task).expect("a task").attempt(),
        error: error.to_owned(),
        door: None,
        handshake: None,
    }];
    input
}

/// `robot` on `task` at `x`, as it says that it does not stand on its route.
fn moved(robot: Uuid, task: Uuid, x: f64) -> RobotInput {
    RobotInput {
        reported_task: Some(task),
        reported_executing: Some(task),
        awaits_route: true,
        ..input(robot, x, 0.0, false)
    }
}

fn cancelled(decision: &TickDecision, task: Uuid) -> usize {
    let cancel = Interrupt::CancelTask { task_id: task };
    let out = decision.interrupts.iter();
    out.filter(|i| i.interrupt == cancel).count()
}

fn sent(decision: &TickDecision, task: Uuid) -> Vec<Uuid> {
    let out = decision.dispatches.iter();
    out.filter(|d| d.task_uuid == task)
        .map(|d| d.robot_id)
        .collect()
}

/// Told by its robot that it stands off its route, the fleet calls the drive off once and
/// sends it out again from where the robot stands, with the payload it carries: a robot
/// drives by the load its last dispatch names.
#[test]
fn a_robot_that_awaits_a_route_is_sent_out_again_from_where_it_stands() {
    let (mut core, _host, carrier, delivery) = transport_past_the_pickup();
    let at = moved(carrier, delivery, 0.0);
    let decision = core.begin_tick(std::slice::from_ref(&at));
    assert_eq!(cancelled(&decision, delivery), 1);
    core.finish_tick();
    let decision = core.begin_tick(std::slice::from_ref(&at));
    assert_eq!(cancelled(&decision, delivery), 0, "its answer is to come");
    core.finish_tick();

    let answers = ends(
        &mut core,
        input(carrier, 0.0, 0.0, true),
        delivery,
        CANCELLED,
    );
    let other = input(Uuid::new_v4(), 10.0, 0.0, true);
    let decision = core.begin_tick(&[answers, other]);
    assert_eq!(sent(&decision, delivery), [carrier]);
    let again = decision.dispatches.iter().find(|d| d.task_uuid == delivery);
    let again = &again.expect("sent out again").spec;
    assert_eq!(again.route.first().map(String::as_str), Some("A"));
    let pallet = AboardPayload::named("pallet".to_owned());
    assert_eq!(again.load, LoadAboard::Laden(vec![pallet]));
}

/// So does a drop the robot let go of before it was there: nothing of it was begun, and the
/// robot carries what it picked.
#[test]
fn a_drop_let_go_for_a_person_goes_out_again_with_the_payload_aboard() {
    let mut core = core_with_world();
    let steps = vec![(HostStepKind::Pick, "M"), (HostStepKind::Drop, "B")];
    let _host = steps_order(&mut core, "MES-DROP", steps);
    let robot = Uuid::new_v4();
    let mut at = loader(robot, 0.0);
    let drop = loop {
        let decision = core.begin_tick(std::slice::from_ref(&at));
        let sent = &decision.dispatches[0];
        core.confirm_dispatch(sent.task_uuid, robot);
        core.finish_tick();
        if sent.spec.task_type == "drop" {
            break sent.task_uuid;
        }
        at.task_events = vec![RobotTaskEvent::TaskCompleted {
            robot_id: robot,
            task_id: sent.task_uuid,
        }];
    };
    let let_go = ends(&mut core, loader(robot, 0.0), drop, TAKEN_OVER);
    let decision = core.begin_tick(&[let_go]);
    let again = decision.dispatches.iter().find(|d| d.task_uuid == drop);
    let pallet = AboardPayload::named("pallet".to_owned());
    let load = &again.expect("sent out again").spec.load;
    assert_eq!(*load, LoadAboard::Laden(vec![pallet]));
}

/// Nobody but the robot says that, and only what it says on automatic counts: off it a
/// person may still move it, and one that is not heard may have been put back since. One
/// that does not say is left as it is, wherever it stands.
#[test]
fn a_drive_is_not_called_off_for_what_the_robot_does_not_say_on_automatic() {
    type Change = fn(&mut RobotInput);
    let cases: [(&str, Change); 4] = [
        ("on manual", |i| i.automatic = false),
        ("silent", |i| i.silent = true),
        ("far off, and does not say", |i| {
            i.awaits_route = false;
            i.position = (0.0, 40.0);
            i.last_place = Some((0.0, 40.0));
        }),
        ("on nothing", |i| {
            i.reported_executing = None;
        }),
    ];
    for (case, change) in cases {
        let (mut core, _host, carrier, delivery) = transport_past_the_pickup();
        let mut at = moved(carrier, delivery, 0.0);
        change(&mut at);
        let decision = core.begin_tick(&[at]);
        assert_eq!(cancelled(&decision, delivery), 0, "{case}");
    }
}

/// A transport with its first drive out at the robot returned, and that drive.
fn on_the_way() -> (FleetCore, Uuid, Uuid) {
    let mut core = core_with_world();
    let _host = with_upstream(&mut core, "MES-TAKEN");
    let robot = Uuid::new_v4();
    let decision = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
    let drive = decision.dispatches[0].task_uuid;
    core.confirm_dispatch(drive, robot);
    core.finish_tick();
    (core, robot, drive)
}

fn by_hand(robot: Uuid, x: f64) -> RobotInput {
    RobotInput {
        automatic: false,
        ..input(robot, x, 0.0, false)
    }
}

/// A robot a person took over let its order go. That fails nothing, and no other robot gets
/// the work, the fleet started anew meanwhile or not. It goes out once the robot takes work
/// again. Work let go for no reason given failed.
#[test]
fn work_let_go_for_a_person_stays_its_robots() {
    let other = input(Uuid::new_v4(), 0.0, 0.0, true);
    for restarted in [false, true] {
        let (mut core, robot, drive) = on_the_way();
        let let_go = ends(&mut core, by_hand(robot, 5.0), drive, TAKEN_OVER);
        core.begin_tick(&[let_go]);
        core.finish_tick();
        if restarted {
            let before = std::mem::replace(&mut core, core_with_world());
            core.restore(through_the_ledger(&before, &[by_hand(robot, 5.0)]));
        }
        for _ in 0..3 {
            let decision = core.begin_tick(&[by_hand(robot, 5.0), other.clone()]);
            assert!(sent(&decision, drive).is_empty(), "restarted: {restarted}");
            core.finish_tick();
        }
        assert_eq!(core.missions()[0].state(), MissionState::Running);
        let decision = core.begin_tick(&[input(robot, 10.0, 0.0, true), other.clone()]);
        assert_eq!(sent(&decision, drive), [robot], "restarted: {restarted}");
    }
    let (mut core, robot, drive) = on_the_way();
    core.on_its_last_try();
    let let_go = ends(
        &mut core,
        input(robot, 5.0, 0.0, false),
        drive,
        PATH_DROPPED,
    );
    core.begin_tick(&[let_go]);
    core.finish_tick();
    assert_eq!(core.missions()[0].state(), MissionState::Failed);
}

/// People take the robot that let the work go off the roster, and it is not heard any more.
/// Nothing is aboard it, so another robot does the work. One that carries the payload keeps
/// it.
#[test]
fn work_kept_for_a_robot_taken_off_the_roster_goes_to_another() {
    let other = input(Uuid::new_v4(), 0.0, 0.0, true);
    let (mut core, robot, drive) = on_the_way();
    let let_go = ends(&mut core, by_hand(robot, 5.0), drive, TAKEN_OVER);
    core.begin_tick(&[let_go]);
    core.finish_tick();
    assert_eq!(core.robots_held_for().collect::<Vec<_>>(), [robot]);
    core.robot_taken_off(robot, 0);
    let decision = core.begin_tick(std::slice::from_ref(&other));
    assert_eq!(sent(&decision, drive), [other.robot_id]);

    let (mut core, _host, carrier, delivery) = transport_past_the_pickup();
    let let_go = ends(&mut core, by_hand(carrier, 10.0), delivery, TAKEN_OVER);
    core.begin_tick(&[let_go]);
    core.finish_tick();
    core.robot_taken_off(carrier, 0);
    let decision = core.begin_tick(&[other]);
    assert!(sent(&decision, delivery).is_empty());
}

/// A robot lets its order go for a person just as the fleet calls that off, and so says
/// nothing of the cancel. Work the upstream withdrew does not go out again. Work to be sent
/// round others does, once, as after the cancel it was for.
#[test]
fn work_let_go_for_a_person_as_its_cancel_is_out_goes_out_only_if_still_wanted() {
    let mut core = core_with_world();
    let host = with_upstream(&mut core, "MES-GONE");
    let robot = Uuid::new_v4();
    let free = input(robot, 0.0, 0.0, true);
    let drive = core.begin_tick(std::slice::from_ref(&free)).dispatches[0].task_uuid;
    core.confirm_dispatch(drive, robot);
    core.finish_tick();
    host.cancel("MES-GONE");
    let decision = core.begin_tick(&[input(robot, 5.0, 0.0, false)]);
    assert_eq!(cancelled(&decision, drive), 1);
    core.finish_tick();
    let let_go = ends(&mut core, by_hand(robot, 5.0), drive, TAKEN_OVER);
    core.begin_tick(&[let_go]);
    core.finish_tick();
    for _ in 0..3 {
        let decision = core.begin_tick(std::slice::from_ref(&free));
        assert!(decision.dispatches.is_empty(), "the upstream withdrew it");
        core.finish_tick();
    }
    let failed = |m: &crate::Mission| m.state() == MissionState::Failed;
    assert!(!core.missions().iter().any(failed));

    let (mut core, robot, drive) = on_the_way();
    core.reroute_cancels.insert(drive, BTreeSet::new());
    let let_go = ends(&mut core, by_hand(robot, 5.0), drive, TAKEN_OVER);
    core.begin_tick(&[let_go]);
    core.finish_tick();
    assert!(
        !core.cancel_out(drive),
        "no cancel is left for the next try"
    );
    let decision = core.begin_tick(&[input(robot, 10.0, 0.0, true)]);
    assert_eq!(sent(&decision, drive), [robot]);
}

/// A robot with work that waits for it stands beside a node, off every way it could set off
/// on. It is brought back onto the node first, as an idle one is, and then sent out.
#[test]
fn a_robot_off_the_network_is_brought_back_for_the_work_that_waits_for_it() {
    let mut core = core_with_world();
    core.submit_order(transport_order(), "MES-BESIDE")
        .expect("an order");
    let robot = Uuid::new_v4();
    let at = |x: f64, available: bool| {
        handed_over(input(robot, x, 0.0, available), CONTRACT_VERSION, &[])
    };
    let decision = core.begin_tick(&[at(0.0, true)]);
    let drive = decision.dispatches[0].task_uuid;
    core.confirm_dispatch(drive, robot);
    core.finish_tick();
    let beside = -0.8;
    let let_go = ends(&mut core, at(beside, false), drive, TAKEN_OVER);
    core.begin_tick(&[let_go]);
    core.finish_tick();
    let back = (0..100).find_map(|_| {
        let decision = core.begin_tick(&[at(beside, true)]);
        core.finish_tick();
        assert!(sent(&decision, drive).is_empty(), "off the network");
        decision.dispatches.into_iter().find(|d| d.spec.rejoin)
    });
    let back = back.expect("it is brought back");
    core.confirm_dispatch(back.task_uuid, robot);
    let mut there = at(0.0, true);
    there.task_events = vec![RobotTaskEvent::TaskCompleted {
        robot_id: robot,
        task_id: back.task_uuid,
    }];
    core.begin_tick(&[there]);
    core.finish_tick();
    let decision = core.begin_tick(&[at(0.0, true)]);
    assert_eq!(sent(&decision, drive), [robot]);
}
