//! What a report and a held row say of a payload's place beside the place itself: what
//! says it, since when, and the node its robot stands at.

use super::super::tests::{
    core_with_world, ends, fail_handover, handshake_report, held_transport, held_transport_in,
    input, labelled_port, line_world, loader, pinned, report, rf_loader, run_dispatches,
    steps_order, through_the_ledger, transport_past_the_pickup_in, with_upstream, withdrawn_mid,
    withdrawn_mid_step,
};
use super::super::{
    Ending, ExceptionReport, FleetCore, HostOrderState, LadenCancel, ProtocolExecutor,
    RobotTaskEvent, Settlement, SitePolicy, Uuid, WorldContext,
};
use crate::host_queue::QueuedHost;
use crate::payload_hold::{Hold, PayloadEvidence, PayloadFound, judge_handshake};
use crate::task::Task;
use crate::wire::HeldMission;
use probe_fleet_interface::equipment::{
    HandshakeCause, HandshakeFailure, PayloadHolder, TransferPhase,
};
use probe_host_interface::{
    HostPayloadEvidence, HostPayloadGrounds, HostPayloadLocation, HostStepKind,
};

fn at_1000() -> u64 {
    1_000
}

fn at_2000() -> u64 {
    2_000
}

/// A core on the line world whose upstream hears of holds, at wall clock 1000.
fn notifying() -> FleetCore {
    let mut core = core_with_world();
    core.set_site_policy(SitePolicy {
        exception_report: ExceptionReport::Notify,
        ..SitePolicy::default()
    });
    core.set_wall_clock(at_1000);
    core
}

/// The one held row.
fn row(core: &FleetCore) -> HeldMission {
    let mut rows = core.held_missions();
    assert_eq!(rows.len(), 1);
    rows.remove(0)
}

/// What the row says of its place: the evidence and since when.
fn evidence(core: &FleetCore) -> (Option<String>, Option<u64>) {
    let row = row(core);
    (row.evidence, row.known_at_ms)
}

/// The node the row says its robot stands at.
fn node(core: &FleetCore) -> Option<String> {
    row(core).place.node_id
}

fn by(evidence: &str, at_ms: u64) -> (Option<String>, Option<u64>) {
    (Some(evidence.to_owned()), Some(at_ms))
}

/// The grounds of the latest report to the upstream.
fn told(host: &QueuedHost) -> Option<HostPayloadGrounds> {
    host.status_of("MES-H").expect("a report").payload_grounds
}

fn grounds(node: Option<&str>, evidence: HostPayloadEvidence, at_ms: u64) -> HostPayloadGrounds {
    HostPayloadGrounds {
        node_id: node.map(str::to_owned),
        evidence: Some(evidence),
        known_at_ms: Some(at_ms),
    }
}

/// A drive that failed past a pick the fleet saw no signals of: the payload is aboard by
/// how far the work got, and the robot stands at B.
#[test]
fn a_payload_inferred_from_the_work_says_progress() {
    let (core, host, _carrier, _mission) = held_transport_in(notifying());
    assert_eq!(evidence(&core), by("progress", 1_000));
    assert_eq!(node(&core).as_deref(), Some("B"));
    assert_eq!(
        told(&host),
        Some(grounds(Some("B"), HostPayloadEvidence::Progress, 1_000))
    );
}

#[test]
fn a_hold_keeps_its_time_while_its_evidence_stands() {
    let (mut core, _host, carrier, _mission) = held_transport_in(notifying());
    core.set_wall_clock(at_2000);
    report(&mut core, carrier, Vec::new());
    assert_eq!(evidence(&core), by("progress", 1_000));
}

/// The node is where the robot stands as the row is made: a person may have moved it. A
/// robot that is not localized, or not heard any more, stands at no node the fleet can
/// name.
#[test]
fn the_row_names_the_node_the_robot_stands_at_now() {
    let (mut core, _host, carrier, _mission) = held_transport_in(notifying());
    core.begin_tick(&[input(carrier, 10.0, 0.0, true)]);
    core.finish_tick();
    assert_eq!(node(&core).as_deref(), Some("M"));

    let mut lost = input(carrier, 10.0, 0.0, true);
    lost.localized = false;
    core.begin_tick(&[lost]);
    core.finish_tick();
    assert_eq!(node(&core), None);
    assert_eq!(evidence(&core), by("progress", 1_000));

    let mut quiet = input(carrier, 10.0, 0.0, false);
    quiet.silent = true;
    core.begin_tick(&[quiet]);
    core.finish_tick();
    assert_eq!(node(&core), None);
}

