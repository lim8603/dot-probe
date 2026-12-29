use super::super::tests::{
    announcing, any_robot, charge_core, charge_input, core_with_world, ending_of, ends,
    event_names, fail_handover, handshake_report, input, laden_core, link, loader, loads_sent,
    named, node, payload_facts, pinned_steps_order, refusal, roll_robot, run_dispatches,
    square_zone, standing, step_state, steps_order, transport_order, with_serial, with_upstream,
    withdrawn_mid, work_wait_core,
};
use super::super::{
    AlarmGrade, FleetCore, FleetPersistSnapshot, HandshakeFailure, HostOrderState, Interrupt,
    InterruptIntent, LOAD_TYPE_UNLISTED_CODE, LoadAboard, PayloadBusy, PayloadFacts,
    PayloadJudgement, PayloadMark, PayloadPlace, RobotInput, RouteGraph, Settlement, SitePolicy,
    TaskState, Uuid, WorkDone,
};
use crate::host_queue::QueuedHost;
use probe_fleet_interface::RobotTaskEvent;
use probe_host_interface::{
    HostEndReason, HostOrder, HostPayloadLocation, HostRejectionReason, HostSystem,
};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{Polygon, Zone};

/// A site that keeps robots where their work ended sends none to wait, and
/// a robot carrying a payload is not sent: the payload hold decides where
/// it goes. See ADR-104.
#[test]
fn a_robot_done_with_its_work_stays_on_a_staying_site_or_with_a_payload() {
    let robot = Uuid::new_v4();
    let mut core = work_wait_core();
    core.set_site_policy(SitePolicy {
        work_done: WorkDone::Stay,
        ..SitePolicy::default()
    });
    let d = core.begin_tick(&[input(robot, 20.0, 0.0, true)]);
    assert!(d.dispatches.is_empty(), "{:?}", d.dispatches);

    let mut core = work_wait_core();
    let laden = RobotInput {
        reported_load: Some(true),
        ..input(robot, 20.0, 0.0, true)
    };
    let d = core.begin_tick(&[laden]);
    assert!(d.dispatches.is_empty(), "{:?}", d.dispatches);
}

/// A robot past the pickup of an order carries its payload, as the fleet
/// judges it, though the memory of payloads left between orders says
/// nothing of it: the console reads the judgement, not the memory. With no
/// pick step people load it at the pickup, so it may be either side until
/// the next leg drives off.
#[test]
fn a_robot_past_its_pickup_is_judged_to_carry_the_payload() {
    let mut core = charge_core();
    core.submit_order(transport_order(), "MES-C").unwrap();
    let (carrier, idle) = (Uuid::new_v4(), Uuid::new_v4());
    let d1 = core.begin_tick(&[charge_input(carrier, 0.0, 0.0, true, 0.9, vec![])]);
    let pickup = d1.dispatches[0].task_uuid;
    core.confirm_dispatch(pickup, carrier);
    core.finish_tick();
    assert_ne!(
        core.payload_judgements().get(&carrier).copied(),
        Some(PayloadJudgement::Present),
        "on its way to the pickup"
    );
    core.begin_tick(&[charge_input(
        carrier,
        10.0,
        0.0,
        false,
        0.9,
        vec![
            RobotTaskEvent::TaskStarted {
                robot_id: carrier,
                task_id: pickup,
            },
            RobotTaskEvent::TaskCompleted {
                robot_id: carrier,
                task_id: pickup,
            },
        ],
    )]);
    core.finish_tick();
    assert_eq!(
        core.payload_judgements().get(&carrier),
        Some(&PayloadJudgement::Unknown),
        "standing at the pickup"
    );
    let d2 = core.begin_tick(&[charge_input(carrier, 10.0, 0.0, true, 0.9, vec![])]);
    let drop_leg = d2
        .dispatches
        .iter()
        .find(|d| d.robot_id == carrier)
        .expect("the next leg")
        .task_uuid;
    core.confirm_dispatch(drop_leg, carrier);
    core.finish_tick();
    core.begin_tick(&[charge_input(
        carrier,
        10.0,
        0.0,
        false,
        0.9,
        vec![RobotTaskEvent::TaskStarted {
            robot_id: carrier,
            task_id: drop_leg,
        }],
    )]);
    core.finish_tick();
    let judged = core.payload_judgements();
    assert_eq!(judged.get(&carrier), Some(&PayloadJudgement::Present));
    assert!(!core.remembers_payload(carrier));
    assert_eq!(judged.get(&idle), None);
    assert!(core.carrying_robots().contains(&carrier));
}

