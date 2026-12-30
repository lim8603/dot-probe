use super::super::tests::off_at;
use super::super::tests::{
    back_without, driving, event_names, held_for_want_of_a_route, holds_when_withdrawn, link, node,
    released_over, routes_judged, square_zone, with_upstream, x_of,
};
use super::super::tests::{
    cleared, clocked, comms_lost_alarm, core_at_port, core_with_service_points, core_with_world,
    declare_pallet, dispatched_to, ending_of, ends, equipment_port, fail_handover, full_fidelity,
    handed_over, handshake_report, held_transport, held_transport_in, input, loader, move_to,
    named_robot, nav_mission_to, order_alarm_on, order_naming_a_robot, order_state, pinned, report,
    rf_loader, run_dispatches, sent_to, silent, standing, step_state, steps_order, stop_sent,
    takes_new_work, task_mismatch, through_the_ledger, tick, transport_order,
    transport_past_the_pickup, with_serial, withdrawn_mid, withdrawn_mid_step,
};
use super::super::{
    AlarmGrade, AlarmOrigin, AlarmRecovery, BTreeSet, CONTRACT_VERSION, CancelKind,
    DEFAULT_TICK_DT_MS, ENDED_TASK_GRACE_MS, EndReason, EvidenceGrade, ExceptionReport, FleetCore,
    HANDSHAKE_STOP_FALLBACK_MS, HANDSHAKE_STOP_MARGIN_MS, HOLD_RESEND_EVERY_MS, HeldOnStop,
    HeldOutcome, HoldError, HostOrderState, Interrupt, LONG_WAIT_AFTER_MS, MissionId, OrderSource,
    OrderState, ParkMove, PayloadJudgement, PayloadPlace, ProbeEvent, ProtocolExecutor,
    RobotFaultState, RobotInput, STOP_WAITING_CODE, Settlement, SitePolicy, TaskBinding, TaskState,
    UNREADABLE_ORDERS_CODE, UTC_OFFSET_MISMATCH_CODE, Uuid, order_alarm,
};
use super::super::{InterruptIntent, RouteGraph};
use probe_fleet_interface::ReleaseHeld;
use probe_fleet_interface::RobotTaskEvent;
use probe_fleet_interface::capability;
use probe_host_interface::{HostEndReason, HostPayloadLocation, HostSystem};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;

/// The robot may be carrying the load, so its mission is not handed to a
/// robot that is still heard from.
#[test]
fn a_robot_that_goes_silent_keeps_the_work_it_holds() {
    let mut core = core_with_world();
    let (mission, task) = nav_mission_to("B");
    core.submit_mission(mission).unwrap();
    let holder = Uuid::new_v4();
    let spare = Uuid::new_v4();
    let decision = core.begin_tick(&[input(holder, 5.0, 0.0, true)]);
    assert_eq!(decision.dispatches.len(), 1);

    for _ in 0..3 {
        let mut quiet = silent(holder);
        quiet.reported_task = Some(task);
        let decision = core.begin_tick(&[quiet, input(spare, 5.0, 0.0, true)]);
        assert!(
            decision.dispatches.is_empty(),
            "the spare robot gets nothing"
        );
    }
    assert_eq!(core.robot_of_task(task), Some(holder));
    assert!(comms_lost_alarm(&core, holder).is_some());
}

/// A stop that waits on a held mission alone, on a site that has it wait for
/// held missions, stands with that mission counted and says a person ends
/// it: three zero counts and "it goes on once they end" would say nothing
/// holds the stop. It clears once the mission is settled.
#[test]
fn a_stop_waiting_long_on_a_held_mission_counts_it() {
    let (mut core, _host, _carrier, mission) = held_transport();
    core.set_site_policy(SitePolicy {
        on_stop: HeldOnStop::Wait,
        ..SitePolicy::default()
    });
    core.begin_stop(false);
    core.judge_long_waits();
    core.clock.advance(LONG_WAIT_AFTER_MS).unwrap();
    core.judge_long_waits();
    let alarm = core
        .active_alarms()
        .find(|a| a.code.as_str() == STOP_WAITING_CODE)
        .cloned()
        .expect("waited long");
    assert_eq!(alarm.params.get("held"), Some(&"1".to_owned()));
    assert!(
        alarm.message.contains("a person settles"),
        "{}",
        alarm.message
    );
    core.settle_held(mission, &Settlement::Unknown).unwrap();
    core.judge_long_waits();
    assert!(
        core.active_alarms()
            .all(|a| a.code.as_str() != STOP_WAITING_CODE),
        "settled"
    );
}

/// Done-when, negative 2 — at the pickup, before the delivery leg moved: the payload
/// may be either side, and the robot is locked all the same.
#[test]
fn a_failure_at_the_pickup_holds_with_the_payload_unknown() {
    let (mut core, _host, carrier, delivery) = transport_past_the_pickup();
    report(
        &mut core,
        carrier,
        vec![RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: carrier,
            task_id: delivery,
            error: "refused".into(),
            handshake: None,
            attempt: 0,
        }],
    );
    let hold = core.held().values().next().expect("held");
    assert_eq!(hold.judgement, PayloadJudgement::Unknown);
    assert!(!takes_new_work(&mut core, carrier));
}

/// A quarantined order is held apart for a person even with no robot bound
/// and nothing aboard: nothing of it is assigned until it is resumed.
#[test]
fn a_quarantined_order_waits_for_a_person_then_runs() {
    let mut core = core_with_world();
    let order = transport_order();
    let order_id = order.id().as_uuid();
    core.submit_order(order, "MES-Q").unwrap();

    assert_eq!(core.quarantine_order(order_id).0, 1);
    let hold = core.held().values().next().expect("held");
    assert_eq!(hold.cause, EndReason::RestartSuspect);
    assert!(hold.robot.is_nil(), "no robot was bound");
    let robot = Uuid::new_v4();
    assert!(
        core.begin_tick(&[input(robot, 0.0, 0.0, true)])
            .dispatches
            .is_empty(),
        "nothing is assigned while it is held"
    );
    core.finish_tick();
    assert_eq!(core.quarantine_order(order_id).0, 0, "held once");

    let mission = core.held().keys().next().expect("held").as_uuid();
    core.resume_held(mission).expect("resume");
    assert!(core.held().is_empty());
    assert!(
        !core
            .begin_tick(&[input(robot, 0.0, 0.0, true)])
            .dispatches
            .is_empty(),
        "a person resumed it"
    );
}

/// A failure while emergency-stopped says so.
#[test]
fn an_emergency_stop_is_the_cause_of_its_hold() {
    let (mut core, _host, carrier, delivery) = transport_past_the_pickup();
    let mut stopped = input(carrier, 20.0, 0.0, false);
    stopped.reported_fault = RobotFaultState::EmergencyStop;
    stopped.task_events = vec![
        RobotTaskEvent::TaskStarted {
            robot_id: carrier,
            task_id: delivery,
        },
        RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: carrier,
            task_id: delivery,
            error: "emergency stop".into(),
            handshake: None,
            attempt: 0,
        },
    ];
    core.begin_tick(&[stopped]);
    core.finish_tick();
    assert_eq!(
        core.held().values().next().map(|h| h.cause),
        Some(EndReason::EmergencyStop)
    );
}

/// A robot's own word that an emergency stop ended its task is the cause, whatever
/// its state says by then: the stop may have been released while the robot was out
/// of reach, or stand under an alarm the state reads as a fault.
#[test]
fn a_robots_word_that_an_emergency_stop_ended_its_task_is_the_cause() {
    let cause = |error: &str, fault| {
        let (mut core, _host, carrier, delivery) = transport_past_the_pickup();
        let mut ended = input(carrier, 20.0, 0.0, false);
        ended.reported_fault = fault;
        ended.task_events = vec![
            RobotTaskEvent::TaskStarted {
                robot_id: carrier,
                task_id: delivery,
            },
            RobotTaskEvent::TaskFailed {
                door: None,
                robot_id: carrier,
                task_id: delivery,
                error: error.into(),
                handshake: None,
                attempt: 0,
            },
        ];
        core.begin_tick(&[ended]);
        core.finish_tick();
        core.held().values().next().map(|h| h.cause)
    };
    for fault in [RobotFaultState::None, RobotFaultState::Fault] {
        let stopped = cause(probe_fleet_interface::EMERGENCY_STOP, fault);
        assert_eq!(stopped, Some(EndReason::EmergencyStop), "{fault:?}");
        let failed = cause("path_failed", fault);
        assert_eq!(failed, Some(EndReason::TaskFailed), "{fault:?}");
    }
}

/// The upstream withdrawing an order its robot is carrying: the robot stops
/// and the order is held open. Withdrawn again while held, it stays so, its
/// alarm up and its robot given nothing: the payload is aboard, and somebody is
/// to say where it goes. Once a person has, it ends as withdrawn.
#[test]
fn an_upstream_withdrawal_while_carrying_holds_the_order_open() {
    let (mut core, host, carrier, delivery) = transport_past_the_pickup();
    holds_when_withdrawn(&mut core);
    report(
        &mut core,
        carrier,
        vec![RobotTaskEvent::TaskStarted {
            robot_id: carrier,
            task_id: delivery,
        }],
    );
    host.cancel("MES-H");
    let decision = report(&mut core, carrier, Vec::new());
    assert!(decision.interrupts.iter().any(|i| i.robot_id == carrier
        && matches!(i.interrupt, Interrupt::CancelTask { task_id } if task_id == delivery)));
    let hold = core.held().values().next().expect("held");
    assert_eq!(hold.cause, EndReason::UpstreamCancel);
    assert_eq!(
        hold.outcome,
        HeldOutcome::Cancelled {
            stage: CancelKind::InFlight
        }
    );
    assert_eq!(order_state(&core, "MES-H"), OrderState::Processing);

    host.cancel("MES-H");
    for _ in 0..3 {
        report(&mut core, carrier, Vec::new());
    }
    assert_eq!(order_state(&core, "MES-H"), OrderState::Processing);
    let mission = core.held().keys().next().expect("held").as_uuid();
    assert!(order_alarm_on(&core, order_alarm::HELD_CODE, mission).is_some());
    assert!(!takes_new_work(&mut core, carrier));

    core.settle_held(mission, &Settlement::ReturnedToOrigin)
        .expect("held");
    assert!(core.held().is_empty());
    let (state, reason, _) = ending_of(&host);
    assert_eq!(state, HostOrderState::Cancelled);
    assert_eq!(reason, Some(HostEndReason::UpstreamCancel));
    assert!(takes_new_work(&mut core, carrier));
}

/// Resumed, the same robot carries on from the leg that stopped.
#[test]
fn a_resumed_order_carries_on_with_the_same_robot() {
    let (mut core, _host, carrier, order) = held_transport();
    assert_eq!(core.resume_held(order), Ok(carrier));
    assert!(core.held().is_empty());
    let other = Uuid::new_v4();
    let decision = core.begin_tick(&[
        input(other, 20.0, 0.0, true),
        input(carrier, 20.0, 0.0, true),
    ]);
    assert_eq!(decision.dispatches.len(), 1);
    assert_eq!(decision.dispatches[0].robot_id, carrier);
    assert_eq!(core.resume_held(order), Err(HoldError::NotHeld));
}

/// A withdrawn order is not wanted any more: it is settled, not resumed.
#[test]
fn a_withdrawn_held_order_cannot_be_resumed() {
    let (mut core, host, carrier, delivery) = transport_past_the_pickup();
    holds_when_withdrawn(&mut core);
    report(
        &mut core,
        carrier,
        vec![RobotTaskEvent::TaskStarted {
            robot_id: carrier,
            task_id: delivery,
        }],
    );
    host.cancel("MES-H");
    report(&mut core, carrier, Vec::new());
    let order = core.held().keys().next().expect("held").as_uuid();
    assert_eq!(core.resume_held(order), Err(HoldError::NotResumable));

    assert_eq!(
        core.settle_held(order, &Settlement::Unknown),
        Ok(PayloadPlace::Unknown)
    );
    assert_eq!(order_state(&core, "MES-H"), OrderState::Cancelled);
    assert_eq!(
        ending_of(&host),
        (
            HostOrderState::Cancelled,
            Some(HostEndReason::UpstreamCancel),
            Some(HostPayloadLocation::Unknown)
        )
    );
}

/// The redirected robot is dispatched to `node`, arrives, and the tick ends.
fn drive_redirect(core: &mut FleetCore, carrier: Uuid, node: &str) {
    let decision = core.begin_tick(&[input(carrier, 10.0, 0.0, true)]);
    assert_eq!(decision.dispatches.len(), 1, "the robot is sent on");
    let leg = &decision.dispatches[0];
    assert_eq!(leg.robot_id, carrier);
    assert_eq!(leg.spec.target.as_ref().map(TaskBinding::place), Some(node));
    let task_id = leg.task_uuid;
    core.confirm_dispatch(task_id, carrier);
    core.finish_tick();
    report(
        core,
        carrier,
        vec![
            RobotTaskEvent::TaskStarted {
                robot_id: carrier,
                task_id,
            },
            RobotTaskEvent::TaskCompleted {
                robot_id: carrier,
                task_id,
            },
        ],
    );
}