#[test]
fn a_place_nobody_knows_has_no_evidence_time_or_node() {
    let failed = handshake_report(TransferPhase::During, PayloadHolder::Unknown);
    let (mut core, _host) = fail_handover("pick", Some(&failed));
    core.set_wall_clock(at_1000);
    assert_eq!(row(&core).place.kind, "unknown");
    assert_eq!(evidence(&core), (None, None));
    assert_eq!(node(&core), None);

    let (mut core, host, _carrier, mission) = held_transport_in(notifying());
    core.settle_held(mission, &Settlement::Unknown).unwrap();
    let last = host.status_of("MES-H").expect("a report");
    assert_eq!(last.payload_location, Some(HostPayloadLocation::Unknown));
    assert_eq!(last.payload_grounds, None);
}

/// What a failed transfer's report says is on the word of the sensor it names. What a robot
/// finds at the port, looking from outside it, is no reading of the payload on the robot.
#[test]
fn a_failed_transfers_report_says_which_sensor() {
    use HandshakeCause::{EquipmentDelay, PayloadAbsent, PlaceOccupied};
    use PayloadHolder::{Equipment, Robot, Unknown};
    use TransferPhase::{After, Before};
    for (kind, phase, cause, holder, expected) in [
        ("pick", After, EquipmentDelay, Robot, "progress"),
        ("drop", Before, EquipmentDelay, Robot, "robot_sensor"),
        (
            "pick",
            Before,
            EquipmentDelay,
            Equipment,
            "equipment_sensor",
        ),
        ("drop", After, EquipmentDelay, Equipment, "progress"),
        ("pick", Before, PayloadAbsent, Unknown, "progress"),
        ("drop", Before, PlaceOccupied, Unknown, "progress"),
        ("drop", Before, PlaceOccupied, Equipment, "progress"),
        ("drop", Before, PlaceOccupied, Robot, "robot_sensor"),
    ] {
        let mut failed = handshake_report(phase, holder);
        failed.cause = Some(cause);
        let (core, host) = fail_handover(kind, Some(&failed));
        let case = format!("{kind} {phase:?} {cause:?} {holder:?}");
        // Held, the row says it; off the robot, the order ends and its report does.
        let got = if core.held().is_empty() {
            let grounds = told(&host).and_then(|g| g.evidence);
            grounds.map(|e| serde_json::to_value(e).unwrap())
        } else {
            row(&core).evidence.map(serde_json::Value::from)
        };
        assert_eq!(got, Some(serde_json::json!(expected)), "{case}");
    }
}

/// A transfer that failed once the payload had landed says where the transfer took it, read by
/// a sensor or not: only what a sensor of the robot or the equipment told rests on it.
#[test]
fn a_payload_that_landed_rests_on_a_sensor_only_where_one_read_it() {
    use HandshakeCause::{EquipmentDelay, NoSignal};
    use PayloadEvidence::{EquipmentSensor, Progress, RobotSensor};
    use PayloadHolder::{Equipment, Robot};
    let evidence = |kind: &str, signalled: bool, cause, holder, own_load| {
        let mut step = Task::new(kind).with_target("P-1");
        step.note_signalled(signalled);
        let mut failed = handshake_report(TransferPhase::After, holder);
        failed.cause = Some(cause);
        let judged = judge_handshake(&step, &failed, Uuid::new_v4(), own_load);
        judged.at.grounds.expect("known").evidence
    };
    for (kind, signalled, cause, holder, own_load, expected) in [
        ("pick", true, EquipmentDelay, Robot, Some(true), RobotSensor),
        ("pick", true, EquipmentDelay, Robot, None, Progress),
        (
            "drop",
            true,
            EquipmentDelay,
            Equipment,
            None,
            EquipmentSensor,
        ),
        ("drop", true, NoSignal, Equipment, None, Progress),
        ("drop", true, NoSignal, Equipment, Some(false), RobotSensor),
        ("drop", false, EquipmentDelay, Equipment, None, Progress),
        (
            "drop",
            false,
            EquipmentDelay,
            Equipment,
            Some(false),
            RobotSensor,
        ),
    ] {
        assert_eq!(
            evidence(kind, signalled, cause, holder, own_load),
            expected,
            "{kind}, signals {signalled}, {cause:?}, reads {own_load:?}"
        );
    }
}