/// An order's ending marks what it left aboard for the ledger, once per
/// change and with the order: a pick-only order marks the payload aboard, a
/// move pinned to the robot marks nothing, a drop pinned to it marks it off.
#[test]
fn an_ending_order_marks_the_payload_it_left() {
    use probe_host_interface::HostStepKind::{Drop, Move};
    let robot = Uuid::new_v4();
    let (mut core, host) = laden_core(robot);
    let order = host.status_of("MES-PICK").expect("a report").order_id;
    assert_eq!(
        core.take_payload_marks(),
        [PayloadMark {
            robot,
            aboard: true,
            order: Some(order),
            slots: Vec::new(),
        }]
    );

    pinned_steps_order(&mut core, "MES-MOVE", "R-1", vec![(Move, "B")]);
    run_dispatches(&mut core, &[with_serial(loader(robot, 10.0), "R-1")]);
    assert!(
        core.take_payload_marks().is_empty(),
        "a move takes nothing off"
    );

    pinned_steps_order(&mut core, "MES-DROP", "R-1", vec![(Drop, "M")]);
    run_dispatches(&mut core, &[with_serial(loader(robot, 20.0), "R-1")]);
    let marks = core.take_payload_marks();
    assert_eq!(marks.iter().map(|m| m.aboard).collect::<Vec<_>>(), [false]);
}

/// A drop no handshake confirmed leaves the robot's load unknown: the
/// fleet's memory alone is no evidence it is empty. A person saying so is,
/// and survives a restart through the ledger.
#[test]
fn only_evidence_tells_a_robot_it_is_empty() {
    use probe_host_interface::HostStepKind::{Drop, Move, Pick};
    let mut core = core_with_world();
    let robot = Uuid::new_v4();
    steps_order(&mut core, "MES-PD", vec![(Pick, "M"), (Drop, "B")]);
    run_dispatches(&mut core, &[loader(robot, 0.0)]);
    assert!(!core.remembers_payload(robot));
    steps_order(&mut core, "MES-MV", vec![(Move, "A")]);
    let next = loads_sent(&run_dispatches(&mut core, &[loader(robot, 20.0)]));
    assert_eq!(next[0].1, LoadAboard::Unknown, "{next:?}");

    core.settle_payload(robot, false).expect("settled");
    steps_order(&mut core, "MES-MV2", vec![(Move, "B")]);
    let next = loads_sent(&run_dispatches(&mut core, &[loader(robot, 0.0)]));
    assert_eq!(next[0].1, LoadAboard::Empty, "{next:?}");

    let mut restarted = core_with_world();
    restarted.restore(FleetPersistSnapshot {
        confirmed_empty: vec![robot],
        ..FleetPersistSnapshot::default()
    });
    steps_order(&mut restarted, "MES-MV3", vec![(Move, "A")]);
    let next = loads_sent(&run_dispatches(&mut restarted, &[loader(robot, 20.0)]));
    assert_eq!(next[0].1, LoadAboard::Empty, "{next:?}");

    // Work since the person's word overtakes it, though the robot ends empty
    // as it began: the ledger is marked, or a restart reads the word back.
    core.take_payload_marks();
    steps_order(&mut core, "MES-PD2", vec![(Pick, "M"), (Drop, "B")]);
    run_dispatches(&mut core, &[loader(robot, 0.0)]);
    let marks = core.take_payload_marks();
    assert!(
        marks.iter().any(|m| m.robot == robot && !m.aboard),
        "{marks:?}"
    );
    steps_order(&mut core, "MES-MV4", vec![(Move, "A")]);
    let next = loads_sent(&run_dispatches(&mut core, &[loader(robot, 20.0)]));
    assert_eq!(next[0].1, LoadAboard::Unknown, "{next:?}");
}

/// A drop that went out, failed and goes out again may have moved the
/// payload: its robot's load is not known, though the pick before it was
/// done.
#[test]
fn a_handover_that_goes_out_again_starts_with_the_load_unknown() {
    use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
    let report = handshake_report(TransferPhase::During, PayloadHolder::Unknown);
    let (mut core, _host) = fail_handover("drop", Some(&report));
    let mission = *core.held().keys().next().expect("held");
    let robot = core.held()[&mission].robot;
    let drop = core
        .missions()
        .iter()
        .find(|m| m.id() == mission)
        .and_then(|m| m.dag().tasks().iter().find(|t| t.task_type() == "drop"))
        .expect("the drop")
        .id()
        .as_uuid();

    core.resume_held(mission.as_uuid()).expect("resumable");
    let next = core.begin_tick(&[loader(robot, 0.0)]);
    let again = next
        .dispatches
        .iter()
        .find(|d| d.task_uuid == drop)
        .expect("the drop goes out again");
    assert_eq!(again.spec.attempt, 2);
    assert_eq!(again.spec.load, LoadAboard::Unknown);
}