/// Sent on elsewhere, the same robot drives there; on arrival the order ends
/// as it would have when it was held, with the payload at that place, and the
/// robot is free.
#[test]
fn a_held_mission_sent_elsewhere_ends_its_order_there() {
    let (mut core, host, carrier, mission) = held_transport();
    assert!(core.held_missions()[0].can_redirect);
    assert_eq!(
        core.redirect_held(mission, "A", Some("user-7"), &[]),
        Ok(carrier)
    );
    assert!(core.held().is_empty(), "under way again");
    let shown = core.redirect_of(carrier).expect("the robot carries it out");
    assert_eq!(
        (shown.place.as_str(), shown.by.as_deref()),
        ("A", Some("user-7"))
    );
    assert!(
        host.status_of("MES-H")
            .is_none_or(|r| r.state == HostOrderState::Processing)
    );

    drive_redirect(&mut core, carrier, "A");
    assert_eq!(order_state(&core, "MES-H"), OrderState::Failed);
    assert_eq!(
        ending_of(&host),
        (
            HostOrderState::Failed,
            Some(HostEndReason::TaskFailed),
            Some(HostPayloadLocation::Named { place: "A".into() })
        )
    );
    assert!(core.redirects.is_empty());
    assert!(
        core.redirect_of(carrier).is_none(),
        "nothing to show once there"
    );
    assert!(takes_new_work(&mut core, carrier), "the robot is free");
}

/// A held mission ends only where a person settles it: a cancel aimed at it
/// is refused, and the hold, its order and its locked robot stand.
#[test]
fn a_held_mission_is_not_cancelled_past_its_hold() {
    let (mut core, host, carrier, mission) = held_transport();
    assert_eq!(
        core.cancel_mission(mission),
        Err(crate::FleetDomainError::MissionHeld(MissionId::from_uuid(
            mission
        )))
    );
    assert_eq!(core.held().len(), 1, "the hold stands");
    assert!(!order_state(&core, "MES-H").is_terminal(), "its order open");
    assert!(!takes_new_work(&mut core, carrier), "its robot locked");

    assert_eq!(
        core.settle_held(mission, &Settlement::Unknown),
        Ok(PayloadPlace::Unknown)
    );
    assert!(core.held().is_empty());
    assert_eq!(order_state(&core, "MES-H"), OrderState::Failed);
    assert_eq!(ending_of(&host).0, HostOrderState::Failed);
}

/// A failure a robot reports for work already over is no cause of anything:
/// nothing would read it or take it away.
#[test]
fn a_late_failure_of_settled_work_notes_no_cause() {
    let (mut core, _host, carrier, delivery) = transport_past_the_pickup();
    let failed = |robot: Uuid, task: Uuid| RobotTaskEvent::TaskFailed {
        door: None,
        robot_id: robot,
        task_id: task,
        error: "blocked".into(),
        handshake: None,
        attempt: 0,
    };
    report(&mut core, carrier, vec![failed(carrier, delivery)]);
    let mission = core.held().keys().next().expect("held").as_uuid();
    core.settle_held(mission, &Settlement::Unknown).unwrap();

    report(&mut core, carrier, vec![failed(carrier, delivery)]);
    assert!(!core.failure_causes.contains_key(&delivery));
}

/// A resumed mission plans its legs afresh: the links its earlier run kept
/// off, for a door or a switched-off link, are not kept off again.
#[test]
fn a_resumed_mission_keeps_off_no_link_its_earlier_run_did() {
    let (mut core, _host, carrier, mission) = held_transport();
    let delivery = core
        .missions()
        .iter()
        .find(|m| m.id() == MissionId::from_uuid(mission))
        .and_then(|m| m.dag().tasks().last())
        .expect("the delivery")
        .id()
        .as_uuid();
    core.door_detours
        .insert(delivery, BTreeSet::from(["L1".to_owned()]));
    core.reroutes.insert(delivery, off_at(&["L2"]));

    assert_eq!(core.resume_held(mission), Ok(carrier));
    assert!(!core.door_detours.contains_key(&delivery));
    assert!(!core.reroutes.contains_key(&delivery));
}

/// A route the fleet planned afresh for its own move is not kept for the
/// next restart: kept, it would come back as the route the robot was sent.
#[test]
fn a_route_planned_anew_for_an_own_move_is_not_kept_for_the_next_restart() {
    let mut core = core_with_world();
    let robot = Uuid::new_v4();
    let task = Uuid::new_v4();
    core.wait_moves.insert(
        robot,
        ParkMove {
            task,
            node: "B".to_owned(),
            accepted: true,
            keeps_off_ends: false,
            aside: false,
        },
    );
    core.take_unheard_route(
        robot,
        task,
        vec!["M".to_owned(), "B".to_owned()],
        (5.0, 0.0),
    );
    let row = core
        .fleet_state_rows()
        .into_iter()
        .find(|r| r.robot_id == robot && r.kind == "own_move")
        .expect("its move is kept");
    assert!(row.body["route"].is_null(), "{}", row.body);
}

/// A cancel stops a held mission a person sent on, and it waits for a person
/// again as it was held: the robot may still carry the payload.
#[test]
fn a_cancelled_redirect_is_held_again() {
    let (mut core, _host, carrier, mission) = held_transport();
    assert_eq!(core.redirect_held(mission, "A", None, &[]), Ok(carrier));
    assert!(core.held().is_empty(), "under way again");

    assert!(core.cancel_mission(mission).is_ok());
    let hold = core
        .held()
        .get(&MissionId::from_uuid(mission))
        .expect("held again");
    assert_eq!(hold.outcome, HeldOutcome::MissionFailed, "as it was held");
    assert!(core.redirects.is_empty());
    assert!(!order_state(&core, "MES-H").is_terminal());
    assert!(!takes_new_work(&mut core, carrier));
    let leg = core
        .missions()
        .iter()
        .find(|m| m.id() == MissionId::from_uuid(mission))
        .and_then(|m| m.dag().tasks().last())
        .and_then(|t| t.target().map(str::to_owned));
    assert_eq!(
        leg.as_deref(),
        Some("B"),
        "back to the order's own destination"
    );
}

/// Sent on to the order's own destination, the order completes there.
#[test]
fn a_held_mission_sent_to_its_own_destination_completes_the_order() {
    let (mut core, host, carrier, mission) = held_transport();
    assert_eq!(core.redirect_held(mission, "B", None, &[]), Ok(carrier));
    drive_redirect(&mut core, carrier, "B");
    assert_eq!(order_state(&core, "MES-H"), OrderState::Completed);
    let (state, _, place) = ending_of(&host);
    assert_eq!(state, HostOrderState::Completed);
    assert_eq!(
        place,
        Some(HostPayloadLocation::Destination {
            target: Some("B".into())
        })
    );
}

/// A withdrawn order can be sent back too: winding the payload up is what
/// is left of it, and it ends withdrawn with the payload where it went.
#[test]
fn a_withdrawn_held_order_can_be_sent_back() {
    let (mut core, host, carrier, delivery) = transport_past_the_pickup();
    holds_when_withdrawn(&mut core);
    report(
        &mut core,
        carrier,
        vec![RobotTaskEvent::TaskStarted {
            robot_id: carrier,
            task_id: delivery,
        }],
    );
    host.cancel("MES-H");
    report(&mut core, carrier, Vec::new());
    let mission = core.held().keys().next().expect("held").as_uuid();

    assert_eq!(core.redirect_held(mission, "M", None, &[]), Ok(carrier));
    drive_redirect(&mut core, carrier, "M");
    assert_eq!(order_state(&core, "MES-H"), OrderState::Cancelled);
    assert_eq!(
        ending_of(&host),
        (
            HostOrderState::Cancelled,
            Some(HostEndReason::UpstreamCancel),
            Some(HostPayloadLocation::Named { place: "M".into() })
        )
    );
}

/// With a drop still to come there is no single leg to send elsewhere: the
/// row says so and a redirect is refused.
#[test]
fn a_held_mission_with_a_drop_left_cannot_be_sent_elsewhere() {
    let mut core = core_with_world();
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    let mut order = probe_host_interface::HostOrder::new("MES-H", "M", "B", "pallet");
    order.steps = vec![
        probe_host_interface::HostOrderStep::new(probe_host_interface::HostStepKind::Pick, "M"),
        probe_host_interface::HostOrderStep::new(probe_host_interface::HostStepKind::Drop, "B"),
    ];
    host.submit(order);
    let carrier = Uuid::new_v4();
    let mut robot = input(carrier, 10.0, 0.0, true);
    robot.capabilities.add(capability::LOAD_HANDLING);
    // Drive to the pickup and pick; then the drive to the drop fails.
    let mut events = Vec::new();
    for step in 0..3 {
        let mut reported = robot.clone();
        reported.task_events = std::mem::take(&mut events);
        let decision = core.begin_tick(&[reported]);
        let task_id = decision.dispatches[0].task_uuid;
        core.confirm_dispatch(task_id, carrier);
        core.finish_tick();
        events.push(RobotTaskEvent::TaskStarted {
            robot_id: carrier,
            task_id,
        });
        events.push(if step < 2 {
            RobotTaskEvent::TaskCompleted {
                robot_id: carrier,
                task_id,
            }
        } else {
            RobotTaskEvent::TaskFailed {
                door: None,
                robot_id: carrier,
                task_id,
                error: "blocked".into(),
                handshake: None,
                attempt: 0,
            }
        });
    }
    let mut reported = robot.clone();
    reported.task_events = events;
    core.begin_tick(&[reported]);
    core.finish_tick();

    let row = core.held_missions().pop().expect("held");
    assert!(!row.can_redirect);
    let mission = Uuid::parse_str(&row.mission_id).unwrap();
    assert_eq!(
        core.redirect_held(mission, "A", None, &[]),
        Err(HoldError::NotRedirectable)
    );
    assert_eq!(core.held().len(), 1, "still held");
}

/// A place the running world does not have, or a mission not held, is
/// refused and changes nothing.
#[test]
fn a_redirect_is_refused_for_an_unknown_place_or_a_mission_not_held() {
    let (mut core, _host, _carrier, mission) = held_transport();
    assert_eq!(
        core.redirect_held(mission, "NOWHERE", None, &[]),
        Err(HoldError::UnknownPlace)
    );
    assert_eq!(core.held().len(), 1, "still held");
    assert_eq!(
        core.redirect_held(Uuid::new_v4(), "A", None, &[]),
        Err(HoldError::NotHeld)
    );
}

/// Sent on and stopped again, it is held again for what it was held for,
/// and a restart in between keeps where it was going.
#[test]
fn a_redirect_survives_a_restart_and_a_second_stop() {
    let (mut core1, _host, carrier, mission) = held_transport();
    core1.redirect_held(mission, "A", None, &[]).unwrap();
    let mut core2 = core_with_world();
    core2.restore(through_the_ledger(&core1, &[]));
    assert_eq!(core2.redirects, core1.redirects);

    let (mut core, _host, carrier2, mission) = held_transport();
    let _ = carrier;
    core.redirect_held(mission, "A", None, &[]).unwrap();
    let decision = core.begin_tick(&[input(carrier2, 10.0, 0.0, true)]);
    let task_id = decision.dispatches[0].task_uuid;
    core.confirm_dispatch(task_id, carrier2);
    core.finish_tick();
    report(
        &mut core,
        carrier2,
        vec![RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: carrier2,
            task_id,
            error: "blocked".into(),
            handshake: None,
            attempt: 0,
        }],
    );
    let hold = core.held().values().next().expect("held again");
    assert_eq!(hold.outcome, HeldOutcome::MissionFailed);
    assert!(core.redirects.is_empty());
}

/// Where the site asks, the upstream hears of a hold and of the work
/// running again; by default it keeps seeing `Processing`.
#[test]
fn the_upstream_hears_of_a_hold_only_where_the_site_asks() {
    let (_core, host, _carrier, _mission) = held_transport();
    assert_ne!(
        host.status_of("MES-H").map(|r| r.state),
        Some(HostOrderState::Exception),
        "silent by default"
    );

    let (mut core, host, carrier, delivery) = transport_past_the_pickup();
    core.set_site_policy(SitePolicy {
        exception_report: ExceptionReport::Notify,
        ..SitePolicy::default()
    });
    report(
        &mut core,
        carrier,
        vec![
            RobotTaskEvent::TaskStarted {
                robot_id: carrier,
                task_id: delivery,
            },
            RobotTaskEvent::TaskFailed {
                door: None,
                robot_id: carrier,
                task_id: delivery,
                error: "blocked".into(),
                handshake: None,
                attempt: 0,
            },
        ],
    );
    let (state, reason, place) = ending_of(&host);
    assert_eq!(state, HostOrderState::Exception);
    assert_eq!(reason, Some(HostEndReason::TaskFailed));
    assert!(matches!(place, Some(HostPayloadLocation::OnRobot { .. })));

    let mission = core.held().keys().next().expect("held").as_uuid();
    core.resume_held(mission).unwrap();
    assert_eq!(
        host.status_of("MES-H").map(|r| r.state),
        Some(HostOrderState::Processing)
    );
}

/// Someone took the payload to its destination: the order completes and the
/// robot is free.
#[test]
fn a_held_order_settled_as_delivered_completes() {
    let (mut core, host, carrier, order) = held_transport();
    assert_eq!(
        core.settle_held(order, &Settlement::Delivered),
        Ok(PayloadPlace::Destination {
            target: Some("B".into())
        })
    );
    assert_eq!(order_state(&core, "MES-H"), OrderState::Completed);
    assert_eq!(
        ending_of(&host),
        (
            HostOrderState::Completed,
            Some(HostEndReason::SettledByPerson),
            Some(HostPayloadLocation::Destination {
                target: Some("B".into())
            })
        )
    );
    assert!(takes_new_work(&mut core, carrier));
}

/// Taken back to the pickup: the order ends as it would have (failed).
#[test]
fn a_held_order_settled_as_returned_ends_as_it_would_have() {
    let (mut core, host, _carrier, order) = held_transport();
    assert_eq!(
        core.settle_held(order, &Settlement::ReturnedToOrigin),
        Ok(PayloadPlace::Origin {
            target: Some("M".into())
        })
    );
    assert_eq!(order_state(&core, "MES-H"), OrderState::Failed);
    assert_eq!(
        ending_of(&host),
        (
            HostOrderState::Failed,
            Some(HostEndReason::TaskFailed),
            Some(HostPayloadLocation::Origin {
                target: Some("M".into())
            })
        )
    );
}