#[test]
fn a_sensor_that_reads_the_payload_aboard_is_the_evidence() {
    let (mut core, _host, robot, drop) = withdrawn_mid("drop");
    core.set_wall_clock(at_2000);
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
    assert_eq!(evidence(&core), by("robot_sensor", 2_000));
}

/// An order that picks at M and drops at B. `signalled`: both ports trade signals.
fn picking_at_m(signalled: bool) -> (FleetCore, QueuedHost, Uuid) {
    picking(signalled, false)
}

/// The line world with a pick's port at M and a drop's port. `senses`: both ports have a
/// payload sensor of their own.
fn transfer_world(signalled: bool, senses: bool) -> WorldContext {
    let mut source = labelled_port("P-SRC", "Source");
    source.node_id = "M".to_owned();
    let mut ports = [source, labelled_port("P-DST", "Destination")];
    for port in &mut ports {
        port.senses_payload = senses;
    }
    if signalled {
        for (port, equipment) in ports.iter_mut().zip(["EQ-1", "EQ-2"]) {
            port.equip_id = Some(equipment.to_owned());
            port.comm_id = Some(format!("RF-{equipment}"));
            port.direct_comm = Some(probe_world::DirectComm {
                protocol_id: "p-1".to_owned(),
                timeout_overrides: std::collections::BTreeMap::new(),
                executor: ProtocolExecutor::Robot,
                retries: 0,
                pause_limit_s: None,
            });
        }
    }
    let (graph, zones) = line_world();
    let world = WorldContext::with_ports(graph, zones, &ports);
    world.with_protocols(vec![pinned("p-1")])
}

/// [`picking_at_m`] with ports that sense payloads where `senses`.
fn picking(signalled: bool, senses: bool) -> (FleetCore, QueuedHost, Uuid) {
    let mut core = notifying();
    core.install_world(transfer_world(signalled, senses));
    let host = steps_order(
        &mut core,
        "MES-H",
        vec![(HostStepKind::Pick, "P-SRC"), (HostStepKind::Drop, "P-DST")],
    );
    (core, host, Uuid::new_v4())
}

/// Resumed with no word of where the payload is, a pick the sensor showed done is not a
/// person's to vouch for.
#[test]
fn a_resume_that_names_no_place_is_not_a_persons_word() {
    let failed = handshake_report(TransferPhase::After, PayloadHolder::Robot);
    let (mut core, _host, robot) = picking_at_m(false);
    run_until_held(&mut core, robot, at_1000, |kind| {
        (kind == "pick").then(|| Some(failed.clone()))
    });
    assert_eq!(evidence(&core), by("progress", 1_000));
    let mission = row(&core).mission_id.parse().unwrap();
    core.resume_held(mission).unwrap();
    run_until_held(&mut core, robot, at_2000, |_| Some(None));
    // Known since the pick was taken for done, not since the drive failed.
    assert_eq!(evidence(&core), by("progress", 1_000));
}

/// Has `robot` do what it is sent until `fails` picks a task out by its type, which fails
/// with what `fails` gives, at wall clock `at`. Returns once the work is held.
fn run_until_held(
    core: &mut FleetCore,
    robot: Uuid,
    at: fn() -> u64,
    mut fails: impl FnMut(&str) -> Option<Option<HandshakeFailure>>,
) {
    let mut pending: Vec<RobotTaskEvent> = Vec::new();
    for _ in 0..12 {
        let mut tick = rf_loader(robot, 0.0);
        tick.task_events = std::mem::take(&mut pending);
        let decision = core.begin_tick(&[tick]);
        for dispatch in &decision.dispatches {
            core.confirm_dispatch(dispatch.task_uuid, robot);
        }
        core.finish_tick();
        if !core.held().is_empty() {
            return;
        }
        for dispatch in &decision.dispatches {
            let task_id = dispatch.task_uuid;
            pending.push(RobotTaskEvent::TaskStarted {
                robot_id: robot,
                task_id,
            });
            pending.push(match fails(&dispatch.spec.task_type) {
                Some(handshake) => {
                    core.set_wall_clock(at);
                    RobotTaskEvent::TaskFailed {
                        door: None,
                        robot_id: robot,
                        task_id,
                        error: "failed".into(),
                        handshake,
                        attempt: 0,
                    }
                }
                None => RobotTaskEvent::TaskCompleted {
                    robot_id: robot,
                    task_id,
                },
            });
        }
    }
    panic!("the work was never held");
}