/// A pick or drop resumed on a person's word of where its payload is goes out with that
/// load: a robot without a load sensor leaves the dock by it. The word is of that try alone.
#[test]
fn a_handover_resumed_on_a_word_goes_out_with_the_load_it_says() {
    use crate::payload_hold::PayloadFound::{AtEquipment, OnRobot};
    use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
    let report = handshake_report(TransferPhase::During, PayloadHolder::Unknown);
    let run = |kind: &str, found| {
        let (mut core, _host) = fail_handover(kind, Some(&report));
        let mission = *core.held().keys().next().expect("held");
        let robot = core.held()[&mission].robot;
        let steps = core.missions().iter().find(|m| m.id() == mission);
        let mut steps = steps.expect("the mission").dag().tasks().iter();
        let step = steps.find(|t| t.task_type() == kind).expect("the step");
        let step = step.id().as_uuid();
        let mut loads = Vec::new();
        for (attempt, found) in [(2, Some(found)), (3, None)] {
            core.resume_from(mission.as_uuid(), found, &[])
                .expect("resumable");
            let next = core.begin_tick(&[loader(robot, 0.0)]);
            let again = next.dispatches.iter().find(|d| d.task_uuid == step);
            let again = again.expect("it goes out again");
            assert_eq!(again.spec.attempt, attempt);
            loads.push(again.spec.load.clone());
            core.confirm_dispatch(step, robot);
            core.finish_tick();
            let mut failed = loader(robot, 0.0);
            failed.task_events = vec![RobotTaskEvent::TaskFailed {
                door: None,
                robot_id: robot,
                task_id: step,
                error: "handshake failed".into(),
                handshake: Some(report.clone()),
                attempt,
            }];
            core.begin_tick(&[failed]);
            core.finish_tick();
            assert!(core.held().contains_key(&mission), "{kind} failed again");
        }
        loads
    };
    assert_eq!(
        run("pick", AtEquipment),
        [LoadAboard::Empty, LoadAboard::Unknown]
    );
    let drop = run("drop", OnRobot);
    assert!(
        matches!(drop[..], [LoadAboard::Laden(_), LoadAboard::Unknown]),
        "{drop:?}"
    );
}

/// A person settles what a robot carries while it has no work under way;
/// the caller records the act with its author, so the core marks nothing.
/// A robot with work under way is refused.
#[test]
fn a_person_settles_a_robots_payload_between_orders() {
    use probe_host_interface::HostStepKind::{Drop, Pick};
    let robot = Uuid::new_v4();
    let (mut core, _) = laden_core(robot);
    assert!(core.remembers_payload(robot));
    core.take_payload_marks();
    core.settle_payload(robot, false).expect("settled");
    assert!(!core.remembers_payload(robot));
    assert!(!core.carrying_robots().contains(&robot));
    assert!(core.take_payload_marks().is_empty());

    steps_order(&mut core, "MES-PD", vec![(Pick, "M"), (Drop, "B")]);
    let decision = core.begin_tick(&[with_serial(loader(robot, 10.0), "R-1")]);
    for d in &decision.dispatches {
        core.confirm_dispatch(d.task_uuid, d.robot_id);
    }
    core.finish_tick();
    assert!(!decision.dispatches.is_empty());
    assert_eq!(core.settle_payload(robot, true), Err(PayloadBusy::UnderWay));
}

/// The failed equipment handshake the last report for `MES-H` names.
fn equipment_failure_of(
    host: &crate::host_queue::QueuedHost,
) -> Option<probe_host_interface::HostEquipmentFailure> {
    host.status_of("MES-H").expect("a report").equipment_failure
}

/// A pick that failed with the payload still on the equipment and the robot
/// empty has nothing aboard: the order fails, the payload is at the pickup,
/// and the upstream hears which port failed, where and why. See ADR-085.
#[test]
fn a_failed_pick_that_left_the_payload_on_the_equipment_ends_the_order() {
    use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
    use probe_host_interface::{HostHandshakeCause, HostTransferPhase};
    let report = handshake_report(TransferPhase::Before, PayloadHolder::Equipment);
    let (core, host) = fail_handover("pick", Some(&report));

    assert!(core.held().is_empty(), "nothing aboard, nothing held");
    let (state, reason, place) = ending_of(&host);
    assert_eq!(state, HostOrderState::Failed);
    assert_eq!(reason, Some(HostEndReason::TaskFailed));
    assert_eq!(
        place,
        Some(HostPayloadLocation::Origin {
            target: Some("P-SRC".into())
        })
    );
    assert_eq!(
        equipment_failure_of(&host),
        Some(probe_host_interface::HostEquipmentFailure::new(
            Some("P-SRC".into()),
            HostTransferPhase::Before,
            Some(HostHandshakeCause::EquipmentDelay),
        ))
    );
}