/// Delivered by the robot: the payload is at the destination, and a plain
/// completion names no reason.
#[test]
fn a_completed_order_reports_its_payload_at_the_destination() {
    let (mut core, host, carrier, delivery) = transport_past_the_pickup();
    report(
        &mut core,
        carrier,
        vec![
            RobotTaskEvent::TaskStarted {
                robot_id: carrier,
                task_id: delivery,
            },
            RobotTaskEvent::TaskCompleted {
                robot_id: carrier,
                task_id: delivery,
            },
        ],
    );
    assert_eq!(
        ending_of(&host),
        (
            HostOrderState::Completed,
            None,
            Some(HostPayloadLocation::Destination {
                target: Some("B".into())
            })
        )
    );
}

/// A robot still faulted leaves its hold waiting.
#[test]
fn a_hold_waits_while_its_robot_is_faulted() {
    let (mut core, _host, carrier, _order) = held_transport();
    let mut faulted = input(carrier, 20.0, 0.0, false);
    faulted.reported_fault = RobotFaultState::Fault;
    core.begin_tick(&[faulted]);
    assert!(core.held().values().all(|h| !h.resumable));
}

/// `carrier` back, healthy and free at x = 20, its load sensor reading `load`.
fn back_reading(carrier: Uuid, load: Option<bool>) -> RobotInput {
    let mut back = input(carrier, 20.0, 0.0, true);
    back.reported_load = load;
    back
}

fn accepting(core: &mut FleetCore, min_grade: EvidenceGrade) {
    core.set_site_policy(SitePolicy {
        min_grade,
        ..SitePolicy::default()
    });
}

const GRADES: [EvidenceGrade; 3] = [EvidenceGrade::L1, EvidenceGrade::L2, EvidenceGrade::L3];

/// A stopped drive whose robot reads its payload aboard goes on by itself once the cause
/// clears, whatever evidence the site asks for. One that reads empty waits for a person
/// whatever the site takes: somebody took the payload, or the sensor is wrong.
#[test]
fn a_cleared_cause_resumes_by_what_the_robots_sensor_reads() {
    for min_grade in GRADES {
        for (load, resumes) in [(true, true), (false, false)] {
            let (mut core, _host, carrier, _order) = held_transport();
            accepting(&mut core, min_grade);
            core.begin_tick(&[back_reading(carrier, Some(load))]);
            assert_eq!(
                core.held().is_empty(),
                resumes,
                "{min_grade:?} reads {load}"
            );
            assert!(core.held().values().all(|h| h.resumable), "a person may");
        }
    }
}

/// Where the payload is not known the work waits for a person, even at a site that takes
/// the mission's progress for evidence: the progress does not say.
#[test]
fn a_payload_nobody_knows_of_waits_for_a_person_at_every_site() {
    for min_grade in GRADES {
        let (mut core, _host, carrier, delivery) = transport_past_the_pickup();
        accepting(&mut core, min_grade);
        report(
            &mut core,
            carrier,
            vec![RobotTaskEvent::TaskFailed {
                door: None,
                robot_id: carrier,
                task_id: delivery,
                error: "refused".into(),
                handshake: None,
                attempt: 0,
            }],
        );
        core.begin_tick(&[back_reading(carrier, None)]);
        let hold = core.held().values().next().expect("still held");
        assert_eq!(hold.judgement, PayloadJudgement::Unknown, "{min_grade:?}");
        assert!(hold.resumable, "a person may");
    }
}

/// A pick or a drop that failed is not run again by itself, though the payload is known to
/// be aboard: a robot that carries it would go in for it once more, or drive off docked.
#[test]
fn a_failed_pick_or_drop_waits_for_a_person_at_every_site() {
    use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
    for min_grade in GRADES {
        for kind in ["pick", "drop"] {
            let failed = handshake_report(TransferPhase::After, PayloadHolder::Robot);
            let (mut core, _host) = fail_handover(kind, Some(&failed));
            accepting(&mut core, min_grade);
            let hold = core.held().values().next().expect("held");
            assert_eq!(hold.judgement, PayloadJudgement::Present);
            let mut back = loader(hold.robot, 0.0);
            back.reported_load = Some(true);
            core.begin_tick(&[back]);
            assert_eq!(core.held().len(), 1, "a {kind} at {min_grade:?}");
        }
    }
}

/// A person has a failed pick or drop go on from where the payload is: one that is done is
/// not done over, and a drop found done with nothing left delivers the order.
#[test]
fn a_failed_pick_or_drop_goes_on_from_where_the_payload_is() {
    use crate::payload_hold::PayloadFound::{AtEquipment, OnRobot};
    use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
    let run = |kind: &str, holder, found| {
        let failed = handshake_report(TransferPhase::During, holder);
        let (mut core, _host) = fail_handover(kind, Some(&failed));
        let (mission, hold) = core.held().iter().next().expect("held");
        let (mission, robot) = (mission.as_uuid(), hold.robot);
        assert_eq!(core.held_missions()[0].stopped_in.as_deref(), Some(kind));
        assert!(!core.held_missions()[0].stopped_step_done, "it failed");
        assert_eq!(core.resume_from(mission, found, &[]), Ok(robot));
        assert!(core.held().is_empty());
        let sent = run_dispatches(&mut core, &[loader(robot, 0.0)]);
        let handovers = sent.iter().map(|d| d.spec.task_type.clone());
        let handovers: Vec<_> = handovers.filter(|t| t != "navigate").collect();
        assert_eq!(order_state(&core, "MES-H"), OrderState::Completed);
        handovers.join(" ")
    };
    let unknown = PayloadHolder::Unknown;
    assert_eq!(run("pick", unknown, Some(OnRobot)), "drop");
    assert_eq!(run("pick", unknown, Some(AtEquipment)), "pick drop");
    assert_eq!(run("pick", unknown, None), "pick drop");
    assert_eq!(run("drop", unknown, Some(OnRobot)), "drop");
    assert_eq!(run("drop", unknown, Some(AtEquipment)), "");
}

/// An order that ends with a pick has the drops before it made all the same as its work goes on
/// from one: none of them is one a person had it make besides, whatever they say, or where they
/// say nothing of a payload known to be aboard.
#[test]
fn an_order_that_ends_with_a_pick_goes_on_from_a_drop_before_it() {
    use crate::payload_hold::PayloadFound::{AtEquipment, OnRobot};
    use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
    use probe_host_interface::HostStepKind::{Drop, Pick};
    let (on, off) = ((Pick, "P-SRC"), (Drop, "P-DST"));
    let (during, after) = (TransferPhase::During, TransferPhase::After);
    let run = |steps: &[_], (phase, holder), found| {
        let failed = handshake_report(phase, holder);
        let (mut core, _host) =
            super::super::tests::fail_handover_of(steps.to_vec(), "drop", Some(&failed));
        let (mission, hold) = core.held().iter().next().expect("held");
        let (mission, robot) = (mission.as_uuid(), hold.robot);
        assert_eq!(core.resume_from(mission, found, &[]), Ok(robot));
        let sent = run_dispatches(&mut core, &[loader(robot, 0.0)]);
        let handovers = sent.iter().map(|d| d.spec.task_type.clone());
        let handovers: Vec<_> = handovers.filter(|t| t != "navigate").collect();
        assert_eq!(order_state(&core, "MES-H"), OrderState::Completed);
        handovers.join(" ")
    };
    let (unknown, aboard) = (PayloadHolder::Unknown, PayloadHolder::Robot);
    for (steps, rest) in [
        (vec![on, off, on], "pick"),
        (vec![on, off, on, off, on], "pick drop pick"),
    ] {
        let with_it = format!("drop {rest}");
        assert_eq!(run(&steps, (during, unknown), Some(OnRobot)), with_it);
        assert_eq!(run(&steps, (after, aboard), Some(OnRobot)), with_it);
        assert_eq!(run(&steps, (after, aboard), None), with_it);
        assert_eq!(run(&steps, (during, unknown), Some(AtEquipment)), rest);
    }
}

/// A payload stuck between the robot and the equipment is finished from there only by a robot
/// that says it can, at a port whose protocol takes it up, and only for a person who said it
/// is there: resumed otherwise later, the step starts over.
#[test]
fn a_transfer_is_finished_from_midway_where_both_sides_can() {
    use crate::fleet_core::WorldContext;
    use crate::fleet_core::tests::{announcing, labelled_port, line_world};
    use crate::payload_hold::PayloadFound::{AtEquipment, Between};
    use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
    use probe_fleet_interface::handover::features::TRANSFER_MIDWAY;
    let resumed = |protocol: bool, robot_can: bool, found| {
        let failed = handshake_report(TransferPhase::During, PayloadHolder::Unknown);
        let (mut core, _host) = fail_handover("pick", Some(&failed));
        let mut port = equipment_port(probe_world::ProtocolExecutor::Robot);
        port.id = "P-SRC".to_owned();
        let mut pinned = pinned("p-1");
        pinned.body.finish_midway = protocol;
        let (graph, zones) = line_world();
        let ports = [port, labelled_port("P-DST", "Destination")];
        let world = WorldContext::with_ports(graph, zones, &ports);
        core.install_world(world.with_protocols(vec![pinned]));
        let (mission, hold) = core.held().iter().next().expect("held");
        let (mission, robot) = (mission.as_uuid(), hold.robot);
        let mut back = announcing(rf_loader(robot, 0.0), "b");
        if robot_can && let Some(announce) = back.handover.announce.as_mut() {
            announce.software_features = vec![TRANSFER_MIDWAY.to_owned()];
        }
        core.begin_tick(&[back]);
        let offered = core.held_missions()[0].can_finish_midway;
        let answer = core.resume_from(mission, Some(found), &[]);
        assert_eq!(offered, protocol && robot_can);
        answer.map(|_| {
            let mut tasks = core.missions().iter().flat_map(|m| m.dag().tasks());
            let pick = tasks.find(|t| t.task_type() == "pick").expect("a pick");
            let spec = core.pending_task_spec(pick.id().as_uuid()).unwrap();
            spec.unwrap().equipment.expect("work at the port").midway
        })
    };
    assert_eq!(resumed(true, true, Between), Ok(true));
    assert_eq!(resumed(true, false, Between), Err(HoldError::NotMidway));
    assert_eq!(resumed(false, true, Between), Err(HoldError::NotMidway));
    assert_eq!(resumed(true, true, AtEquipment), Ok(false));
}

/// An order that ends with its payload aboard still does where a person says the pick is done:
/// the robot carries it on, and the upstream is told so.
#[test]
fn an_order_that_ends_laden_leaves_the_payload_aboard_as_a_person_says_its_pick_is_done() {
    use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
    use probe_host_interface::{HostPayloadLocation, HostStepKind};
    let failed = handshake_report(TransferPhase::During, PayloadHolder::Unknown);
    let steps = vec![(HostStepKind::Pick, "P-SRC")];
    let (mut core, host) = super::super::tests::fail_handover_of(steps, "pick", Some(&failed));
    let (mission, hold) = core.held().iter().next().expect("held");
    let (mission, robot) = (mission.as_uuid(), hold.robot);
    let found = Some(crate::payload_hold::PayloadFound::OnRobot);
    assert_eq!(core.resume_from(mission, found, &[]), Ok(robot));
    let sent = run_dispatches(&mut core, &[loader(robot, 0.0)]);
    assert!(sent.is_empty(), "{sent:?}");
    assert_eq!(order_state(&core, "MES-H"), OrderState::Completed);
    assert!(core.remembers_payload(robot));
    let (_, _, there) = ending_of(&host);
    assert_eq!(
        there,
        Some(HostPayloadLocation::OnRobot { robot_id: robot })
    );
}

/// A drop a person says is done has the payload at its place at once: a withdrawal that comes
/// before the mission has ended ends the order there, with nothing held again.
#[test]
fn a_drop_a_person_says_is_done_is_off_the_robot_before_its_mission_has_ended() {
    use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
    use probe_host_interface::{HostOrderState, HostPayloadLocation};
    let failed = handshake_report(TransferPhase::During, PayloadHolder::Unknown);
    let (mut core, host) = fail_handover("drop", Some(&failed));
    holds_when_withdrawn(&mut core);
    let (mission, hold) = core.held().iter().next().expect("held");
    let (mission, robot) = (mission.as_uuid(), hold.robot);
    let found = Some(crate::payload_hold::PayloadFound::AtEquipment);
    assert_eq!(core.resume_from(mission, found, &[]), Ok(robot));
    host.cancel("MES-H");
    for _ in 0..2 {
        core.begin_tick(&[loader(robot, 0.0)]);
        core.finish_tick();
    }
    assert!(core.held().is_empty(), "{:?}", core.held());
    assert!(!core.remembers_payload(robot));
    let (state, _, there) = ending_of(&host);
    assert_eq!(state, HostOrderState::Cancelled);
    let target = Some("P-DST".to_owned());
    assert_eq!(there, Some(HostPayloadLocation::Destination { target }));
}