/// The pick done at wall clock 1000, the drive to the drop failed at 2000.
fn failed_after_the_pick(signalled: bool) -> (FleetCore, QueuedHost) {
    let (mut core, host, robot) = picking_at_m(signalled);
    let mut picked = false;
    run_until_held(&mut core, robot, at_2000, |kind| {
        if picked {
            return Some(None);
        }
        picked = kind == "pick";
        None
    });
    (core, host)
}

/// The fleet learned of the payload when the pick ended, not when the drive failed.
#[test]
fn a_pick_confirmed_over_signals_says_handshake() {
    let (core, host) = failed_after_the_pick(true);
    assert_eq!(evidence(&core), by("handshake", 1_000));
    let grounds = told(&host).expect("said");
    assert_eq!(grounds.evidence, Some(HostPayloadEvidence::Handshake));
    assert_eq!(grounds.known_at_ms, Some(1_000));

    let (core, _host) = failed_after_the_pick(false);
    assert_eq!(evidence(&core), by("progress", 1_000));
}

/// A completed order's place rests on its last drop: the handshake where the equipment
/// traded signals over it, the robot's progress otherwise.
#[test]
fn a_completed_order_says_how_its_payload_got_there() {
    for (signalled, evidence) in [
        (true, HostPayloadEvidence::Handshake),
        (false, HostPayloadEvidence::Progress),
    ] {
        let (mut core, host, robot) = picking_at_m(signalled);
        run_dispatches(&mut core, &[rf_loader(robot, 0.0)]);
        let last = host.status_of("MES-H").expect("a report");
        assert!(matches!(
            last.payload_location,
            Some(HostPayloadLocation::Destination { .. })
        ));
        assert_eq!(last.payload_grounds, Some(grounds(None, evidence, 1_000)));
    }
}

/// Withdrawn before any robot took it, the payload is at the pickup by the work alone.
#[test]
fn a_withdrawal_before_the_pickup_says_progress() {
    let mut core = notifying();
    let host = with_upstream(&mut core, "MES-H");
    let robot = Uuid::new_v4();
    core.begin_tick(&[input(robot, 0.0, 0.0, false)]);
    core.finish_tick();
    host.cancel("MES-H");
    core.begin_tick(&[input(robot, 0.0, 0.0, false)]);
    core.finish_tick();
    let last = host.status_of("MES-H").expect("a report");
    assert_eq!(last.state, HostOrderState::Cancelled);
    assert_eq!(
        last.payload_grounds,
        Some(grounds(None, HostPayloadEvidence::Progress, 1_000))
    );
}

/// A robot sent on with the payload gets there with it, and nobody has looked: the place a
/// person named is where it is by the work, not by their word.
#[test]
fn a_redirected_arrival_is_not_a_persons_word() {
    let (mut core, host, carrier, mission) = held_transport_in(notifying());
    core.redirect_held(mission, "M", None, &[]).unwrap();
    run_dispatches(&mut core, &[input(carrier, 10.0, 0.0, true)]);
    let last = host.status_of("MES-H").expect("a report");
    assert_eq!(
        last.payload_location,
        Some(HostPayloadLocation::Named { place: "M".into() })
    );
    assert_eq!(
        last.payload_grounds,
        Some(grounds(None, HostPayloadEvidence::Progress, 1_000))
    );
}

/// A pick that ends after the sensor read the payload aboard, at a port with no signals,
/// says nothing better than the sensor did.
#[test]
fn a_weaker_word_does_not_replace_the_sensors() {
    let (mut core, _host, robot, pick) = withdrawn_mid("pick");
    core.set_wall_clock(at_1000);
    let mut stopped = loader(robot, 0.0);
    stopped.task_events = vec![RobotTaskEvent::TaskFailed {
        door: None,
        robot_id: robot,
        task_id: pick,
        error: probe_fleet_interface::CANCELLED.into(),
        handshake: None,
        attempt: 0,
    }];
    stopped.reported_load = Some(true);
    core.begin_tick(&[stopped]);
    core.finish_tick();
    assert_eq!(evidence(&core), by("robot_sensor", 1_000));

    core.set_wall_clock(at_2000);
    let mut ended = loader(robot, 0.0);
    ended.task_events = vec![RobotTaskEvent::TaskCompleted {
        robot_id: robot,
        task_id: pick,
    }];
    core.begin_tick(&[ended]);
    core.finish_tick();
    assert_eq!(evidence(&core), by("robot_sensor", 1_000));
}