/// A drop that failed after the transfer, the payload on the equipment and
/// the robot empty, has delivered: the order still fails, since the exchange
/// did not close and the robot may stand docked, and says the payload is at
/// the destination.
#[test]
fn a_drop_that_failed_after_the_transfer_ends_with_the_payload_delivered() {
    use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
    use probe_host_interface::HostTransferPhase;
    let report = handshake_report(TransferPhase::After, PayloadHolder::Equipment);
    let (core, host) = fail_handover("drop", Some(&report));

    assert!(core.held().is_empty());
    let (state, reason, place) = ending_of(&host);
    assert_eq!(state, HostOrderState::Failed);
    assert_eq!(reason, Some(HostEndReason::TaskFailed));
    assert_eq!(
        place,
        Some(HostPayloadLocation::Destination {
            target: Some("P-DST".into())
        })
    );
    assert_eq!(
        equipment_failure_of(&host).map(|f| (f.port, f.phase)),
        Some((Some("P-DST".into()), HostTransferPhase::After))
    );
}

/// Read loaded by the robot, the payload is aboard whichever step failed:
/// the order is held with it on the robot, and nothing ends upstream.
#[test]
fn a_failed_handover_with_the_payload_aboard_holds_it_on_the_robot() {
    use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
    for (kind, phase) in [
        ("pick", TransferPhase::After),
        ("drop", TransferPhase::Before),
    ] {
        let report = handshake_report(phase, PayloadHolder::Robot);
        let (core, host) = fail_handover(kind, Some(&report));
        let hold = core.held().values().next().expect("held");
        assert_eq!(hold.judgement, PayloadJudgement::Present, "{kind}");
        assert!(matches!(hold.place, PayloadPlace::OnRobot { .. }), "{kind}");
        assert_ne!(
            host.status_of("MES-H").map(|r| r.state),
            Some(HostOrderState::Failed),
            "{kind}"
        );
    }
}

/// A robot still naming a task that already ended, its mission held, does not
/// get the task bound to it again: the task is over, whether it completed or
/// failed, and a binding would leave the robot holding work the fleet ended.
#[test]
fn a_report_of_an_ended_task_does_not_bind_it_again() {
    let (mut core, _host) = fail_handover("drop", None);
    let mission = *core.held().keys().next().expect("held");
    let robot = core.held()[&mission].robot;
    let step = |core: &FleetCore, kind: &str| {
        core.missions()
            .iter()
            .find(|m| m.id() == mission)
            .and_then(|m| m.dag().tasks().iter().find(|t| t.task_type() == kind))
            .map(|t| (t.id().as_uuid(), t.state()))
            .expect("the step")
    };
    let (pick, picked) = step(&core, "pick");
    let (drop, dropped) = step(&core, "drop");
    assert_eq!((picked, dropped), (TaskState::Completed, TaskState::Failed));

    for task in [pick, drop] {
        assert_eq!(
            core.robot_of_task(task),
            None,
            "precondition: ended unbound"
        );
        let mut stale = loader(robot, 0.0);
        stale.reported_task = Some(task);
        core.begin_tick(&[stale]);
        core.finish_tick();
        assert_eq!(core.robot_of_task(task), None);
    }
    assert!(core.held().contains_key(&mission), "still held");
}

/// At equipment that trades no signals the robot's own finding places the
/// payload, the sensors alone saying nothing: no payload to pick ends the
/// order with it at the pickup, a drop place found taken holds it aboard, and
/// a load that disagrees after the transfer holds it unknown. See ADR-085.
#[test]
fn a_robots_own_finding_places_the_payload_where_no_signal_says() {
    use probe_fleet_interface::equipment::{HandshakeCause, PayloadHolder, TransferPhase};
    use probe_host_interface::HostHandshakeCause;
    let report = |phase, cause| HandshakeFailure {
        cause: Some(cause),
        ..handshake_report(phase, PayloadHolder::Unknown)
    };

    let absent = report(TransferPhase::Before, HandshakeCause::PayloadAbsent);
    let (core, host) = fail_handover("pick", Some(&absent));
    assert!(core.held().is_empty(), "nothing aboard, nothing held");
    let (state, _, place) = ending_of(&host);
    assert_eq!(state, HostOrderState::Failed);
    assert_eq!(
        place,
        Some(HostPayloadLocation::Origin {
            target: Some("P-SRC".into())
        })
    );
    assert_eq!(
        equipment_failure_of(&host).and_then(|f| f.cause),
        Some(HostHandshakeCause::PayloadAbsent)
    );

    let taken = report(TransferPhase::Before, HandshakeCause::PlaceOccupied);
    let (core, _host) = fail_handover("drop", Some(&taken));
    let hold = core.held().values().next().expect("held");
    assert_eq!(hold.judgement, PayloadJudgement::Present);

    for kind in ["pick", "drop"] {
        let mismatch = HandshakeFailure {
            payload: PayloadHolder::Robot,
            ..report(TransferPhase::After, HandshakeCause::LoadMismatch)
        };
        let (core, _host) = fail_handover(kind, Some(&mismatch));
        let hold = core.held().values().next().expect("held");
        assert_eq!(hold.judgement, PayloadJudgement::Unknown, "{kind}");
        assert_eq!(hold.place, PayloadPlace::Unknown, "{kind}");
    }
}