/// An order not wanted any more that ends with its payload aboard says so as it ends, on the
/// word of the person who found it there.
#[test]
fn an_overdue_order_that_ends_laden_says_that_its_payload_is_aboard() {
    use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
    use probe_host_interface::{HostPayloadEvidence, HostPayloadLocation, HostStepKind};
    let failed = handshake_report(TransferPhase::During, PayloadHolder::Unknown);
    let steps = vec![(HostStepKind::Pick, "P-SRC")];
    let (mut core, host) = super::super::tests::fail_handover_of(steps, "pick", Some(&failed));
    let (mission, hold) = core.held.iter_mut().next().expect("held");
    hold.outcome = HeldOutcome::DeadlineExceeded;
    hold.place_given = true;
    let (mission, robot) = (mission.as_uuid(), hold.robot);
    let found = Some(crate::payload_hold::PayloadFound::OnRobot);
    assert_eq!(core.resume_from(mission, found, &[]), Ok(robot));
    run_dispatches(&mut core, &[loader(robot, 0.0)]);
    assert!(core.remembers_payload(robot));
    let (_, reason, there) = ending_of(&host);
    assert_eq!(reason, Some(HostEndReason::DeadlineExceeded));
    assert_eq!(
        there,
        Some(HostPayloadLocation::OnRobot { robot_id: robot })
    );
    let grounds = host.status_of("MES-H").unwrap().payload_grounds;
    let evidence = grounds.and_then(|grounds| grounds.evidence);
    assert_eq!(evidence, Some(HostPayloadEvidence::Person));
}

/// A held payload its robot's sensor reads gone is not known to be aboard any more: a person
/// who says nothing of it has the pick run again, and one who puts it back is believed.
#[test]
fn a_held_payload_the_sensor_reads_gone_is_not_known_to_be_aboard() {
    use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
    let failed = handshake_report(TransferPhase::After, PayloadHolder::Robot);
    let (mut core, _host) = fail_handover("pick", Some(&failed));
    let (mission, hold) = core.held().iter().next().expect("held");
    let (mission, robot) = (mission.as_uuid(), hold.robot);
    let reading = |load| {
        let mut back = loader(robot, 0.0);
        back.reported_load = load;
        back
    };
    let judged = |core: &FleetCore| core.held().values().next().expect("held").judgement;
    core.begin_tick(&[reading(None)]);
    assert_eq!(judged(&core), PayloadJudgement::Present);
    core.begin_tick(&[reading(Some(false))]);
    assert_eq!(judged(&core), PayloadJudgement::Unknown);
    assert_eq!(core.held_missions()[0].place.kind, "unknown");
    core.begin_tick(&[reading(Some(true))]);
    assert_eq!(judged(&core), PayloadJudgement::Present);
    core.begin_tick(&[reading(Some(false))]);
    core.resume_held(mission).expect("it goes on");
    let sent = run_dispatches(&mut core, &[loader(robot, 0.0)]);
    assert!(sent.iter().any(|d| d.spec.task_type == "pick"), "{sent:?}");
}

/// Nobody has to say what the robot's sensor told: a pick that failed with the payload aboard
/// goes on to the destination.
#[test]
fn a_failed_pick_known_to_be_aboard_is_not_done_over() {
    use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
    let failed = handshake_report(TransferPhase::After, PayloadHolder::Robot);
    let (mut core, _host) = fail_handover("pick", Some(&failed));
    let (mission, hold) = core.held().iter().next().expect("held");
    let (mission, robot) = (mission.as_uuid(), hold.robot);
    core.resume_held(mission).expect("it goes on");
    let sent = run_dispatches(&mut core, &[loader(robot, 0.0)]);
    assert!(sent.iter().all(|d| d.spec.task_type != "pick"));
}

/// Work that stopped on its way carries the payload: found at equipment, it is settled.
#[test]
fn a_drive_does_not_go_on_with_its_payload_off_the_robot() {
    use crate::payload_hold::PayloadFound;
    let (mut core, _host, _carrier, mission) = held_transport();
    assert_eq!(core.held_missions()[0].stopped_in, None);
    let found = core.resume_from(mission, Some(PayloadFound::AtEquipment), &[]);
    assert_eq!(found, Err(HoldError::PayloadNotAboard));
    assert_eq!(core.held().len(), 1);
}

/// A stopping fleet leaves what it holds to the next solution, though the cause has cleared
/// and the robot reads the payload aboard: work that went on would only be stopped again.
/// One whose stop waits for held work lets it go on, for that is what it waits for.
#[test]
fn a_stopping_fleet_resumes_held_work_only_where_the_stop_waits_for_it() {
    for (on_stop, immediate, goes_on) in [
        (HeldOnStop::Inherit, true, false),
        (HeldOnStop::Inherit, false, false),
        (HeldOnStop::Wait, true, false),
        (HeldOnStop::Wait, false, true),
    ] {
        let (mut core, _host, carrier, _order) = held_transport();
        core.set_site_policy(SitePolicy {
            on_stop,
            min_grade: EvidenceGrade::L3,
            ..SitePolicy::default()
        });
        core.begin_stop(immediate);
        core.begin_tick(&[back_reading(carrier, Some(true))]);
        assert_eq!(
            core.held().is_empty(),
            goes_on,
            "{on_stop:?}, at once: {immediate}"
        );
    }
}

/// A hold whose robot is back but given no new work, here on a contract
/// the fleet does not take, waits as well: resuming it is new work.
#[test]
fn a_hold_waits_while_the_fleet_gives_its_robot_no_work() {
    let (mut core, _host, carrier, _order) = held_transport();
    let unsupported = handed_over(
        input(carrier, 20.0, 0.0, true),
        probe_fleet_interface::CONTRACT_VERSION + 1,
        &[],
    );
    core.begin_tick(&[unsupported]);
    assert!(core.held().values().all(|h| !h.resumable));
}

/// Provenance comes from what the adapter declared, not from a constant.
///
/// A hard-coded source would make **every order in the ledger claim the same
/// issuer** — true with one host of that kind attached, a lie on the first
/// other adapter.
///
/// Both directions are checked. Only asserting the MES case would still pass
/// if the mapping were "always Mes", which is the same class of bug in the
/// opposite direction.
#[test]
fn the_ledger_records_the_source_the_adapter_declared() {
    for (system, expected) in [
        (HostSystem::Mes, OrderSource::Mes),
        (HostSystem::Wms, OrderSource::Wms),
        (HostSystem::Simulator, OrderSource::OrderSimulator),
    ] {
        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("upstream", system);
        core.set_host(Box::new(host.clone()));
        host.submit(probe_host_interface::HostOrder::new(
            "X-1", "M", "B", "pallet",
        ));

        core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);

        assert_eq!(
            core.orders()[0].order().source(),
            expected,
            "an order from an adapter declaring {system:?} must be recorded as {expected:?}"
        );
    }
}

/// A mission no order names (an operator's) leaves once it is over.
#[test]
fn a_finished_mission_of_no_order_leaves() {
    let mut core = core_with_world();
    let (mission, _) = nav_mission_to("B");
    let id = mission.id();
    core.submit_mission(mission).unwrap();
    core.retire_finished(&[]);
    assert_eq!(core.missions().len(), 1, "running, so it stays");
    core.cancel_mission(id.as_uuid()).unwrap();
    core.retire_finished(&[]);
    assert!(core.missions().is_empty());
}

/// The pick a held mission stopped at, its robot and the mission.
fn held_pick(core: &FleetCore) -> (MissionId, Uuid, Uuid) {
    let mission = *core.held().keys().next().expect("held");
    let robot = core.held()[&mission].robot;
    let task = core
        .missions()
        .iter()
        .find(|m| m.id() == mission)
        .and_then(|m| m.dag().tasks().iter().find(|t| t.task_type() == "pick"))
        .expect("the pick")
        .id()
        .as_uuid();
    (mission, robot, task)
}

/// A copy of a failure the fleet already took records nothing again: a
/// robot carries its last failure in every state frame until its next
/// dispatch, and the adapter passes it on once more after a reconnect.
#[test]
fn a_failure_taken_once_is_not_recorded_again() {
    use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
    let old = handshake_report(TransferPhase::After, PayloadHolder::Robot);
    let (mut core, _host) = fail_handover("pick", Some(&old));
    let (mission, robot, task) = held_pick(&core);
    core.take_events();

    let mut replay = loader(robot, 0.0);
    replay.task_events.push(RobotTaskEvent::TaskFailed {
        door: None,
        robot_id: robot,
        task_id: task,
        error: "handshake failed".into(),
        handshake: Some(old.clone()),
        attempt: 1,
    });
    core.begin_tick(&[replay]);
    core.finish_tick();
    let again = core
        .take_events()
        .into_iter()
        .filter(|e| matches!(e, ProbeEvent::TaskFailed { .. }))
        .count();
    assert_eq!(again, 0, "recorded once");
    assert!(core.held().contains_key(&mission), "still held");
}

/// A late copy of the failure that held a mission, landing after a person
/// resumed it and the task went out again, does not end the new try: the copy
/// gives back the earlier attempt. A failure of the new try still holds it.
#[test]
fn a_failure_of_an_earlier_try_does_not_end_the_resumed_one() {
    use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
    let old = handshake_report(TransferPhase::After, PayloadHolder::Robot);
    let (mut core, _host) = fail_handover("pick", Some(&old));
    let (mission, robot, task) = held_pick(&core);

    let found = Some(crate::payload_hold::PayloadFound::AtEquipment);
    core.resume_from(mission.as_uuid(), found, &[])
        .expect("resumable");
    let next = core.begin_tick(&[loader(robot, 0.0)]);
    let again = next
        .dispatches
        .iter()
        .find(|d| d.task_uuid == task)
        .expect("the pick goes out again");
    assert_eq!(again.spec.attempt, 2, "the second try");
    core.confirm_dispatch(task, robot);
    core.finish_tick();

    let failure = |attempt| RobotTaskEvent::TaskFailed {
        door: None,
        robot_id: robot,
        task_id: task,
        error: "handshake failed".into(),
        handshake: Some(old.clone()),
        attempt,
    };
    let mut replay = loader(robot, 0.0);
    replay.task_events.push(failure(1));
    core.begin_tick(&[replay]);
    core.finish_tick();
    assert!(
        !core.held().contains_key(&mission),
        "the earlier try cannot end this one"
    );

    let mut failed = loader(robot, 0.0);
    failed.task_events.push(failure(2));
    core.begin_tick(&[failed]);
    core.finish_tick();
    assert!(
        core.held().contains_key(&mission),
        "this try's failure holds it again"
    );
}

/// A robot that gives no attempt is taken at its word: it cannot be told
/// which try it reports on.
#[test]
fn a_failure_without_an_attempt_is_taken() {
    let (mut core, _host) = fail_handover("pick", None);
    let (mission, robot, task) = held_pick(&core);
    core.resume_held(mission.as_uuid()).expect("resumable");
    core.begin_tick(&[loader(robot, 0.0)]);
    core.confirm_dispatch(task, robot);
    core.finish_tick();

    let mut failed = loader(robot, 0.0);
    failed.task_events.push(RobotTaskEvent::TaskFailed {
        door: None,
        robot_id: robot,
        task_id: task,
        error: "device failed".into(),
        handshake: None,
        attempt: 0,
    });
    core.begin_tick(&[failed]);
    core.finish_tick();
    assert!(core.held().contains_key(&mission));
}

/// A failure report that lands again while its mission is held says nothing
/// of the run a person resumes: when that run fails without a report, the
/// payload's place is unknown, not where the old report put it.
#[test]
fn a_replayed_failure_while_held_is_not_evidence_after_resume() {
    use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
    let old = handshake_report(TransferPhase::After, PayloadHolder::Robot);
    let (mut core, _host) = fail_handover("pick", Some(&old));
    let mission = *core.held().keys().next().expect("held");
    let robot = core.held()[&mission].robot;
    let task = core
        .missions()
        .iter()
        .find(|m| m.id() == mission)
        .and_then(|m| m.dag().tasks().iter().find(|t| t.task_type() == "pick"))
        .expect("the pick")
        .id()
        .as_uuid();

    let mut replay = loader(robot, 0.0);
    replay.task_events.push(RobotTaskEvent::TaskFailed {
        door: None,
        robot_id: robot,
        task_id: task,
        error: "handshake failed".into(),
        handshake: Some(old),
        attempt: 0,
    });
    core.begin_tick(&[replay]);
    core.finish_tick();
    assert!(
        !core.handshake_failures.contains_key(&task),
        "a copy for a failed task is not kept"
    );
    let found = Some(crate::payload_hold::PayloadFound::AtEquipment);
    core.resume_from(mission.as_uuid(), found, &[])
        .expect("resumable");
    let next = core.begin_tick(&[loader(robot, 0.0)]);
    assert!(next.dispatches.iter().any(|d| d.task_uuid == task));
    core.confirm_dispatch(task, robot);
    core.finish_tick();

    let mut failed = loader(robot, 0.0);
    failed.task_events = vec![
        RobotTaskEvent::TaskStarted {
            robot_id: robot,
            task_id: task,
        },
        RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: task,
            error: "device failed".into(),
            handshake: None,
            attempt: 0,
        },
    ];
    core.begin_tick(&[failed]);
    core.finish_tick();

    let hold = &core.held()[&mission];
    assert_eq!(hold.judgement, PayloadJudgement::Unknown);
    assert_eq!(hold.place, PayloadPlace::Unknown);
}

/// A drop withdrawn on its way to the destination: the robot takes the
/// cancel, stops on no task and reports its payload aboard, so the hold
/// learns where it is and tells the upstream.
#[test]
fn a_drop_withdrawn_on_its_way_learns_the_payload_is_aboard() {
    let (mut core, host, robot, drop) = withdrawn_mid("drop");
    let mut stopped = loader(robot, 0.0);
    stopped.task_events = vec![RobotTaskEvent::TaskFailed {
        door: None,
        robot_id: robot,
        task_id: drop,
        error: probe_fleet_interface::CANCELLED.into(),
        handshake: None,
        attempt: 0,
    }];
    stopped.reported_load = Some(true);
    core.begin_tick(&[stopped]);
    core.finish_tick();

    let hold = core.held().values().next().expect("still held");
    assert_eq!(hold.judgement, PayloadJudgement::Present);
    assert_eq!(hold.place, PayloadPlace::OnRobot { robot });
    assert_ne!(
        host.status_of("MES-H").map(|r| r.state),
        Some(HostOrderState::Cancelled),
        "the order stays open while the payload is aboard"
    );
}