#[test]
fn what_a_person_settles_is_a_persons_word() {
    let (mut core, host, _carrier, mission) = held_transport_in(notifying());
    core.set_wall_clock(at_2000);
    let settlement = Settlement::Elsewhere { place: "M".into() };
    core.settle_held(mission, &settlement).unwrap();
    assert_eq!(
        told(&host),
        Some(grounds(None, HostPayloadEvidence::Person, 2_000))
    );
}

#[test]
fn an_unreadable_order_settled_by_a_person_is_their_word() {
    let mut core = notifying();
    let host = QueuedHost::new("order-sim", probe_host_interface::HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    let settlement = Settlement::ReturnedToOrigin;
    core.settle_unreadable(Uuid::new_v4(), "MES-H", &settlement)
        .unwrap();
    assert_eq!(
        told(&host),
        Some(grounds(None, HostPayloadEvidence::Person, 1_000))
    );
}

/// A person who says where the payload is as they resume speaks for the step they found
/// done: what follows rests on their word, not on the equipment or the progress.
#[test]
fn a_step_a_person_says_is_done_rests_on_their_word() {
    let failed = handshake_report(TransferPhase::During, PayloadHolder::Unknown);
    let (mut core, host) = fail_handover("drop", Some(&failed));
    core.set_wall_clock(at_2000);
    let mission = row(&core).mission_id.parse().unwrap();
    core.resume_from(mission, Some(PayloadFound::AtEquipment), &[])
        .unwrap();
    core.finish_tick();
    assert_eq!(
        told(&host),
        Some(grounds(None, HostPayloadEvidence::Person, 2_000))
    );

    // Found aboard after a failed pick: the drive that follows fails.
    let (mut core, _host, robot) = picking_at_m(false);
    run_until_held(&mut core, robot, at_1000, |kind| {
        (kind == "pick").then(|| Some(failed.clone()))
    });
    core.set_wall_clock(at_2000);
    let mission = row(&core).mission_id.parse().unwrap();
    core.resume_from(mission, Some(PayloadFound::OnRobot), &[])
        .unwrap();
    run_until_held(&mut core, robot, at_2000, |_| Some(None));
    assert_eq!(evidence(&core), by("person", 2_000));
}

/// A pick the robot ends after the order was withdrawn mid-step puts the payload aboard.
#[test]
fn a_late_ending_brings_its_own_grounds() {
    let (mut core, _host, robot, pick) = withdrawn_mid("pick");
    core.set_wall_clock(at_2000);
    let mut ended = loader(robot, 0.0);
    ended.task_events = vec![RobotTaskEvent::TaskCompleted {
        robot_id: robot,
        task_id: pick,
    }];
    core.begin_tick(&[ended]);
    core.finish_tick();
    assert_eq!(row(&core).place.kind, "on_robot");
    assert_eq!(evidence(&core), by("progress", 2_000));
}

#[test]
fn a_refused_withdrawal_says_how_the_payload_is_known() {
    let mut core = notifying();
    core.set_site_policy(SitePolicy {
        on_cancel: LadenCancel::RefuseContinue,
        ..SitePolicy::default()
    });
    let (mut core, host, carrier, delivery) = transport_past_the_pickup_in(core);
    report(
        &mut core,
        carrier,
        vec![RobotTaskEvent::TaskStarted {
            robot_id: carrier,
            task_id: delivery,
        }],
    );
    host.cancel("MES-H");
    core.begin_tick(&[input(carrier, 20.0, 0.0, true)]);
    core.finish_tick();
    let answer = host.status_of("MES-H").expect("a report");
    assert!(answer.cancel_refusal.is_some());
    assert_eq!(
        answer.payload_grounds,
        Some(grounds(Some("B"), HostPayloadEvidence::Progress, 1_000))
    );
}

#[test]
fn the_grounds_of_a_hold_survive_a_restart() {
    let (core, _host) = failed_after_the_pick(true);
    let robot: Uuid = row(&core).robot_id.parse().unwrap();
    let snapshot = through_the_ledger(&core, &[loader(robot, 0.0)]);
    let mut next = core_with_world();
    next.restore(snapshot);
    assert_eq!(evidence(&next), by("handshake", 1_000));
    let mut tasks = next.missions().iter().flat_map(|m| m.dag().tasks());
    let pick = tasks.find(|t| t.task_type() == "pick").expect("the pick");
    assert_eq!(pick.done_at_ms(), Some(1_000));
}

/// A row written before the grounds were kept reads as one with none.
#[test]
fn a_hold_kept_before_its_grounds_reads_without_them() {
    let (core, _host, _carrier, _mission) = held_transport();
    let hold = core.held().values().next().expect("held");
    let mut row = serde_json::to_value(hold).unwrap();
    row.as_object_mut().unwrap().remove("grounds");
    let read: Hold = serde_json::from_value(row).unwrap();
    assert_eq!(read.place, hold.place);
    assert_eq!(read.grounds, None);

    let ending = serde_json::json!({
        "reason": null,
        "place": hold.place,
        "equipment": null,
    });
    let read: Ending = serde_json::from_value(ending).unwrap();
    assert_eq!((read.at.place, read.at.grounds), (hold.place.clone(), None));

    let task = serde_json::to_value(Task::new("pick")).unwrap();
    let read: Task = serde_json::from_value(task).unwrap();
    assert_eq!((read.done_at_ms(), read.is_said_done()), (None, false));
}

/// The names the console and the ledger read.
#[test]
fn the_evidence_is_named_alike_inside_and_to_the_upstream() {
    for (ours, name) in [
        (PayloadEvidence::RobotSensor, "robot_sensor"),
        (PayloadEvidence::EquipmentSensor, "equipment_sensor"),
        (PayloadEvidence::Handshake, "handshake"),
        (PayloadEvidence::Person, "person"),
        (PayloadEvidence::Progress, "progress"),
        (PayloadEvidence::PortSensor, "port_sensor"),
    ] {
        assert_eq!(serde_json::to_value(ours).unwrap(), name);
        let theirs = HostPayloadEvidence::from(ours);
        assert_eq!(serde_json::to_value(theirs).unwrap(), name);
    }
}

/// Has `robot` do what it is sent. The frame that reports a step done reads the load sensor
/// as `reads` says for the step's type; the first step of type `fails` fails. Returns once
/// the work is held or nothing is left to send.
fn carry_out(
    core: &mut FleetCore,
    robot: Uuid,
    reads: impl Fn(&str) -> Option<bool>,
    fails: Option<&str>,
) {
    let mut pending: Vec<RobotTaskEvent> = Vec::new();
    let mut load = None;
    for _ in 0..12 {
        let mut tick = rf_loader(robot, 0.0);
        tick.task_events = std::mem::take(&mut pending);
        tick.reported_load = load.take();
        let decision = core.begin_tick(&[tick]);
        for dispatch in &decision.dispatches {
            core.confirm_dispatch(dispatch.task_uuid, robot);
        }
        core.finish_tick();
        if !core.held().is_empty() {
            return;
        }
        for dispatch in &decision.dispatches {
            let task_id = dispatch.task_uuid;
            let kind = dispatch.spec.task_type.as_str();
            pending.push(RobotTaskEvent::TaskStarted {
                robot_id: robot,
                task_id,
            });
            if fails == Some(kind) {
                pending.push(RobotTaskEvent::TaskFailed {
                    door: None,
                    robot_id: robot,
                    task_id,
                    error: "failed".into(),
                    handshake: None,
                    attempt: 0,
                });
            } else {
                load = reads(kind);
                pending.push(RobotTaskEvent::TaskCompleted {
                    robot_id: robot,
                    task_id,
                });
            }
        }
    }
}

/// What the order says of the payload as it completes, its drop reported with the load
/// sensor reading `read`.
fn told_of_a_drop(signalled: bool, senses: bool, read: Option<bool>) -> HostPayloadEvidence {
    let (mut core, host, robot) = picking(signalled, senses);
    carry_out(
        &mut core,
        robot,
        |kind| read.filter(|_| kind == "drop"),
        None,
    );
    let last = host.status_of("MES-H").expect("a report");
    assert_eq!(last.state, HostOrderState::Completed);
    let grounds = last.payload_grounds.expect("said");
    grounds.evidence.expect("evidence")
}

/// A drop rests on the signals where the equipment traded them; else on the robot's sensor
/// where it reads empty as the drop is reported; else on the port's own sensor where it has
/// one; else on the work alone.
#[test]
fn a_drop_says_the_first_thing_that_bears_it_out() {
    use HostPayloadEvidence::{Handshake, PortSensor, Progress, RobotSensor};
    for (signalled, senses, read, expected) in [
        (true, true, Some(false), Handshake),
        (false, true, Some(false), RobotSensor),
        (false, false, Some(false), RobotSensor),
        (false, true, Some(true), PortSensor),
        (false, true, None, PortSensor),
        (false, false, Some(true), Progress),
        (false, false, None, Progress),
    ] {
        assert_eq!(
            told_of_a_drop(signalled, senses, read),
            expected,
            "signalled {signalled}, senses {senses}, read {read:?}"
        );
    }
}

/// A pick is borne out by a sensor that reads the payload aboard as it is reported.
#[test]
fn a_pick_says_the_first_thing_that_bears_it_out() {
    for (senses, read, expected) in [
        (false, Some(true), "robot_sensor"),
        (true, Some(true), "robot_sensor"),
        (true, Some(false), "port_sensor"),
        (true, None, "port_sensor"),
        (false, Some(false), "progress"),
    ] {
        let (mut core, _host, robot) = picking(false, senses);
        let mut picked = false;
        run_until_held_reading(&mut core, robot, read, &mut picked);
        assert_eq!(evidence(&core), by(expected, 1_000), "{senses} {read:?}");
    }
}

/// Fails the drive after the pick, the pick reported with the load sensor reading `read`.
fn run_until_held_reading(
    core: &mut FleetCore,
    robot: Uuid,
    read: Option<bool>,
    picked: &mut bool,
) {
    let mut pending: Vec<RobotTaskEvent> = Vec::new();
    let mut load = None;
    for _ in 0..12 {
        let mut tick = rf_loader(robot, 0.0);
        tick.task_events = std::mem::take(&mut pending);
        tick.reported_load = load.take();
        let decision = core.begin_tick(&[tick]);
        for dispatch in &decision.dispatches {
            core.confirm_dispatch(dispatch.task_uuid, robot);
        }
        core.finish_tick();
        if !core.held().is_empty() {
            return;
        }
        for dispatch in &decision.dispatches {
            let task_id = dispatch.task_uuid;
            pending.push(RobotTaskEvent::TaskStarted {
                robot_id: robot,
                task_id,
            });
            if *picked {
                pending.push(RobotTaskEvent::TaskFailed {
                    door: None,
                    robot_id: robot,
                    task_id,
                    error: "failed".into(),
                    handshake: None,
                    attempt: 0,
                });
            } else {
                *picked = dispatch.spec.task_type == "pick";
                if *picked {
                    load = read;
                }
                pending.push(RobotTaskEvent::TaskCompleted {
                    robot_id: robot,
                    task_id,
                });
            }
        }
    }
    panic!("the work was never held");
}

/// A person who has the work go on without saying where the payload is vouches for nothing,
/// and the port's sensor does not speak for a step the robot never reported done.
#[test]
fn a_step_taken_for_done_at_a_resume_does_not_rest_on_the_ports_sensor() {
    let failed = handshake_report(TransferPhase::After, PayloadHolder::Robot);
    let (mut core, _host, robot) = picking(false, true);
    run_until_held(&mut core, robot, at_1000, |kind| {
        (kind == "pick").then(|| Some(failed.clone()))
    });
    let mission = row(&core).mission_id.parse().unwrap();
    core.resume_held(mission).unwrap();
    run_until_held(&mut core, robot, at_2000, |_| Some(None));
    assert_eq!(evidence(&core), by("progress", 1_000));

    let (mut core, _host, robot) = picking(false, true);
    run_until_held(&mut core, robot, at_1000, |kind| {
        (kind == "pick").then(|| Some(failed.clone()))
    });
    core.set_wall_clock(at_2000);
    let mission = row(&core).mission_id.parse().unwrap();
    core.resume_from(mission, Some(PayloadFound::OnRobot), &[])
        .unwrap();
    run_until_held(&mut core, robot, at_2000, |_| Some(None));
    assert_eq!(evidence(&core), by("person", 2_000));
}

/// The port's fact is noted as the step goes out: a layout that changes under it does not
/// change what its end rests on.
#[test]
fn a_port_that_changes_after_the_step_went_out_keeps_what_it_was() {
    for (before, after, expected) in [(true, false, "port_sensor"), (false, true, "progress")] {
        let (mut core, _host, robot) = picking(false, before);
        let mut pending: Vec<RobotTaskEvent> = Vec::new();
        let mut picked = false;
        for _ in 0..12 {
            let mut tick = rf_loader(robot, 0.0);
            tick.task_events = std::mem::take(&mut pending);
            let decision = core.begin_tick(&[tick]);
            for dispatch in &decision.dispatches {
                core.confirm_dispatch(dispatch.task_uuid, robot);
            }
            core.finish_tick();
            if !core.held().is_empty() {
                break;
            }
            for dispatch in &decision.dispatches {
                let task_id = dispatch.task_uuid;
                pending.push(RobotTaskEvent::TaskStarted {
                    robot_id: robot,
                    task_id,
                });
                pending.push(if picked {
                    RobotTaskEvent::TaskFailed {
                        door: None,
                        robot_id: robot,
                        task_id,
                        error: "failed".into(),
                        handshake: None,
                        attempt: 0,
                    }
                } else {
                    picked = dispatch.spec.task_type == "pick";
                    if picked {
                        core.install_world(transfer_world(false, after));
                    }
                    RobotTaskEvent::TaskCompleted {
                        robot_id: robot,
                        task_id,
                    }
                });
            }
        }
        assert_eq!(
            evidence(&core),
            by(expected, 1_000),
            "{before} then {after}"
        );
    }
}

/// What a step's end rests on is kept in the ledger, and a fleet started again reads it.
#[test]
fn what_a_step_rests_on_survives_a_restart() {
    for (read, expected, keys) in [
        (None, "port_sensor", vec!["port_senses"]),
        (
            Some(true),
            "robot_sensor",
            vec!["load_agreed", "port_senses"],
        ),
    ] {
        let (mut core, _host, robot) = picking(false, true);
        let mut picked = false;
        run_until_held_reading(&mut core, robot, read, &mut picked);
        let snapshot = through_the_ledger(&core, &[loader(robot, 0.0)]);
        let mut next = core_with_world();
        next.restore(snapshot);
        assert_eq!(evidence(&next), by(expected, 1_000));
        let mut tasks = next.missions().iter().flat_map(|m| m.dag().tasks());
        let pick = tasks.find(|t| t.task_type() == "pick").expect("the pick");
        let kept = serde_json::to_value(pick).unwrap();
        for key in keys {
            assert_eq!(kept[key], serde_json::json!(true), "{key}");
        }
    }
    // A row from before reads as a port that senses nothing and a sensor that said nothing.
    let old = serde_json::to_value(Task::new("pick")).unwrap();
    assert!(old.get("port_senses").is_none() && old.get("load_agreed").is_none());
}

/// The upstream knows what the port's sensor says; the fleet does not, so a hold resting on
/// it waits for a person as one resting on the work does.
#[test]
fn a_hold_resting_on_the_ports_sensor_does_not_go_on_by_itself() {
    let (mut core, _host, robot) = picking(false, true);
    let mut picked = false;
    run_until_held_reading(&mut core, robot, None, &mut picked);
    assert_eq!(evidence(&core), by("port_sensor", 1_000));
    for _ in 0..5 {
        core.begin_tick(&[rf_loader(robot, 0.0)]);
        core.finish_tick();
    }
    assert_eq!(core.held().len(), 1);
    assert!(row(&core).resumable, "the cause has cleared");
}

/// A pick the robot ends after the order was withdrawn: its own sensor's earlier word
/// stands over the port's, and the port's stands over the work's.
#[test]
fn the_ports_sensor_does_not_replace_the_robots_word() {
    use probe_host_interface::HostStepKind::{Drop, Pick};
    for (read, expected) in [(Some(true), "robot_sensor"), (None, "port_sensor")] {
        let mut core = notifying();
        core.install_world(transfer_world(false, true));
        let host = steps_order(&mut core, "MES-H", vec![(Pick, "P-SRC"), (Drop, "P-DST")]);
        let robot = Uuid::new_v4();
        let pick = withdrawn_mid_step(&mut core, &host, robot, loader, "pick");
        if read.is_some() {
            let mut stopped = loader(robot, 0.0);
            stopped.task_events = vec![RobotTaskEvent::TaskFailed {
                door: None,
                robot_id: robot,
                task_id: pick,
                error: probe_fleet_interface::CANCELLED.into(),
                handshake: None,
                attempt: 0,
            }];
            stopped.reported_load = read;
            core.begin_tick(&[stopped]);
            core.finish_tick();
        }
        ends(
            &mut core,
            robot,
            vec![RobotTaskEvent::TaskCompleted {
                robot_id: robot,
                task_id: pick,
            }],
        );
        assert_eq!(evidence(&core), by(expected, 1_000), "{read:?}");
    }
}