/// A held robot's frame says what its hold says of the payload, not that it
/// carries one: the held list and the robot tell one story. It still takes
/// no other work and no charge.
#[test]
fn a_held_robot_is_judged_as_its_hold_judges_the_payload() {
    use probe_fleet_interface::equipment::{HandshakeCause, PayloadHolder, TransferPhase};
    for kind in ["pick", "drop"] {
        let mismatch = HandshakeFailure {
            cause: Some(HandshakeCause::LoadMismatch),
            ..handshake_report(TransferPhase::After, PayloadHolder::Robot)
        };
        let (core, _host) = fail_handover(kind, Some(&mismatch));
        let hold = core.held().values().next().expect("held").clone();
        assert_eq!(hold.judgement, PayloadJudgement::Unknown, "{kind}");
        assert_eq!(
            core.payload_judgements().get(&hold.robot),
            Some(&PayloadJudgement::Unknown),
            "{kind}"
        );
        assert!(core.carrying_robots().contains(&hold.robot), "{kind}");
    }
}

/// A failure while the payload moved, sensors that do not say, or no report
/// at all leave the payload's place unknown: the order is held for a person.
#[test]
fn a_failed_handover_the_sensors_cannot_place_is_held_unknown() {
    use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
    let reports = [
        Some(handshake_report(
            TransferPhase::During,
            PayloadHolder::Equipment,
        )),
        Some(handshake_report(
            TransferPhase::During,
            PayloadHolder::Robot,
        )),
        Some(handshake_report(
            TransferPhase::Before,
            PayloadHolder::Unknown,
        )),
        None,
    ];
    for kind in ["pick", "drop"] {
        for report in &reports {
            let (core, _host) = fail_handover(kind, report.as_ref());
            let hold = core.held().values().next().expect("held");
            assert_eq!(
                hold.judgement,
                PayloadJudgement::Unknown,
                "{kind} {report:?}"
            );
            assert_eq!(hold.place, PayloadPlace::Unknown, "{kind} {report:?}");
        }
    }
}

/// A payload the robot reads aboard does not resume its failed step by
/// itself: the step would run again, a pick into the equipment with the load
/// aboard, so the default site still waits for a person.
#[test]
fn a_reported_payload_aboard_still_waits_for_a_person_to_resume() {
    use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
    let report = handshake_report(TransferPhase::After, PayloadHolder::Robot);
    let (mut core, _host) = fail_handover("pick", Some(&report));
    let robot = core.held().values().next().expect("held").robot;
    for _ in 0..3 {
        core.begin_tick(&[loader(robot, 0.0)]);
        core.finish_tick();
    }
    assert_eq!(core.held().len(), 1, "still held");
}

/// A handshake that failed while the payload moved says nothing of where it
/// is: the hold stays not knowing, for a person.
#[test]
fn a_failure_mid_transfer_after_the_cancel_keeps_the_hold_not_knowing() {
    use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
    let (mut core, _host, robot, drop) = withdrawn_mid("drop");

    ends(
        &mut core,
        robot,
        vec![RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: drop,
            error: probe_fleet_interface::HANDSHAKE.into(),
            handshake: Some(handshake_report(
                TransferPhase::During,
                PayloadHolder::Unknown,
            )),
            attempt: 0,
        }],
    );

    let hold = core.held().values().next().expect("still held");
    assert_eq!(hold.place, PayloadPlace::Unknown);
    assert_eq!(step_state(&core, drop), TaskState::Cancelled);
}

/// A robot that took the cancel and stopped, as one that never refuses
/// does, leaves the hold as it was.
#[test]
fn a_robot_that_took_the_cancel_leaves_the_hold_as_it_was() {
    let (mut core, _host, robot, pick) = withdrawn_mid("pick");

    ends(
        &mut core,
        robot,
        vec![RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: pick,
            error: probe_fleet_interface::CANCELLED.into(),
            handshake: None,
            attempt: 0,
        }],
    );

    let hold = core.held().values().next().expect("still held");
    assert_eq!(hold.place, PayloadPlace::Unknown);
    assert_eq!(step_state(&core, pick), TaskState::Cancelled);
}

/// A held robot's payload is settled on its hold, not on the robot. A
/// person settling the hold says the payload is off the robot, and the
/// ledger hears it with the order.
#[test]
fn a_settled_hold_marks_the_robot_empty() {
    let (mut core, _host, robot, _drop) = withdrawn_mid("drop");
    core.take_payload_marks();
    assert_eq!(core.settle_payload(robot, true), Err(PayloadBusy::Held));
    let mission = *core.held().keys().next().expect("held");
    let order = core.order_of_mission(mission.as_uuid()).expect("an order");
    core.settle_held(mission.as_uuid(), &Settlement::ReturnedToOrigin)
        .expect("settled");
    assert_eq!(
        core.take_payload_marks().last(),
        Some(&PayloadMark {
            robot,
            aboard: false,
            order: Some(order),
            slots: Vec::new(),
        })
    );
    assert!(!core.carrying_robots().contains(&robot));
}