/// A cancel out to send a drive round or make it give way, answered after
/// the drive's order put it on hold, is spent with that try: once a person
/// sends the held mission on, the same task goes out again with no cancel
/// out on it. Left over, it would keep the robot from being sent round or
/// given way again, and read the robot's own stop of the task as an answer.
#[test]
fn a_cancel_answered_after_its_drive_was_held_does_not_outlive_the_hold() {
    let (mut core, host, carrier, delivery) = transport_past_the_pickup();
    holds_when_withdrawn(&mut core);
    report(
        &mut core,
        carrier,
        vec![RobotTaskEvent::TaskStarted {
            robot_id: carrier,
            task_id: delivery,
        }],
    );
    core.reroute_cancels.insert(delivery, BTreeSet::new());
    core.take_backs.insert(delivery, carrier);
    core.switched_off_cancels.insert(delivery);
    host.cancel("MES-H");
    report(&mut core, carrier, Vec::new());
    report(
        &mut core,
        carrier,
        vec![RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: carrier,
            task_id: delivery,
            error: probe_fleet_interface::CANCELLED.into(),
            handshake: None,
            attempt: 0,
        }],
    );
    let mission = core.held().keys().next().expect("held").as_uuid();
    assert_eq!(core.redirect_held(mission, "A", None, &[]), Ok(carrier));
    assert!(
        !core.cancel_out(delivery),
        "no cancel out on the task sent on: reroute {} take back {} switched off {}",
        core.reroute_cancels.contains_key(&delivery),
        core.take_backs.contains_key(&delivery),
        core.switched_off_cancels.contains(&delivery)
    );
}

/// A robot still on its step, or reading empty, changes nothing: the first
/// may be mid transfer and its ending will say, the second is a person's
/// to settle.
#[test]
fn a_held_robot_on_its_step_or_reading_empty_leaves_the_hold_unknown() {
    for (on_step, load) in [(true, Some(true)), (false, Some(false)), (false, None)] {
        let (mut core, _host, robot, drop) = withdrawn_mid("drop");
        let mut tick = loader(robot, 0.0);
        tick.reported_task = on_step.then_some(drop);
        tick.reported_load = load;
        core.begin_tick(&[tick]);
        core.finish_tick();
        let hold = core.held().values().next().expect("still held");
        assert_eq!(hold.place, PayloadPlace::Unknown, "{on_step} {load:?}");
    }
}

/// A pick withdrawn mid-step, sent out again as its next try and withdrawn
/// again: the hold now stands for that later try. Returns the earlier try's
/// number and the try now out.
fn withdrawn_on_a_later_try() -> (FleetCore, Uuid, Uuid, u32, u32) {
    let (mut core, _host, robot, pick) = withdrawn_mid("pick");
    let step = core.find_task_mut(pick).expect("the pick");
    let earlier = step.attempt();
    step.go_again();
    step.assign().unwrap();
    step.dispatch().unwrap();
    step.start().unwrap();
    step.cancel().unwrap();
    let later = step.attempt();
    assert!(later > earlier);
    (core, robot, pick, earlier, later)
}

fn failed_before_transfer(robot: Uuid, task: Uuid, attempt: u32) -> RobotTaskEvent {
    use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
    RobotTaskEvent::TaskFailed {
        door: None,
        robot_id: robot,
        task_id: task,
        error: probe_fleet_interface::HANDSHAKE.into(),
        handshake: Some(handshake_report(
            TransferPhase::Before,
            PayloadHolder::Equipment,
        )),
        attempt,
    }
}

/// A late copy of an earlier try's failure says nothing of the try a hold
/// stands for now: it cannot close that hold, though it reads as the payload
/// never having left the equipment.
#[test]
fn an_earlier_trys_late_failure_does_not_settle_the_later_hold() {
    let (mut core, robot, pick, earlier, _) = withdrawn_on_a_later_try();
    let before = core.held().clone();
    assert!(!before.is_empty());
    ends(
        &mut core,
        robot,
        vec![failed_before_transfer(robot, pick, earlier)],
    );
    assert_eq!(
        core.held(),
        &before,
        "an earlier try cannot settle the later hold"
    );
}

/// The same failure from the try the hold stands for is taken: the payload
/// never left the equipment, so the hold closes.
#[test]
fn the_held_trys_late_failure_still_settles_the_hold() {
    let (mut core, robot, pick, _, later) = withdrawn_on_a_later_try();
    ends(
        &mut core,
        robot,
        vec![failed_before_transfer(robot, pick, later)],
    );
    assert!(core.held().is_empty(), "the payload is on the equipment");
}

/// A pick the robot finished after it was told to stop leaves the payload
/// aboard: the hold stays, now knowing so, and the pick counts as done for
/// a person who sends the work on.
#[test]
fn a_pick_finished_after_the_cancel_holds_the_payload_on_the_robot() {
    let (mut core, host, robot, pick) = withdrawn_mid("pick");
    assert_eq!(
        core.held().values().next().map(|h| h.place.clone()),
        Some(PayloadPlace::Unknown)
    );

    ends(
        &mut core,
        robot,
        vec![RobotTaskEvent::TaskCompleted {
            robot_id: robot,
            task_id: pick,
        }],
    );

    let hold = core.held().values().next().expect("still held");
    assert_eq!(hold.judgement, PayloadJudgement::Present);
    assert_eq!(hold.place, PayloadPlace::OnRobot { robot });
    assert_eq!(step_state(&core, pick), TaskState::Completed);
    assert_ne!(
        host.status_of("MES-H").map(|r| r.state),
        Some(HostOrderState::Cancelled),
        "the order stays open while the payload is aboard"
    );
}

/// A drop the robot finished after it was told to stop, as a conduit robot
/// reports it on its state, put the payload at the destination: the hold
/// closes and the order ends withdrawn, with the payload there.
#[test]
fn a_drop_finished_after_the_cancel_closes_the_hold_at_the_destination() {
    let (mut core, host, robot, drop) = withdrawn_mid("drop");

    let mut done = loader(robot, 0.0);
    done.reported_completed = vec![drop];
    core.begin_tick(&[done]);
    core.finish_tick();

    assert!(core.held().is_empty(), "nothing aboard, nothing held");
    let (state, reason, place) = ending_of(&host);
    assert_eq!(state, HostOrderState::Cancelled);
    assert_eq!(reason, Some(HostEndReason::UpstreamCancel));
    assert_eq!(
        place,
        Some(HostPayloadLocation::Destination {
            target: Some("P-DST".into())
        })
    );
}

/// A pick whose handshake failed after the cancel, the payload still on the
/// equipment, left it at the pickup: the hold closes there.
#[test]
fn a_pick_failed_after_the_cancel_with_the_payload_on_the_equipment_closes_at_the_pickup() {
    use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
    let (mut core, host, robot, pick) = withdrawn_mid("pick");

    ends(
        &mut core,
        robot,
        vec![RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: pick,
            error: probe_fleet_interface::HANDSHAKE.into(),
            handshake: Some(handshake_report(
                TransferPhase::Before,
                PayloadHolder::Equipment,
            )),
            attempt: 0,
        }],
    );

    assert!(core.held().is_empty());
    let (state, reason, place) = ending_of(&host);
    assert_eq!(state, HostOrderState::Cancelled);
    assert_eq!(reason, Some(HostEndReason::UpstreamCancel));
    assert_eq!(
        place,
        Some(HostPayloadLocation::Origin {
            target: Some("P-SRC".into())
        })
    );
}

/// Once a person settled the order, an ending that comes later changes
/// nothing: the person's word stands.
#[test]
fn an_ending_after_a_person_settled_changes_nothing() {
    let (mut core, host, robot, drop) = withdrawn_mid("drop");
    let mission = *core.held().keys().next().expect("held");
    core.settle_held(mission.as_uuid(), &Settlement::ReturnedToOrigin)
        .expect("settled");
    let settled = ending_of(&host);

    ends(
        &mut core,
        robot,
        vec![RobotTaskEvent::TaskCompleted {
            robot_id: robot,
            task_id: drop,
        }],
    );

    assert_eq!(ending_of(&host), settled);
    assert_eq!(step_state(&core, drop), TaskState::Cancelled);
}

/// A robot running its handshake to the end is not for a person while the
/// port's protocol may still be running: here two stages of 30 s and 240 s,
/// three passes, and a minute of docking. Past that it is.
#[test]
fn a_robot_finishing_its_handshake_is_for_a_person_only_past_the_protocols_time() {
    use probe_host_interface::HostStepKind::Pick;
    let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![pinned("p-1")]);
    let host = steps_order(&mut core, "MES-H", vec![(Pick, "P-RACK")]);
    let robot = Uuid::new_v4();
    let pick = withdrawn_mid_step(&mut core, &host, robot, rf_loader, "pick");

    let grace_ms = (30 + 240) * 3 * 1000 + HANDSHAKE_STOP_MARGIN_MS;
    assert_eq!(core.stop_grace_ms(robot, pick), grace_ms);
    let mut on_it = rf_loader(robot, 0.0);
    on_it.reported_task = Some(pick);
    for _ in 0..(ENDED_TASK_GRACE_MS / DEFAULT_TICK_DT_MS + 2) {
        core.begin_tick(std::slice::from_ref(&on_it));
        core.finish_tick();
    }
    assert_eq!(task_mismatch(&core, robot), None, "past the plain grace");
    for _ in 0..(grace_ms / DEFAULT_TICK_DT_MS) {
        core.begin_tick(std::slice::from_ref(&on_it));
        core.finish_tick();
    }
    assert_eq!(task_mismatch(&core, robot).as_deref(), Some("ended_kept"));
}

/// A port whose protocol the fleet cannot read gets the long default; a
/// task that is not a held handover keeps the plain grace.
#[test]
fn a_stop_grace_without_a_protocol_is_the_long_default() {
    let (core, _host, robot, pick) = withdrawn_mid("pick");
    assert_eq!(core.stop_grace_ms(robot, pick), HANDSHAKE_STOP_FALLBACK_MS);
    assert_eq!(
        core.stop_grace_ms(Uuid::new_v4(), pick),
        ENDED_TASK_GRACE_MS,
        "another robot"
    );
    assert_eq!(
        core.stop_grace_ms(robot, Uuid::new_v4()),
        ENDED_TASK_GRACE_MS
    );
}

/// A robot traffic holds that reports it is not holding still is paused
/// again: once it has reported so for a second, then once a second, not
/// every tick, and no more once it holds still.
#[test]
fn a_robot_traffic_holds_that_does_not_hold_still_is_paused_again() {
    let mut core = core_with_world();
    let robot = Uuid::new_v4();
    core.paused.insert(robot);
    let moving = input(robot, 0.0, 0.0, false);
    let per_second = HOLD_RESEND_EVERY_MS / DEFAULT_TICK_DT_MS;
    let mut pauses = Vec::new();
    for tick in 0..=(2 * per_second) {
        let decision = core.begin_tick(std::slice::from_ref(&moving));
        core.finish_tick();
        if sent_to(&decision, robot, &Interrupt::Pause) {
            pauses.push(tick);
        }
    }
    assert_eq!(
        pauses,
        vec![per_second, 2 * per_second],
        "a second after it disagrees, then once a second"
    );

    let mut holding = moving;
    holding.paused = true;
    for _ in 0..=(2 * HOLD_RESEND_EVERY_MS / DEFAULT_TICK_DT_MS) {
        let decision = core.begin_tick(std::slice::from_ref(&holding));
        core.finish_tick();
        assert!(!sent_to(&decision, robot, &Interrupt::Pause));
    }
}

/// A robot traffic let go that still holds still is resumed again, at the
/// same pace.
#[test]
fn a_robot_traffic_let_go_that_still_holds_still_is_resumed_again() {
    let mut core = core_with_world();
    let robot = Uuid::new_v4();
    let mut holding = input(robot, 0.0, 0.0, false);
    holding.paused = true;
    let per_second = HOLD_RESEND_EVERY_MS / DEFAULT_TICK_DT_MS;
    let mut resumes = Vec::new();
    for tick in 0..=(2 * per_second) {
        let decision = core.begin_tick(std::slice::from_ref(&holding));
        core.finish_tick();
        if sent_to(&decision, robot, &Interrupt::Resume) {
            resumes.push(tick);
        }
        assert!(!sent_to(&decision, robot, &Interrupt::Pause));
    }
    assert_eq!(resumes, vec![per_second, 2 * per_second]);
}

/// A silent robot cannot hear the hold, and a robot that holds still as
/// traffic holds it is sent nothing.
#[test]
fn a_silent_or_agreeing_robot_is_sent_nothing_again() {
    let mut core = core_with_world();
    let held = Uuid::new_v4();
    let free = Uuid::new_v4();
    core.paused.insert(held);
    let mut silent = input(held, 0.0, 0.0, false);
    silent.silent = true;
    let driving = input(free, 0.0, 0.0, false);
    for _ in 0..=(2 * HOLD_RESEND_EVERY_MS / DEFAULT_TICK_DT_MS) {
        let decision = core.begin_tick(&[silent.clone(), driving.clone()]);
        core.finish_tick();
        for robot in [held, free] {
            assert!(!sent_to(&decision, robot, &Interrupt::Pause));
            assert!(!sent_to(&decision, robot, &Interrupt::Resume));
        }
    }
}