/// A transport is taken only when a robot carries its payload, and its work
/// goes to that robot, passing over a nearer one whose slot does not take it.
#[test]
fn a_transport_goes_only_to_a_robot_that_carries_its_payload() {
    let mut core = core_with_world();
    core.set_payload_facts(payload_facts());
    let host = with_upstream(&mut core, "MES-PALLET");
    core.begin_tick(&[roll_robot(0.0)]);
    assert_eq!(
        refusal(&host, "MES-PALLET"),
        HostRejectionReason::NoCapableRobot
    );

    let mut core = core_with_world();
    core.set_payload_facts(payload_facts());
    let _host = with_upstream(&mut core, "MES-PALLET");
    let (near, far) = (roll_robot(0.0), any_robot(19.0));
    let carrier = far.robot_id;
    let robots = [near, far];
    let mut decision = core.begin_tick(&robots);
    for _ in 0..3 {
        if !decision.dispatches.is_empty() {
            break;
        }
        core.finish_tick();
        decision = core.begin_tick(&robots);
    }
    assert!(!decision.dispatches.is_empty(), "the work went out");
    assert!(decision.dispatches.iter().all(|d| d.robot_id == carrier));
}

/// `robot` having announced that it handles `loads`, or nothing of which.
fn listing(robot: RobotInput, loads: Option<&[&str]>) -> RobotInput {
    let mut robot = announcing(robot, "b1");
    robot.handover.report.boot_id = Some("b1".into());
    robot.handover.report.handover_boot_id = Some("b1".into());
    let loads = loads.map(|loads| loads.iter().map(|load| (*load).to_owned()).collect());
    let announce = robot.handover.announce.as_mut();
    announce.expect("announced").load_types = loads;
    robot
}

/// A robot that lists the loads it handles is given no work with another, whatever its model
/// takes by the roster: the work passes over it, and its alarm names the payload left out.
/// Its list put right, the alarm goes.
#[test]
fn work_with_a_load_the_robot_does_not_list_goes_to_another() {
    for (loads, takes_it) in [
        (Some(&["roll"][..]), false),
        (Some(&["roll", "pallet"][..]), true),
        (None, true),
    ] {
        let mut core = core_with_world();
        core.set_payload_facts(payload_facts());
        let _host = with_upstream(&mut core, "MES-PALLET");
        let near = listing(any_robot(0.0), loads);
        let far = named("R-FAR", 19.0);
        let (near_id, far_id) = (near.robot_id, far.robot_id);
        let robots = [near, far];
        let mut went = None;
        for _ in 0..4 {
            let decision = core.begin_tick(&robots);
            went = went.or(decision.dispatches.first().map(|d| d.robot_id));
            core.finish_tick();
        }
        let whose = if takes_it { near_id } else { far_id };
        assert_eq!(went, Some(whose), "{loads:?}");
        let alarm = standing(&core, LOAD_TYPE_UNLISTED_CODE, near_id);
        assert_eq!(alarm.is_none(), takes_it, "{loads:?}");
        if let Some(alarm) = alarm {
            assert_eq!(alarm.grade, AlarmGrade::Warning);
            assert_eq!(alarm.params["payloads"], "pallet");
            assert_eq!(alarm.params["listed"], "roll");
        }

        let [near, far] = robots;
        core.begin_tick(&[listing(near, Some(&["pallet", "roll"])), far]);
        assert!(standing(&core, LOAD_TYPE_UNLISTED_CODE, near_id).is_none());
    }
}

/// An order that names the robot does not go to it either: it would drive to the port and
/// refuse the pick there. A payload no solution declares is held to the list as well.
#[test]
fn an_order_for_a_robot_that_does_not_list_its_load_waits() {
    for facts in [payload_facts(), PayloadFacts::default()] {
        for (loads, goes) in [(&["roll"][..], false), (&["pallet"][..], true)] {
            let mut core = core_with_world();
            core.set_payload_facts(facts.clone());
            let host = QueuedHost::new("order-sim", HostSystem::Simulator);
            core.set_host(Box::new(host.clone()));
            let order = HostOrder::new("MES-PALLET", "M", "B", "pallet");
            host.submit(order.pinned_to(Some("R-ANY".to_owned())));
            let robot = listing(any_robot(0.0), Some(loads));
            let mut sent = 0;
            for _ in 0..4 {
                sent += core
                    .begin_tick(std::slice::from_ref(&robot))
                    .dispatches
                    .len();
                core.finish_tick();
            }
            assert_eq!(sent > 0, goes, "{loads:?}");
        }
    }
}

/// Zones whose edges meet where a robot crosses are entered together: it
/// asks for each and goes only once all are granted.
#[test]
fn zones_entered_at_one_point_are_all_asked_for() {
    let graph = RouteGraph::from_nodes_and_links(
        vec![node("A", 0.0, 0.0), node("B", 10.0, 0.0)],
        &[link("AB", "A", "B")],
    );
    let core = || {
        FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(
            graph.clone(),
            vec![square_zone("Za", 4.0, 6.0), square_zone("Zb", 4.0, 8.0)],
        )
    };
    let (robot, holder) = (Uuid::new_v4(), Uuid::new_v4());
    let paused = |verdicts: &[InterruptIntent]| {
        verdicts
            .iter()
            .any(|v| v.robot_id == robot && matches!(v.interrupt, Interrupt::Pause))
    };

    let mut held = core();
    held.routes.insert(robot, vec!["A".into(), "B".into()]);
    let verdicts = held.gate_traffic(&[
        input(robot, 0.0, 0.0, false),
        input(holder, 7.0, 0.0, false),
    ]);
    assert!(paused(&verdicts), "Zb, entered with Za, is held");

    let mut free = core();
    free.routes.insert(robot, vec!["A".into(), "B".into()]);
    let verdicts = free.gate_traffic(&[input(robot, 0.0, 0.0, false)]);
    assert!(!paused(&verdicts), "both free: it goes");
    let granted: Vec<&str> = event_names(&free)
        .into_iter()
        .filter(|name| *name == "ZoneEntryGranted")
        .collect();
    assert_eq!(granted.len(), 2, "one grant recorded per zone");
}

/// A robot held back keeps none of the zones it was granted with the rest:
/// left reserved, one would stop the robot standing in the other zone from
/// leaving through it, every tick alike.
#[test]
fn a_robot_held_back_does_not_keep_the_zones_it_was_granted() {
    let rect = |id: &str, y0: f64, y1: f64| Zone {
        polygon: Polygon::new(vec![[2.0, y0], [8.0, y0], [8.0, y1], [2.0, y1]]),
        ..square_zone(id, 0.0, 0.0)
    };
    // U = [2, 8] × [-2, 2] and V = [2, 8] × [0, 4] overlap along y ∈ [0, 2].
    let graph = RouteGraph::from_nodes_and_links(
        vec![
            node("A0", 0.0, 1.0),
            node("X", 4.0, 1.0),
            node("A2", 6.0, 1.0),
            node("B0", 4.0, -1.0),
            node("B2", 4.0, 3.0),
        ],
        &[
            link("A0X", "A0", "X"),
            link("XA2", "X", "A2"),
            link("B0X", "B0", "X"),
            link("XB2", "X", "B2"),
        ],
    );
    let mut core = FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, vec![rect("U", -2.0, 2.0), rect("V", 0.0, 4.0)]);
    // A, outside both, enters U and V at once at x = 2; B stands in U and
    // leaves up through V. A comes first.
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    core.routes
        .insert(a, vec!["A0".into(), "X".into(), "A2".into()]);
    core.routes
        .insert(b, vec!["B0".into(), "X".into(), "B2".into()]);
    let inputs = [input(a, 0.0, 1.0, false), input(b, 4.0, -1.0, false)];
    let paused = |verdicts: &[InterruptIntent], robot: Uuid| {
        verdicts
            .iter()
            .any(|v| v.robot_id == robot && matches!(v.interrupt, Interrupt::Pause))
    };

    let first = core.gate_traffic(&inputs);
    assert!(paused(&first, a), "U is B's: A waits");
    assert!(!paused(&first, b), "V is free once A keeps none of it");
    core.gate_traffic(&inputs);
    assert!(!core.paused.contains(&b), "and so on every tick");
    assert!(core.paused.contains(&a));
}

/// An order that only picks up ends with its payload on the robot, and the
/// fleet keeps that: the robot does not leave for a charger with it, and
/// work no one pinned to it goes to an empty robot.
#[test]
fn a_pick_only_order_leaves_its_payload_on_the_robot() {
    use probe_host_interface::HostStepKind::Pick;
    let robot = Uuid::new_v4();
    let (mut core, host) = laden_core(robot);
    let report = host.status_of("MES-PICK").expect("a report");
    assert_eq!(report.state, HostOrderState::Completed);
    assert_eq!(
        report.payload_location,
        Some(HostPayloadLocation::OnRobot { robot_id: robot })
    );
    assert!(core.carrying_robots().contains(&robot));

    let empty = Uuid::new_v4();
    steps_order(&mut core, "MES-NEXT", vec![(Pick, "B")]);
    let decision = core.begin_tick(&[with_serial(loader(robot, 10.0), "R-1"), loader(empty, 0.0)]);
    assert_eq!(decision.dispatches.len(), 1);
    assert_eq!(decision.dispatches[0].robot_id, empty);
}