/// A robot keeping local time at another offset than the fleet host is
/// reported and still given work.
#[test]
fn another_local_offset_is_reported_and_holds_nothing_back() {
    let mut core = core_with_world();
    let (mission, _) = nav_mission_to("M");
    core.submit_mission(mission).unwrap();
    let robot = Uuid::new_v4();
    let mut r = clocked(robot, 10_000, 0);
    r.handover.report.utc_offset_s = Some(3_600);
    r.handover.heard_utc_offset_s = Some(32_400);
    let decision = core.begin_tick(&[r]);
    assert_eq!(decision.dispatches.len(), 1);
    let alarm = standing(&core, UTC_OFFSET_MISMATCH_CODE, robot).expect("raised");
    assert_eq!(alarm.grade, AlarmGrade::Caution);
    assert_eq!(alarm.params["robot"], "+01:00");
    assert_eq!(alarm.params["fleet"], "+09:00");
}

/// A held order stands as a `Manual` Warning on the order, not the robot,
/// for as long as it is held, and clears once it resumes.
#[test]
fn a_held_order_stands_as_an_alarm_until_it_resumes() {
    let (mut core, _host, carrier, mission) = held_transport();
    let alarm = order_alarm_on(&core, order_alarm::HELD_CODE, mission).expect("stands");
    assert_eq!(alarm.grade, AlarmGrade::Warning);
    assert_eq!(alarm.recovery, AlarmRecovery::Auto);
    assert_eq!(alarm.origin, AlarmOrigin::Control);
    assert_eq!(alarm.params.get("order").map(String::as_str), Some("MES-H"));
    assert!(core.event_log().events().iter().any(|e| matches!(e,
        ProbeEvent::AlarmRaised { alarm_code, standing: true, .. }
            if alarm_code == order_alarm::HELD_CODE)));

    core.begin_tick(&[input(carrier, 20.0, 0.0, true)]);
    assert!(
        order_alarm_on(&core, order_alarm::HELD_CODE, mission).is_some(),
        "held still: it stays"
    );

    assert_eq!(core.resume_held(mission), Ok(carrier));
    core.begin_tick(&[input(carrier, 20.0, 0.0, true)]);
    assert!(order_alarm_on(&core, order_alarm::HELD_CODE, mission).is_none());
    assert!(cleared(&core, order_alarm::HELD_CODE));
}

/// Settled by a person, the order ends and its alarm clears.
#[test]
fn a_settled_held_order_clears_its_alarm() {
    let (mut core, _host, carrier, mission) = held_transport();
    let order = core
        .order_of_mission(mission)
        .expect("an order")
        .to_string();
    core.settle_held(mission, &Settlement::Delivered).unwrap();
    core.begin_tick(&[input(carrier, 20.0, 0.0, true)]);
    assert!(
        !core.active_alarms().any(|a| a.source == order),
        "nothing stands on a settled order"
    );
    assert!(cleared(&core, order_alarm::HELD_CODE));
}

/// A transport whose payload outstays its one-second exposure limit on the
/// way to the drop: held as overdue. Returns the core, the carrier and the
/// held mission.
fn held_over_its_deadline() -> (FleetCore, Uuid, Uuid) {
    let mut core = core_with_world();
    declare_pallet(&mut core, Some(1));
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host));
    core.submit_order(transport_order(), "MES-HD").unwrap();
    let carrier = Uuid::new_v4();
    let d1 = core.begin_tick(&[input(carrier, 0.0, 0.0, true)]);
    let pickup = d1.dispatches[0].task_uuid;
    core.confirm_dispatch(pickup, carrier);
    core.finish_tick();
    let mut done = input(carrier, 10.0, 0.0, true);
    done.task_events.push(RobotTaskEvent::TaskStarted {
        robot_id: carrier,
        task_id: pickup,
    });
    done.task_events.push(RobotTaskEvent::TaskCompleted {
        robot_id: carrier,
        task_id: pickup,
    });
    let d2 = core.begin_tick(&[done]);
    let delivery = d2.dispatches[0].task_uuid;
    core.confirm_dispatch(delivery, carrier);
    core.finish_tick();
    for _ in 0..8 {
        core.begin_tick(&[input(carrier, 15.0, 0.0, false)]);
        if !core.held().is_empty() {
            break;
        }
    }
    let mission = core
        .held()
        .keys()
        .next()
        .expect("held over its deadline")
        .as_uuid();
    (core, carrier, mission)
}

/// An order held because it overran its deadline stands as a Danger deadline
/// alarm beside the hold; both clear once it is settled.
#[test]
fn an_order_held_over_its_deadline_stands_until_it_is_settled() {
    let (mut core, carrier, mission) = held_over_its_deadline();
    let deadline =
        order_alarm_on(&core, order_alarm::DEADLINE_CODE, mission).expect("deadline stands");
    assert_eq!(deadline.grade, AlarmGrade::Danger);
    assert_eq!(deadline.recovery, AlarmRecovery::Auto);
    assert!(order_alarm_on(&core, order_alarm::HELD_CODE, mission).is_some());

    core.settle_held(mission, &Settlement::Delivered).unwrap();
    core.begin_tick(&[input(carrier, 15.0, 0.0, true)]);
    assert!(order_alarm_on(&core, order_alarm::DEADLINE_CODE, mission).is_none());
    assert!(cleared(&core, order_alarm::DEADLINE_CODE));
}

/// An overdue order a person settles elsewhere ends on the timeline once, as
/// an unheld overdue order does, and with no alarm beside its deadline one.
#[test]
fn an_overdue_held_order_settled_elsewhere_ends_on_the_timeline() {
    let (mut core, _carrier, mission) = held_over_its_deadline();
    core.settle_held(mission, &Settlement::Unknown).unwrap();
    let names = event_names(&core);
    assert_eq!(names.iter().filter(|n| **n == "OrderFailed").count(), 1);
    assert!(order_alarm_on(&core, order_alarm::FAILED_CODE, mission).is_none());
}

/// A withdrawn order a person settles ends on the timeline once, cancelled.
#[test]
fn a_withdrawn_held_order_settled_ends_on_the_timeline() {
    let (mut core, host, carrier, delivery) = transport_past_the_pickup();
    holds_when_withdrawn(&mut core);
    report(
        &mut core,
        carrier,
        vec![RobotTaskEvent::TaskStarted {
            robot_id: carrier,
            task_id: delivery,
        }],
    );
    host.cancel("MES-H");
    report(&mut core, carrier, Vec::new());
    let mission = core.held().keys().next().expect("held").as_uuid();
    assert!(!event_names(&core).contains(&"OrderCancelled"), "not yet");

    core.settle_held(mission, &Settlement::Unknown).unwrap();
    let names = event_names(&core);
    assert_eq!(names.iter().filter(|n| **n == "OrderCancelled").count(), 1);
}

/// Unreadable orders stand as one alarm that counts what is left, and clear
/// once a person settled the last.
#[test]
fn unreadable_orders_stand_until_the_last_is_settled() {
    let mut core = core_with_world();
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host));
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    core.note_unreadable_orders(vec![a, b]);
    let count = |core: &FleetCore| {
        core.active_alarms()
            .find(|x| x.code.as_str() == UNREADABLE_ORDERS_CODE && x.source == "fleet")
            .and_then(|x| x.params.get("count").cloned())
    };
    assert_eq!(count(&core).as_deref(), Some("2"));
    core.settle_unreadable(a, "MES-A", &Settlement::Unknown)
        .unwrap();
    assert_eq!(count(&core).as_deref(), Some("1"));
    core.settle_unreadable(b, "MES-B", &Settlement::Delivered)
        .unwrap();
    assert_eq!(count(&core), None);
    assert!(cleared(&core, UNREADABLE_ORDERS_CODE));
}

/// A robot driving a move of the fleet's own by releases, the fleet holding
/// no route for it, is not routed again where it stands: it drives the route
/// it was sent, and its release points into that one. Standing a whole tick
/// with no route, the move is sent again under a new id, routed afresh, once
/// the robot has let the old one go: left as it was, it would stand at the
/// end of what it was let on with no stall raised.
#[test]
fn a_move_driven_with_no_route_held_is_sent_again() {
    let mut core = core_with_world();
    let robot = Uuid::new_v4();
    let task = Uuid::new_v4();
    core.wait_moves.insert(
        robot,
        ParkMove {
            task,
            node: "B".to_owned(),
            accepted: true,
            keeps_off_ends: false,
            aside: false,
        },
    );
    let driving = RobotInput {
        reported_task: Some(task),
        reported_executing: Some(task),
        route_next: Some(1),
        release: Some(ReleaseHeld::dispatched(1)),
        ..handed_over(full_fidelity(robot, 0.0), CONTRACT_VERSION, &[])
    };
    let first = tick(&mut core, std::slice::from_ref(&driving)).dispatches;
    assert_eq!(core.wait_moves[&robot].task, task, "not yet sent again");
    assert!(
        !core.routes.contains_key(&robot),
        "not routed where it stands"
    );
    assert!(!first.iter().any(|d| d.robot_id == robot), "{first:?}");

    // Driving on, it is left to the end of what it was let on: let go on a
    // link, it would stop there.
    let mut moving = driving.clone();
    moving.drive.speed = 1.0;
    for _ in 0..3 {
        tick(&mut core, std::slice::from_ref(&moving));
    }
    assert_eq!(core.wait_moves[&robot].task, task, "not while it drives");

    // Standing with no route on two ticks running, it is let go under a new
    // id, sent only once the robot no longer drives the old one: it would
    // refuse a second drive.
    let mut held_back = tick(&mut core, std::slice::from_ref(&driving)).dispatches;
    held_back.extend(tick(&mut core, std::slice::from_ref(&driving)).dispatches);
    let again = core.wait_moves[&robot].task;
    assert_ne!(again, task, "sent again under a new id");
    assert!(
        !held_back.iter().any(|d| d.robot_id == robot),
        "{held_back:?}"
    );
    let let_go = RobotInput {
        reported_task: None,
        reported_executing: None,
        route_next: None,
        release: None,
        ..driving
    };
    let sent = tick(&mut core, std::slice::from_ref(&let_go)).dispatches;
    assert!(
        sent.iter()
            .any(|d| d.robot_id == robot && d.task_uuid == again),
        "{sent:?}"
    );
    assert!(core.routes.contains_key(&robot), "routed afresh");
}

/// Whatever move of its own the fleet holds for a robot, to a park node
/// before a swap, to a wait node or back onto the network, taken or not yet,
/// work naming the robot waits for the move: a robot is given one drive at a
/// time.
#[test]
fn work_naming_a_robot_waits_while_the_fleet_holds_a_move_of_its_own() {
    for kind in ["park", "wait", "rejoin"] {
        for accepted in [false, true] {
            let mut core = core_with_world();
            let robot = Uuid::new_v4();
            let own = move_to("M", accepted);
            let moves = match kind {
                "park" => &mut core.park_moves,
                "wait" => &mut core.wait_moves,
                _ => &mut core.rejoin_moves,
            };
            moves.insert(robot, own);
            order_naming_a_robot(&mut core);
            let idle = [named_robot(robot, 0.0, None)];
            for _ in 0..3 {
                let decision = tick(&mut core, &idle);
                let held: Vec<Uuid> = [&core.park_moves, &core.wait_moves, &core.rejoin_moves]
                    .into_iter()
                    .filter_map(|moves| moves.get(&robot).map(|m| m.task))
                    .collect();
                let sent = dispatched_to(&decision, robot);
                assert!(
                    held.is_empty() || sent.iter().all(|task| held.contains(task)),
                    "{kind}, accepted {accepted}: held {held:?}, sent {sent:?}"
                );
            }
        }
    }
}

/// A robot held for want of a route that is routed again in its last zone
/// has no zone left to wait for and is resumed.
#[test]
fn a_robot_held_for_want_of_a_route_is_let_go_in_its_last_zone() {
    let robot = Uuid::new_v4();
    let (mut core, task, route) = held_for_want_of_a_route(robot);
    let mut found = driving(robot, x_of(route.last().unwrap()), task);
    found.paused = true;

    let recovered = core.begin_tick(&[found]);

    assert!(core.route_of(robot).is_some(), "routed again");
    assert_eq!(routes_judged(&core), 1, "the route taken back");
    assert!(sent_to(&recovered, robot, &Interrupt::Resume));
    let resumes = recovered
        .interrupts
        .iter()
        .filter(|i| i.robot_id == robot && i.interrupt == Interrupt::Resume)
        .count();
    assert_eq!(resumes, 1, "one Resume, not one per way it was let go");
    assert!(!core.paused.contains(&robot));
}

/// A robot that drives by releases, held for want of a route while it was
/// lost, has its drive called off once a route can be found, and is resumed
/// once it answers: traffic neither pauses nor resumes such a robot, so no
/// other edge would let it go. Its drive then goes out again on a route it
/// is sent. See ADR-103.
#[test]
fn a_robot_driving_by_releases_held_for_want_of_a_route_is_let_go() {
    let robot = Uuid::new_v4();
    let (mut core, task, route) = held_for_want_of_a_route(robot);
    let mut found = handed_over(driving(robot, x_of(&route[0]), task), CONTRACT_VERSION, &[]);
    found.paused = true;
    found.route_next = Some(1);
    found.release = Some(ReleaseHeld::dispatched(0));
    found.reported_executing = Some(task);

    let called_off = core.begin_tick(std::slice::from_ref(&found));
    core.finish_tick();
    assert!(sent_to(
        &called_off,
        robot,
        &Interrupt::CancelTask { task_id: task }
    ));
    assert!(!sent_to(&called_off, robot, &Interrupt::Resume));
    assert!(core.route_of(robot).is_none(), "not routed where it stands");

    let answered = RobotInput {
        task_events: vec![probe_fleet_interface::RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: task,
            error: probe_fleet_interface::CANCELLED.to_owned(),
            handshake: None,
            attempt: 0,
        }],
        reported_task: None,
        reported_executing: None,
        route_next: None,
        release: None,
        ..found.clone()
    };
    let mut resumes = 0;
    for input in [
        answered,
        RobotInput {
            reported_task: None,
            reported_executing: None,
            route_next: None,
            release: None,
            ..found
        },
    ] {
        let d = core.begin_tick(std::slice::from_ref(&input));
        core.finish_tick();
        resumes += d
            .interrupts
            .iter()
            .filter(|i| i.robot_id == robot && i.interrupt == Interrupt::Resume)
            .count();
    }
    assert_eq!(resumes, 1, "resumed once");
    assert!(!core.paused.contains(&robot));
}

/// A robot that drives by releases and still reports holding still after
/// its Resume landed is resumed again, once a second, as any robot traffic
/// let go: it holds still on the fleet's own Pause. See ADR-088 and
/// ADR-103.
#[test]
fn a_robot_driving_by_releases_still_held_after_its_resume_is_resumed_again() {
    let robot = Uuid::new_v4();
    let (mut core, task, route) = held_for_want_of_a_route(robot);
    // Found again with its route kept: taken back as recorded, no call off.
    core.find_task_mut(task)
        .unwrap()
        .record_route(route.clone());
    let mut still = handed_over(driving(robot, x_of(&route[0]), task), CONTRACT_VERSION, &[]);
    still.paused = true;
    still.route_next = Some(1);
    still.release = Some(ReleaseHeld::dispatched(0));
    still.reported_executing = Some(task);
    assert!(sent_to(
        &core.begin_tick(std::slice::from_ref(&still)),
        robot,
        &Interrupt::Resume
    ));
    core.finish_tick();
    let mut again = 0;
    for _ in 0..3 {
        core.clock.advance(HOLD_RESEND_EVERY_MS).unwrap();
        let d = core.begin_tick(std::slice::from_ref(&still));
        core.finish_tick();
        assert!(!sent_to(&d, robot, &Interrupt::Pause));
        again += usize::from(sent_to(&d, robot, &Interrupt::Resume));
    }
    assert!(again >= 2, "resumed again: {again}");
}

/// A carrier that lost its delivery leg may still carry the payload it
/// picked up: the work is held for a person, not failed.
#[test]
fn a_carrier_that_came_back_without_its_delivery_is_held() {
    let (mut core, _host, carrier, delivery) = transport_past_the_pickup();
    core.set_claim_window_ms(1_000);

    let released = released_over(&mut core, 10, &[back_without(carrier, delivery, 10.0)]);
    let mission = core.missions()[0].id();
    assert!(core.held().contains_key(&mission), "held for a person");
    assert_eq!(released, vec![(carrier, delivery)]);
}

/// The tick period is 200 ms, so a 1 s exposure limit is crossed on the
/// sixth tick (intake stamps at 200 ms, deadline 1200 ms). Ticking without
/// completing the mission keeps the order live until the clock ends it.
#[test]
fn an_order_past_its_exposure_deadline_ends_as_deadline_exceeded() {
    let mut core = core_with_world();
    declare_pallet(&mut core, Some(1));
    let host = with_upstream(&mut core, "MES-DL");
    let robot = Uuid::new_v4();

    // Never confirm dispatch nor report task completion — the order stays
    // live, so only the deadline can end it.
    let mut ended = None;
    for _ in 0..6 {
        let decision = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        if core.orders()[0].order().state().is_terminal() {
            ended = Some(decision);
            break;
        }
    }
    assert!(ended.is_some(), "the order must be ended by its deadline");

    assert_eq!(
        core.orders()[0].order().state(),
        OrderState::DeadlineExceeded
    );
    let report = host.status_of("MES-DL").expect("a status was reported");
    assert_eq!(report.state, HostOrderState::DeadlineExceeded);
    assert_eq!(
        report.detail.as_deref(),
        Some("deadline exceeded"),
        "the upstream is told why"
    );
    // The ProbeEvent lane files it under OrderFailed (no deadline variant),
    // the same way a partial order does — the precise state rides the report.
    assert!(event_names(&core).contains(&"OrderFailed"));
    // An overrun ended here is noted with a Danger grade alongside it, but
    // nothing would clear it, so no alarm stands.
    assert!(
        core.event_log().events().iter().any(|e| matches!(e,
            ProbeEvent::AlarmRaised { alarm_code, grade, standing: false, .. }
                if alarm_code == "order_deadline_exceeded" && grade == "Danger")),
        "a deadline overrun is noted with a Danger grade"
    );
    assert!(
        !core
            .active_alarms()
            .any(|a| a.code.as_str() == order_alarm::DEADLINE_CODE),
        "an overrun that ended the order does not stand"
    );
    assert!(
        core.missions().iter().all(|m| m.state().is_terminal()),
        "an overdue order must not leave its work running"
    );
}

/// A clock past the error tolerance for the whole hold, which Solution's
/// resync did not set right, holds the robot back from new work until a
/// frame inside the tolerance comes.
#[test]
fn a_clock_off_past_the_hold_takes_no_new_work() {
    let mut core = core_with_world();
    let robot = Uuid::new_v4();
    let ticks = crate::readiness::CLOCK_ERROR_HOLDS_AFTER_MS / DEFAULT_TICK_DT_MS + 1;
    let mut heard = 10_000;
    for _ in 0..ticks {
        heard += 200;
        core.begin_tick(&[clocked(robot, heard, 6_000)]);
        core.finish_tick();
    }
    let (mission, task) = nav_mission_to("M");
    core.submit_mission(mission).unwrap();
    heard += 200;
    let held = core.begin_tick(&[clocked(robot, heard, 6_000)]);
    core.finish_tick();
    assert!(held.dispatches.is_empty(), "off past the hold");

    heard += 200;
    let set_right = core.begin_tick(&[clocked(robot, heard, 0)]);
    core.finish_tick();
    assert_eq!(set_right.dispatches.len(), 1, "inside the tolerance");
    assert_eq!(set_right.dispatches[0].task_uuid, task);
}

/// A zone a link runs through stands in the way even with neither end in
/// it: a robot about to cross it waits while another robot holds it, goes
/// when it is free, and once past it is not held for it.
#[test]
fn a_zone_a_link_runs_through_is_asked_for_before_entering() {
    let graph = RouteGraph::from_nodes_and_links(
        vec![node("A", 0.0, 0.0), node("B", 10.0, 0.0)],
        &[link("AB", "A", "B")],
    );
    let core_on = || {
        FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph.clone(), vec![square_zone("Z", 4.0, 6.0)])
    };
    let (robot, holder) = (Uuid::new_v4(), Uuid::new_v4());
    let paused = |verdicts: &[InterruptIntent]| {
        verdicts
            .iter()
            .any(|v| v.robot_id == robot && matches!(v.interrupt, Interrupt::Pause))
    };

    let mut core = core_on();
    core.routes.insert(robot, vec!["A".into(), "B".into()]);
    let verdicts = core.gate_traffic(&[
        input(robot, 0.0, 0.0, false),
        input(holder, 5.0, 0.0, false),
    ]);
    assert!(
        paused(&verdicts),
        "held out of the zone it is about to cross"
    );

    let mut core = core_on();
    core.routes.insert(robot, vec!["A".into(), "B".into()]);
    let verdicts = core.gate_traffic(&[input(robot, 0.0, 0.0, false)]);
    assert!(!paused(&verdicts), "a free zone is granted");

    let mut core = core_on();
    core.routes.insert(robot, vec!["A".into(), "B".into()]);
    let verdicts = core.gate_traffic(&[
        input(robot, 8.0, 0.0, false),
        input(holder, 5.0, 0.0, false),
    ]);
    assert!(!paused(&verdicts), "a zone behind it is not in its way");

    // Past A toward B, a zone between A and the robot is behind it too.
    let mut core = FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph.clone(), vec![square_zone("W", 1.0, 2.0)]);
    core.routes.insert(robot, vec!["A".into(), "B".into()]);
    let verdicts = core.gate_traffic(&[
        input(robot, 3.0, 0.0, false),
        input(holder, 1.5, 0.0, false),
    ]);
    assert!(!paused(&verdicts), "a zone it has driven past");
}

/// A robot held with a payload whose place is not settled takes no new work, work
/// naming it included, whatever that is. Once a person settles the hold, it goes out.
#[test]
fn a_held_robot_is_sent_work_that_names_it_once_the_hold_is_settled() {
    use probe_host_interface::{HostOrder, OrderIntent};
    let moving = HostOrder::moving("NEXT", "A").pinned_to(Some("R-1".to_owned()));
    let update = HostOrder::from_intent(
        "UPDATE",
        OrderIntent::SoftwareUpdate {
            release_id: "rel-9".to_owned(),
            robots: vec!["R-1".to_owned()],
        },
    );
    for order in [moving, update] {
        let (mut core, host, carrier, held) = held_transport_in(core_with_service_points());
        host.submit(order);
        let robot = with_serial(input(carrier, 20.0, 0.0, true), "R-1");
        for _ in 0..3 {
            let decision = core.begin_tick(std::slice::from_ref(&robot));
            core.finish_tick();
            assert!(decision.dispatches.is_empty(), "{:?}", decision.dispatches);
        }
        core.settle_held(held, &Settlement::Unknown).unwrap();
        let mut sent = 0;
        for _ in 0..2 {
            sent += core
                .begin_tick(std::slice::from_ref(&robot))
                .dispatches
                .len();
            core.finish_tick();
        }
        assert!(sent > 0, "nothing holds it back any more");
    }
}

/// `robot` heard at `step`, refusing to stop it.
fn at_its_step(robot: Uuid, step: Uuid) -> RobotInput {
    RobotInput {
        available: false,
        reported_task: Some(step),
        reported_executing: Some(step),
        ..loader(robot, 0.0)
    }
}

/// `robot` heard on no work, `step` on its list of finished ones.
fn done_with(robot: Uuid, step: Uuid) -> RobotInput {
    RobotInput {
        reported_completed: vec![step],
        ..loader(robot, 0.0)
    }
}

/// The upstream may withdraw a held order at any time, also while its robot has yet to end
/// the step it was told to stop, or is not heard. Off the step with the payload aboard, the
/// robot stays held until a person has seen to it, and the order ends for the withdrawal.
#[test]
fn a_held_order_withdrawn_mid_step_stays_for_a_person_with_its_payload_aboard() {
    for (cause, heard) in [
        (EndReason::UpstreamCancel, true),
        (EndReason::UpstreamCancel, false),
        (EndReason::DeadlineExceeded, true),
        (EndReason::OperatorCancel, true),
        (EndReason::TaskFailed, true),
    ] {
        let (mut core, host, robot, pick) = withdrawn_mid("pick");
        let mission = *core.held().keys().next().expect("held");
        let hold = core.held.get_mut(&mission).expect("held");
        hold.cause = cause;
        match cause {
            EndReason::DeadlineExceeded => hold.outcome = HeldOutcome::DeadlineExceeded,
            EndReason::TaskFailed => hold.outcome = HeldOutcome::MissionFailed,
            _ => {}
        }
        let busy = RobotInput {
            silent: !heard,
            ..at_its_step(robot, pick)
        };

        host.cancel("MES-H");
        for _ in 0..2 * ENDED_TASK_GRACE_MS / DEFAULT_TICK_DT_MS {
            tick(&mut core, std::slice::from_ref(&busy));
        }
        assert_eq!(order_state(&core, "MES-H"), OrderState::Processing);
        assert_eq!(
            core.held().len(),
            1,
            "{cause:?}: a person may settle it yet"
        );
        assert_eq!(task_mismatch(&core, robot), None, "it ends its handshake");
        assert_eq!(
            core.resume_held(mission.as_uuid()),
            Err(HoldError::NotResumable),
            "{cause:?}: nobody wants the work any more"
        );

        for _ in 0..3 {
            tick(&mut core, &[done_with(robot, pick)]);
        }
        assert_eq!(core.held()[&mission].place, PayloadPlace::OnRobot { robot });
        assert_eq!(order_state(&core, "MES-H"), OrderState::Processing);
        assert!(!takes_new_work(&mut core, robot), "{cause:?}");
        core.settle_held(mission.as_uuid(), &Settlement::Unknown)
            .expect("held");
        let (state, reason, _) = ending_of(&host);
        assert_eq!(state, HostOrderState::Cancelled, "{cause:?}");
        assert_eq!(reason, Some(HostEndReason::UpstreamCancel), "{cause:?}");
    }
}

/// How the step ended may come a tick behind the state that shows the robot off it: the
/// order withdrawn meanwhile, in the very tick of that state too, goes by that word, also
/// where the robot's sensor reads empty by then. A payload the failed pick left aboard is for
/// a person; left at the equipment, the order ends.
#[test]
fn a_held_order_withdrawn_mid_step_hears_how_the_step_failed() {
    use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
    for (as_it_leaves, aboard) in [(false, true), (true, true), (false, false), (true, false)] {
        let (mut core, host, robot, pick) = withdrawn_mid("pick");
        if !as_it_leaves {
            host.cancel("MES-H");
        }
        tick(&mut core, &[at_its_step(robot, pick)]);
        if as_it_leaves {
            host.cancel("MES-H");
        }
        let off = RobotInput {
            reported_load: (!aboard).then_some(false),
            ..loader(robot, 0.0)
        };
        tick(&mut core, std::slice::from_ref(&off));
        let case = format!("as it leaves the step: {as_it_leaves}, aboard: {aboard}");
        assert_eq!(core.held().len(), 1, "{case}");
        let (phase, holder) = if aboard {
            (TransferPhase::After, PayloadHolder::Robot)
        } else {
            (TransferPhase::Before, PayloadHolder::Equipment)
        };
        let mut says = off;
        says.task_events.push(RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: pick,
            error: probe_fleet_interface::HANDSHAKE.into(),
            handshake: Some(handshake_report(phase, holder)),
            attempt: 0,
        });
        tick(&mut core, &[says]);
        if aboard {
            let hold = core.held().values().next().expect("held");
            assert_eq!(hold.place, PayloadPlace::OnRobot { robot }, "{case}");
            assert_eq!(
                order_state(&core, "MES-H"),
                OrderState::Processing,
                "{case}"
            );
        } else {
            assert!(core.held().is_empty(), "{case}");
            let (state, _, place) = ending_of(&host);
            assert_eq!(state, HostOrderState::Cancelled, "{case}");
            assert_ne!(place, Some(HostPayloadLocation::Unknown), "{case}");
        }
    }
}