/// A drop pinned to the laden robot takes its payload off: the order ends
/// with the payload at the drop, and the robot takes any work again.
#[test]
fn a_drop_order_pinned_to_the_laden_robot_takes_the_payload_off() {
    use probe_host_interface::HostStepKind::{Drop, Pick};
    let robot = Uuid::new_v4();
    let (mut core, _) = laden_core(robot);
    let host = pinned_steps_order(&mut core, "MES-DROP", "R-1", vec![(Drop, "B")]);
    let sent = run_dispatches(&mut core, &[with_serial(loader(robot, 10.0), "R-1")]);
    assert!(sent.iter().any(|d| d.spec.task_type == "drop"), "{sent:?}");
    let report = host.status_of("MES-DROP").expect("a report");
    assert_eq!(report.state, HostOrderState::Completed);
    assert_eq!(
        report.payload_location,
        Some(HostPayloadLocation::Destination {
            target: Some("B".into())
        })
    );
    assert!(!core.carrying_robots().contains(&robot));

    steps_order(&mut core, "MES-AGAIN", vec![(Pick, "M")]);
    let decision = core.begin_tick(&[with_serial(loader(robot, 20.0), "R-1")]);
    assert_eq!(
        decision.dispatches.len(),
        1,
        "empty again, it takes any work"
    );
}

/// A robot carrying a payload goes where the order pinned to it says,
/// payload aboard: moving does not take the payload off.
#[test]
fn a_laden_robot_moves_with_its_payload_when_pinned() {
    use probe_host_interface::HostStepKind::Move;
    let robot = Uuid::new_v4();
    let (mut core, _) = laden_core(robot);
    pinned_steps_order(&mut core, "MES-MOVE", "R-1", vec![(Move, "B")]);
    let sent = run_dispatches(&mut core, &[with_serial(loader(robot, 10.0), "R-1")]);
    assert_eq!(sent.len(), 1);
    assert!(core.carrying_robots().contains(&robot), "still aboard");
}

/// Short of charge, a robot carrying a payload is sent to put it down and
/// nowhere else, whether the fleet remembers the payload or only the order says
/// it: it cannot charge with it aboard. A move that leaves it aboard waits.
#[test]
fn a_laden_robot_short_of_charge_is_sent_only_to_put_its_payload_down() {
    use probe_host_interface::HostStepKind::{Drop, Move};
    for soc in [f64::NAN, 0.2] {
        for (kind, remembered, goes) in
            [(Drop, true, true), (Drop, false, true), (Move, true, false)]
        {
            let robot = Uuid::new_v4();
            let (core, _) = laden_core(robot);
            let mut core = core
                .with_charger(Box::new(probe_charger::StubCharger::new(
                    "dock",
                    (0.0, 0.0),
                    7_000.0,
                )))
                .with_energy_policy(0.3, 0.9);
            if !remembered {
                core.laden.remove(&robot);
            }
            pinned_steps_order(&mut core, "MES-NEXT", "R-1", vec![(kind, "B")]);
            let short = RobotInput {
                battery: soc,
                battery_said: soc.is_finite(),
                ..with_serial(loader(robot, 10.0), "R-1")
            };
            let mut sent = 0;
            for _ in 0..3 {
                sent += core
                    .begin_tick(std::slice::from_ref(&short))
                    .dispatches
                    .len();
                core.finish_tick();
            }
            assert_eq!(sent > 0, goes, "{soc} {kind:?} remembered: {remembered}");
        }
    }
}

/// A drop that fails on its way holds the payload on the robot for a
/// person, rather than ending as if nothing was aboard; once a person
/// settles it the robot is empty.
#[test]
fn a_drop_failing_on_its_way_is_held_with_the_payload_aboard() {
    use probe_host_interface::HostStepKind::Drop;
    let robot = Uuid::new_v4();
    let (mut core, _) = laden_core(robot);
    pinned_steps_order(&mut core, "MES-DROP", "R-1", vec![(Drop, "B")]);
    let decision = core.begin_tick(&[with_serial(loader(robot, 10.0), "R-1")]);
    let leg = decision.dispatches[0].task_uuid;
    core.confirm_dispatch(leg, robot);
    core.finish_tick();
    let mut failed = with_serial(loader(robot, 12.0), "R-1");
    failed.task_events = vec![RobotTaskEvent::TaskFailed {
        door: None,
        robot_id: robot,
        task_id: leg,
        error: "blocked".into(),
        handshake: None,
        attempt: 0,
    }];
    core.begin_tick(&[failed]);
    core.finish_tick();
    let (mission, hold) = core.held().iter().next().expect("held");
    assert_eq!(hold.place, PayloadPlace::OnRobot { robot });
    let mission = mission.as_uuid();

    core.settle_held(mission, &Settlement::ReturnedToOrigin)
        .expect("settled");
    assert!(!core.carrying_robots().contains(&robot));
}