/// A robot people took off the roster never says how its step ended, and may have the payload
/// aboard: the order withdrawn meanwhile stands as a held order until a person settles it.
#[test]
fn a_held_order_withdrawn_mid_step_stays_for_a_person_where_its_robot_is_gone() {
    let (mut core, host, robot, pick) = withdrawn_mid("pick");
    let mission = core.held().keys().next().expect("held").as_uuid();
    let unheard = RobotInput {
        silent: true,
        ..at_its_step(robot, pick)
    };
    host.cancel("MES-H");
    tick(&mut core, std::slice::from_ref(&unheard));
    assert!(order_alarm_on(&core, order_alarm::HELD_CODE, mission).is_some());
    assert!(core.robots_held_for().any(|held| held == robot));
    core.robot_taken_off(robot, 0);
    for inputs in [&[unheard][..], &[]] {
        tick(&mut core, inputs);
        assert_eq!(order_state(&core, "MES-H"), OrderState::Processing);
        assert!(order_alarm_on(&core, order_alarm::HELD_CODE, mission).is_some());
    }
    core.settle_held(mission, &Settlement::Unknown)
        .expect("held");
    let (state, reason, _) = ending_of(&host);
    assert_eq!(state, HostOrderState::Cancelled);
    assert_eq!(reason, Some(HostEndReason::UpstreamCancel));
}

/// That the upstream withdrew a held order is read back with its hold, so a restarted fleet
/// ends it once the robot is off the step with nothing aboard. A hold written without that
/// word stays for a person.
#[test]
fn a_held_order_withdrawn_mid_step_is_still_withdrawn_after_a_restart() {
    for written_before in [false, true] {
        let (mut before, host, robot, pick) = withdrawn_mid("pick");
        host.cancel("MES-H");
        let busy = at_its_step(robot, pick);
        tick(&mut before, std::slice::from_ref(&busy));
        let snapshot = if written_before {
            let mut row = before.order_ledger_rows(&[busy]).remove(0);
            let holds = row.bindings["holds"].as_object_mut().expect("holds");
            for hold in holds.values_mut() {
                let hold = hold.as_object_mut().expect("a hold");
                assert!(hold.remove("withdrawn").is_some(), "{hold:?}");
            }
            let row = crate::persist::StoredOrder::from(row);
            crate::persist::FleetPersistSnapshot::from_stored([row]).0
        } else {
            through_the_ledger(&before, &[busy])
        };

        let mut core = core_with_world();
        let host = crate::host_queue::QueuedHost::new("mes", HostSystem::Mes);
        core.set_host(Box::new(host.clone()));
        core.restore(snapshot);
        let unheard = RobotInput {
            heard: false,
            ..loader(robot, 0.0)
        };
        tick(&mut core, &[unheard]);
        assert_eq!(core.held().len(), 1);
        let empty = RobotInput {
            reported_load: Some(false),
            ..loader(robot, 0.0)
        };
        for _ in 0..2 {
            tick(&mut core, std::slice::from_ref(&empty));
        }
        if written_before {
            assert_eq!(core.held().len(), 1, "for a person");
            continue;
        }
        assert_eq!(ending_of(&host).0, HostOrderState::Cancelled);
    }
}

/// Work of a quarantined order that its robot may have, its answer still to come, is taken
/// from the robot like work it is known to have: the robot is told to stop it, and its
/// answer takes nothing up.
#[test]
fn a_quarantined_order_takes_back_the_dispatch_that_had_no_answer() {
    for answered in [true, false] {
        let mut core = core_with_world();
        let order = transport_order();
        let order_id = order.id().as_uuid();
        core.submit_order(order, "MES-Q").unwrap();
        let robot = Uuid::new_v4();
        let task = tick(&mut core, &[full_fidelity(robot, 0.0)]).dispatches[0].task_uuid;
        if answered {
            core.confirm_dispatch(task, robot);
        } else {
            core.dispatch_unanswered(task, robot);
        }

        let (held, stops) = core.quarantine_order(order_id);
        assert_eq!(held, 1);
        assert_eq!(stops, [(robot, task)], "{answered}");
        assert_eq!(step_state(&core, task), TaskState::Cancelled);
        let on_it = RobotInput {
            available: false,
            reported_task: Some(task),
            reported_executing: Some(task),
            ..full_fidelity(robot, 5.0)
        };
        let told = tick(&mut core, &[on_it]);
        assert!(stop_sent(&told, robot, task), "{answered}");
        assert_eq!(core.robot_of_task(task), None, "{answered}: not taken up");
        assert_eq!(core.held().len(), 1);
    }
}

/// Nothing the robot leaves unsaid ends a held order the upstream withdrew: neither its first
/// words after it was not heard, nor that it names no work while it drives, nor, where it has
/// no load sensor, that it is off the step. One whose sensor reads empty has nothing aboard.
#[test]
fn a_held_order_withdrawn_mid_step_waits_for_a_word_that_counts() {
    let (mut core, host, robot, pick) = withdrawn_mid("pick");
    host.cancel("MES-H");
    tick(&mut core, &[at_its_step(robot, pick)]);
    let empty = RobotInput {
        reported_load: Some(false),
        ..loader(robot, 0.0)
    };
    let settling = RobotInput {
        settling: true,
        ..empty.clone()
    };
    let mut drives = empty.clone();
    drives.drive.speed = 0.4;
    for unsaid in [settling, drives, loader(robot, 0.0)] {
        for _ in 0..5 {
            tick(&mut core, std::slice::from_ref(&unsaid));
        }
        assert_eq!(core.held().len(), 1);
    }
    for _ in 0..2 {
        tick(&mut core, std::slice::from_ref(&empty));
    }
    let (state, _, place) = ending_of(&host);
    assert_eq!(state, HostOrderState::Cancelled);
    assert_eq!(place, Some(HostPayloadLocation::Unknown));
}

/// A drop finished after the upstream withdrew an overdue order closes the hold: the order
/// ends for the withdrawal, its payload delivered.
#[test]
fn an_overdue_held_order_withdrawn_mid_drop_ends_for_the_withdrawal() {
    let (mut core, host, robot, drop) = withdrawn_mid("drop");
    let hold = core.held.values_mut().next().expect("held");
    hold.cause = EndReason::DeadlineExceeded;
    hold.outcome = HeldOutcome::DeadlineExceeded;
    host.cancel("MES-H");
    tick(&mut core, &[at_its_step(robot, drop)]);
    tick(&mut core, &[done_with(robot, drop)]);
    assert_eq!(
        ending_of(&host),
        (
            HostOrderState::Cancelled,
            Some(HostEndReason::UpstreamCancel),
            Some(HostPayloadLocation::Destination {
                target: Some("P-DST".into())
            })
        )
    );
    assert!(!core.laden.contains(&robot));
}

/// Read back by a fleet whose roster does not name its robot, a held order the upstream
/// withdrew stays for a person past the claim window too: that robot may have the payload.
#[test]
fn a_held_order_withdrawn_mid_step_stays_where_no_roster_names_its_robot_after_a_restart() {
    let (mut before, host, robot, pick) = withdrawn_mid("pick");
    host.cancel("MES-H");
    let busy = at_its_step(robot, pick);
    tick(&mut before, std::slice::from_ref(&busy));
    let mut snapshot = through_the_ledger(&before, &[busy]);
    snapshot.fleet_state.clear();

    let mut core = core_with_world();
    core.set_claim_window_ms(1_000);
    let host = crate::host_queue::QueuedHost::new("mes", HostSystem::Mes);
    core.set_host(Box::new(host.clone()));
    core.restore(snapshot);
    tick(&mut core, &[]);
    assert_eq!(core.held().len(), 1);
    for _ in 0..=2_000 / DEFAULT_TICK_DT_MS {
        tick(&mut core, &[]);
    }
    let mission = core.held().keys().next().expect("held").as_uuid();
    assert!(order_alarm_on(&core, order_alarm::HELD_CODE, mission).is_some());
    core.settle_held(mission, &Settlement::Unknown)
        .expect("held");
    assert_eq!(ending_of(&host).0, HostOrderState::Cancelled);
}

/// A quarantined order the upstream withdraws ends at once where no robot had any of it, and
/// where one may have, once that robot is heard without it.
#[test]
fn a_quarantined_order_withdrawn_ends_once_no_robot_may_have_it() {
    for sent in [false, true] {
        let mut core = core_with_world();
        let host = with_upstream(&mut core, "MES-H");
        let robot = Uuid::new_v4();
        let here = full_fidelity(robot, 0.0);
        let task = tick(&mut core, std::slice::from_ref(&here)).dispatches[0].task_uuid;
        if sent {
            core.dispatch_unanswered(task, robot);
        }
        let order = core.orders()[0].order().id().as_uuid();
        assert_eq!(core.quarantine_order(order).0, 1);
        host.cancel("MES-H");
        if sent {
            let unheard = RobotInput {
                silent: true,
                ..here.clone()
            };
            tick(&mut core, &[unheard]);
            assert_eq!(order_state(&core, "MES-H"), OrderState::Processing);
            tick(&mut core, std::slice::from_ref(&here));
        }
        tick(&mut core, &[here]);
        assert_eq!(order_state(&core, "MES-H"), OrderState::Cancelled, "{sent}");
        assert!(core.held().is_empty());
    }
}

/// A quarantined order holds no robot where its first dispatch had no answer yet. Withdrawn by
/// the upstream, it stays open while a robot says it is on that work, heard or not since, and
/// ends once the robot is off it, or is off the roster and not heard.
#[test]
fn a_quarantined_order_withdrawn_waits_for_the_robot_that_turns_out_to_have_it() {
    for taken_off in [false, true] {
        let mut core = core_with_world();
        let host = with_upstream(&mut core, "MES-H");
        let robot = Uuid::new_v4();
        let here = full_fidelity(robot, 0.0);
        let task = tick(&mut core, std::slice::from_ref(&here)).dispatches[0].task_uuid;
        core.dispatch_unanswered(task, robot);
        let order = core.orders()[0].order().id().as_uuid();
        assert_eq!(core.quarantine_order(order).0, 1);
        let on_it = RobotInput {
            available: false,
            reported_task: Some(task),
            reported_executing: Some(task),
            ..here.clone()
        };
        let unheard = RobotInput {
            silent: true,
            ..on_it.clone()
        };
        host.cancel("MES-H");
        for says in [&on_it, &on_it, &unheard] {
            tick(&mut core, std::slice::from_ref(says));
            assert_eq!(order_state(&core, "MES-H"), OrderState::Processing);
            assert_eq!(core.held().len(), 1, "a person may settle it yet");
        }
        let last = if taken_off {
            core.robot_taken_off(robot, 0);
            unheard
        } else {
            here
        };
        for _ in 0..2 {
            tick(&mut core, std::slice::from_ref(&last));
        }
        assert_eq!(
            order_state(&core, "MES-H"),
            OrderState::Cancelled,
            "{taken_off}"
        );
        assert!(core.held().is_empty());
        if !taken_off {
            assert!(takes_new_work(&mut core, robot), "nothing was aboard yet");
        }
    }
}

/// A person sends the payload of an order nobody wants any more elsewhere, and that drive
/// fails too. It is held as one the upstream withdrew still: whatever stopped the drive, the
/// order ends for the withdrawal, by itself once the payload is off the robot.
#[test]
fn a_withdrawn_hold_sent_elsewhere_is_withdrawn_still_once_that_drive_fails() {
    for withdrawn_first in [false, true] {
        let (mut core, host, carrier, delivery) = transport_past_the_pickup();
        holds_when_withdrawn(&mut core);
        let failed = |task: Uuid, attempt: u32| RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: carrier,
            task_id: task,
            error: "blocked".into(),
            handshake: None,
            attempt,
        };
        if !withdrawn_first {
            report(&mut core, carrier, vec![failed(delivery, 0)]);
        }
        host.cancel("MES-H");
        report(&mut core, carrier, Vec::new());
        let mission = *core.held().keys().next().expect("held");
        if withdrawn_first {
            // The robot stops for the cancel.
            report(&mut core, carrier, vec![failed(delivery, 0)]);
        }
        assert_eq!(
            core.redirect_held(mission.as_uuid(), "A", None, &[]),
            Ok(carrier)
        );
        let sent = core.begin_tick(&[input(carrier, 10.0, 0.0, true)]);
        let drive = sent.dispatches[0].task_uuid;
        core.confirm_dispatch(drive, carrier);
        core.finish_tick();
        report(&mut core, carrier, vec![failed(drive, 0)]);
        let hold = core.held().get(&mission).expect("held again");
        assert!(hold.withdrawn, "withdrawn first: {withdrawn_first}");
        assert!(matches!(hold.outcome, HeldOutcome::Cancelled { .. }));

        let empty = RobotInput {
            reported_load: Some(false),
            ..input(carrier, 10.0, 0.0, true)
        };
        for _ in 0..5 {
            tick(&mut core, std::slice::from_ref(&empty));
        }
        assert_eq!(order_state(&core, "MES-H"), OrderState::Cancelled);
        let (state, reason, _) = ending_of(&host);
        assert_eq!(state, HostOrderState::Cancelled);
        assert_eq!(reason, Some(HostEndReason::UpstreamCancel));
    }
}
