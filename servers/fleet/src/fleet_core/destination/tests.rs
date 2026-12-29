use std::collections::HashMap;

use super::super::refused_cancels::tests::{ORDER, Run, core_of, floor, port};
use super::super::tests::{
    declare_pallet, equipment_port, handshake_report, link, node, order_alarm_on, pinned,
    through_the_ledger, tick,
};
use super::super::{
    DispatchIntent, EndReason, FleetCore, HeldOutcome, HoldError, HostOrderState, Interrupt,
    LadenCancel, NAVIGATE, OrderKey, OrderSource, PayloadJudgement, PayloadPlace, ProbeEvent,
    RobotInput, Settlement, TargetNaming, TaskState, TickDecision, Uuid, order_alarm,
};
use super::{DestinationChange, DestinationRefusal};
use probe_fleet_interface::RobotTaskEvent;
use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
use probe_host_interface::HostStepKind::{self, Drop, Move, Pick, WorkInstruction};
use probe_host_interface::{
    HostEndReason, HostOrder, HostOrderStep, HostPayloadLocation, OrderStatusReport,
};
use probe_world::protocol::{Signal, SignalRole};
use probe_world::{ProtocolExecutor, RouteGraph};

const PICK_AND_DROP: [(HostStepKind, &str); 2] = [(Pick, "P-SRC"), (Drop, "P-DST")];
/// Where `P-ALT` stands (m).
const ALT: (f64, f64) = (20.0, 10.0);
const ALL: [LadenCancel; 3] = [
    LadenCancel::RefuseContinue,
    LadenCancel::RefuseWait,
    LadenCancel::AcceptHold,
];

/// The floor of the refused withdrawals, with C(20, 10) joined to M and to B, and X joined to
/// nothing.
fn wider_floor() -> RouteGraph {
    let base = floor(true);
    let mut nodes: Vec<_> = base.nodes().cloned().collect();
    nodes.extend([node("C", ALT.0, ALT.1), node("X", 40.0, 40.0)]);
    let mut links = base.links().to_vec();
    links.extend([
        link("MC", "M", "C"),
        link("CM", "C", "M"),
        link("BC", "B", "C"),
        link("CB", "C", "B"),
    ]);
    RouteGraph::from_nodes_and_links(nodes, &links)
}

/// Ports at C beside `P-ALT`: `P-UP` a level above it, `P-RF` that asks for a radio the robot
/// has not, `P-GIVES` that only hands payloads out, and `P-OFF` switched off. `P-FAR` stands
/// where nothing leads.
fn settle_ports(core: &mut FleetCore) {
    let at_c = |id: &str| port(id, "C");
    let mut alt = at_c("P-ALT");
    alt.label = Some("Buffer 1".to_owned());
    let runs = |id: &str, protocol: &str| {
        let mut port = equipment_port(ProtocolExecutor::Robot);
        id.clone_into(&mut port.id);
        "C".clone_into(&mut port.node_id);
        if let Some(runs) = &mut port.direct_comm {
            protocol.clone_into(&mut runs.protocol_id);
        }
        port
    };
    let mut off = at_c("P-OFF");
    off.enabled = false;
    let ports = [
        port("P-SRC", "M"),
        port("P-DST", "B"),
        alt,
        at_c("P-UP"),
        runs("P-RF", "radio"),
        runs("P-GIVES", "gives"),
        off,
        port("P-FAR", "X"),
    ];
    let graph = wider_floor();
    let mut gives = pinned("gives");
    "NONE".clone_into(&mut gives.medium);
    gives.body.signals.equipment_to_robot = vec![Signal {
        bit: 0,
        name: "MAT".to_owned(),
        behavior: "STATE_MIRROR".to_owned(),
        role: Some(SignalRole::Material),
    }];
    gives.body.stages[0].expect = vec!["MAT".to_owned()];
    core.set_planner(Box::new(probe_router_astar::AstarRouter::new(
        graph.clone(),
    )));
    core.set_world_with_ports(graph, Vec::new(), &ports);
    let world = core.world.take().expect("a world");
    core.world = Some(world.with_protocols(vec![pinned("radio"), gives]));
}

pub(in crate::fleet_core) fn wider_core(on_cancel: LadenCancel) -> FleetCore {
    let mut core = core_of(on_cancel, true);
    settle_ports(&mut core);
    core
}

fn run_of(on_cancel: LadenCancel, steps: &[(HostStepKind, &str)]) -> Run {
    Run::of(wider_core(on_cancel), steps)
}

fn run() -> Run {
    run_of(LadenCancel::RefuseContinue, &PICK_AND_DROP)
}

pub(in crate::fleet_core) fn key() -> OrderKey {
    OrderKey::External {
        source: OrderSource::Mes,
        external_id: ORDER.to_owned(),
    }
}

/// What the robot says now, which it still says with its next report.
fn as_said(run: &mut Run) -> RobotInput {
    let says = run.says.clone();
    let input = run.input();
    run.says = says;
    input
}

fn ask(run: &mut Run, to: &str, request: &str) -> Result<DestinationChange, DestinationRefusal> {
    let input = as_said(run);
    let request = Some(request).filter(|r| !r.is_empty());
    run.core.change_destination(&key(), to, request, &[input])
}

/// All that a change may touch.
fn stands(run: &mut Run) -> String {
    let input = as_said(run);
    let rows = run.core.order_ledger_rows(&[input]);
    let robots = run.core.fleet_state_rows();
    format!("{rows:?}\n{robots:?}")
}

fn refused(run: &mut Run, to: &str) -> DestinationRefusal {
    let before = stands(run);
    let refusal = ask(run, to, "refused").expect_err("refused");
    assert_eq!(stands(run), before, "nothing changed: {refusal:?}");
    refusal
}

fn at(place: &str) -> HostPayloadLocation {
    let target = Some(place.to_owned());
    HostPayloadLocation::Destination { target }
}

/// The robot does all it is sent until the order ends: no drop goes out but one at `place`.
fn ends_at(run: &mut Run, place: &str) -> OrderStatusReport {
    for _ in 0..60 {
        if run.on.is_some() {
            run.tick();
        }
        if run.on.is_some() {
            run.does_it();
        }
        for sent in run.tick().dispatches {
            if sent.spec.task_type == "drop" {
                let target = sent.spec.target.expect("a place");
                assert_eq!(target.place(), place, "no drop but there");
            }
        }
        if let Some(told) = run.host.status_of(ORDER).filter(|r| r.state.is_final()) {
            assert_eq!(told.payload_location, Some(at(place)));
            assert!(run.core.to_turn.is_empty() && run.core.winding_up.is_empty());
            assert!(run.core.held().is_empty());
            return told;
        }
    }
    panic!("the order does not end: {:?}", run.core.held());
}

pub(in crate::fleet_core) fn completes_at(run: &mut Run, place: &str) {
    let end = ends_at(run, place);
    assert_eq!(end.state, HostOrderState::Completed);
    assert_eq!(end.end_reason, None);
}

fn cancels(decision: &TickDecision) -> usize {
    let stops = decision.interrupts.iter();
    stops
        .filter(|i| matches!(i.interrupt, Interrupt::CancelTask { .. }))
        .count()
}

fn drives_to(sent: &[DispatchIntent]) -> Vec<&str> {
    let drives = sent.iter().filter(|d| d.spec.task_type == NAVIGATE);
    let targets = drives.filter_map(|d| d.spec.target.as_ref());
    targets
        .map(probe_fleet_interface::TaskBinding::place)
        .collect()
}

/// The fleet goes down and another is started from what it wrote.
fn restart(run: &mut Run, on_cancel: LadenCancel) {
    let input = as_said(run);
    let snapshot = through_the_ledger(&run.core, &[input]);
    run.core = wider_core(on_cancel);
    run.core.set_host(Box::new(run.host.clone()));
    run.core.restore(snapshot);
}

fn states(run: &Run) -> Vec<(String, Option<String>, TaskState)> {
    let tasks = run.core.missions()[0].dag().tasks().iter();
    let row = |t: &super::Task| {
        let target = t.target().map(str::to_owned);
        (t.task_type().to_owned(), target, t.state())
    };
    tasks.map(row).collect()
}

/// Before its payload is aboard, whoever has the order goes on with what it does, and takes
/// the payload to the new place after: with no robot on it yet, one on its way to the payload,
/// and one that picks it.
#[test]
fn an_order_changed_before_its_payload_is_aboard_goes_there_after() {
    for stage in ["waits", "comes", "picks"] {
        let mut run = run();
        match stage {
            "waits" => {
                let mut busy = run.input();
                busy.available = false;
                tick(&mut run.core, &[busy]);
            }
            "comes" => run.until(NAVIGATE, 1),
            _ => run.until("pick", 1),
        }
        let on = run.on.clone();
        let change = ask(&mut run, "P-ALT", "r-1").expect("taken");
        assert!(change.changed && change.went_on.is_none(), "{change:?}");
        assert_eq!((&*change.from, &*change.to), ("P-DST", "P-ALT"));
        assert!(run.core.to_turn.is_empty(), "nothing is to turn");
        let decision = run.tick();
        assert_eq!(cancels(&decision), 0, "{stage}");
        if on.is_some() {
            assert_eq!(run.on, on, "{stage}: it goes on with what it did");
        }
        completes_at(&mut run, "P-ALT");
        assert_eq!(run.at, ALT, "{stage}");
        let order = &run.core.orders()[0];
        assert_eq!(order.destination_changed_from(), Some("P-DST"));
        assert_eq!(order.order().spec().destination(), Some("P-ALT"));
    }
}

/// On its way with the payload the robot turns off, whether a robot picks it up and puts it
/// down or people do.
#[test]
fn a_robot_on_its_way_with_the_payload_turns_off() {
    for by_people in [false, true] {
        let mut run = if by_people {
            run_of(LadenCancel::RefuseContinue, &[])
        } else {
            run()
        };
        run.until(NAVIGATE, 2);
        let to = if by_people { "C" } else { "P-ALT" };
        assert!(ask(&mut run, "P-ALT", "r-1").expect("taken").changed);
        assert_eq!(run.core.to_turn.len(), 1);
        assert_eq!(cancels(&run.tick()), 1, "it lets go of its drive");
        let sent = run.tick();
        assert_eq!(drives_to(&sent.dispatches), ["C"]);
        let source = sent.dispatches[0].spec.mission_source.as_ref();
        let intent = &source.expect("the order it serves")["intent"];
        assert_eq!(intent["destination"], "P-ALT");
        assert!(
            run.core.missions()[0]
                .spec()
                .name
                .ends_with("P-SRC → P-ALT")
        );
        let route = &run.core.routes[&run.robot];
        assert_eq!(route.last().map(String::as_str), Some("C"));
        assert!(!route.contains(&"B".to_owned()), "off the old way");
        completes_at(&mut run, to);
        assert_eq!(run.at, ALT);
    }
}

/// The robot came where the payload was to go as the change was asked for, its word of that
/// still to be read: it drives on from there, and puts nothing down.
#[test]
fn a_robot_that_came_to_the_old_place_drives_on_from_there() {
    for by_people in [false, true] {
        let steps: &[_] = if by_people { &[] } else { &PICK_AND_DROP };
        let mut run = run_of(LadenCancel::RefuseContinue, steps);
        run.until(NAVIGATE, 2);
        run.does_it();
        assert_eq!(run.at, (20.0, 0.0));
        ask(&mut run, "P-ALT", "r-1").expect("taken");
        let sent = run.tick();
        assert_eq!(cancels(&sent), 0);
        assert_eq!(drives_to(&sent.dispatches), ["C"]);
        assert_eq!(sent.dispatches.len(), 1);
        completes_at(&mut run, if by_people { "C" } else { "P-ALT" });
    }
}

/// The robot's word that it came to the old place is read in the tick that has yet to read its
/// answer to the drive there: it is not done all the same, and nothing is put down.
#[test]
fn a_drive_done_before_its_answer_is_read_is_not_the_delivery() {
    for by_people in [false, true] {
        let steps: &[_] = if by_people { &[] } else { &PICK_AND_DROP };
        let mut run = run_of(LadenCancel::RefuseContinue, steps);
        run.until(NAVIGATE, 2);
        let (drive, _) = run.on.take().expect("the drive");
        let awaited = HashMap::from([(drive, run.robot)]);
        run.core.set_awaited_answers(awaited);
        ask(&mut run, "P-ALT", "r-1").expect("taken");
        run.at = (20.0, 0.0);
        let mut said = run.input();
        said.reported_completed = vec![drive];
        let sent = tick(&mut run.core, &[said]);
        assert!(sent.dispatches.is_empty(), "{by_people}: its answer is out");
        let told = run.host.status_of(ORDER).expect("told");
        assert_eq!(told.state, HostOrderState::Processing);
        run.core.set_awaited_answers(HashMap::new());
        let sent = run.tick();
        assert_eq!(drives_to(&sent.dispatches), ["C"], "{by_people}");
        assert_eq!(sent.dispatches.len(), 1);
    }
}

/// The new place is another level at the stand the robot drives to: its payload goes there.
#[test]
fn another_level_at_the_same_stand_is_another_place() {
    let mut run = run_of(
        LadenCancel::RefuseContinue,
        &[(Pick, "P-SRC"), (Drop, "P-ALT")],
    );
    run.until(NAVIGATE, 2);
    assert!(ask(&mut run, "P-UP", "r-1").expect("taken").changed);
    completes_at(&mut run, "P-UP");
}

/// The payload was to be put down where it is picked up, with no drive between: one comes in.
/// And back again, with that drive to where the robot stands.
#[test]
fn a_payload_put_down_where_it_is_taken_up_gets_a_drive_elsewhere() {
    let steps = [(Pick, "P-ALT"), (Drop, "P-UP")];
    let mut run = run_of(LadenCancel::RefuseContinue, &steps);
    run.until("pick", 1);
    assert_eq!(states(&run).len(), 3);
    ask(&mut run, "P-DST", "r-1").expect("taken");
    assert_eq!(states(&run).len(), 4);
    completes_at(&mut run, "P-DST");
    assert_eq!(run.at, (20.0, 0.0));

    let mut run = run_of(LadenCancel::RefuseContinue, &steps);
    run.until("pick", 1);
    ask(&mut run, "P-DST", "r-1").expect("taken");
    ask(&mut run, "P-UP", "r-2").expect("taken");
    completes_at(&mut run, "P-UP");
}

/// Its drive failed with the payload aboard: the order takes the change and stands, its alarm
/// with it, until a person has it go on. It goes to the new place then.
#[test]
fn an_order_held_for_a_failure_goes_to_the_new_place_by_a_person() {
    let mut run = run();
    run.until(NAVIGATE, 2);
    let (drive, _) = run.on.take().expect("the drive");
    run.fails(drive, "blocked", None);
    run.tick();
    let mission = run.mission();
    assert!(order_alarm_on(&run.core, order_alarm::HELD_CODE, mission).is_some());
    // The place it has says nothing of the fault that held it.
    let same = ask(&mut run, "P-DST", "r-0").expect("taken");
    assert!(!same.changed && same.went_on.is_none());
    assert_eq!(run.core.held().len(), 1);

    let change = ask(&mut run, "P-ALT", "r-1").expect("taken");
    assert_eq!((change.changed, change.went_on), (true, None));
    assert!(run.tick().dispatches.is_empty(), "it stands");
    assert!(order_alarm_on(&run.core, order_alarm::HELD_CODE, mission).is_some());
    assert_eq!(run.core.resume_held(mission), Ok(run.robot));
    let sent = run.tick();
    assert!(order_alarm_on(&run.core, order_alarm::HELD_CODE, mission).is_none());
    assert_eq!(drives_to(&sent.dispatches), ["C"]);
    completes_at(&mut run, "P-ALT");
}

/// The drop failed with the payload still on the robot: held there, the robot takes it to the
/// new place once a person has it go on.
#[test]
fn a_payload_that_could_not_be_put_down_goes_elsewhere() {
    let mut run = run();
    run.until("drop", 1);
    let (drop, _) = run.on.take().expect("the drop");
    let report = handshake_report(TransferPhase::Before, PayloadHolder::Robot);
    run.fails(drop, probe_fleet_interface::HANDSHAKE, Some(report));
    run.tick();
    let hold = run.core.held().values().next().expect("held");
    assert_eq!(hold.judgement, PayloadJudgement::Present);
    ask(&mut run, "P-ALT", "r-1").expect("taken");
    let mission = run.mission();
    run.core.resume_held(mission).expect("a person says so");
    completes_at(&mut run, "P-ALT");
}

/// Held with nobody knowing where the payload is, the order waits for a person.
#[test]
fn a_held_order_whose_payload_is_not_known_to_be_aboard_is_left() {
    for by_the_upstream in [false, true] {
        let mut run = run_of(LadenCancel::AcceptHold, &PICK_AND_DROP);
        run.until("drop", 1);
        if by_the_upstream {
            run.withdraw("m-1");
        } else {
            let (drop, _) = run.on.take().expect("the drop");
            let report = handshake_report(TransferPhase::During, PayloadHolder::Unknown);
            run.fails(drop, probe_fleet_interface::HANDSHAKE, Some(report));
            run.tick();
        }
        let hold = run.core.held().values().next().expect("held");
        assert_eq!(hold.judgement, PayloadJudgement::Unknown);
        let not_known = DestinationRefusal::NotConfirmedAboard;
        assert_eq!(refused(&mut run, "P-ALT"), not_known);
        if by_the_upstream {
            assert_eq!(refused(&mut run, "P-DST"), not_known);
        }
    }
}

/// An order set apart since the fleet kept dying with it is for a person to have go on, to the
/// new place too. Where the payload is, is asked first, as of any other held order.
#[test]
fn a_quarantined_order_is_left_for_a_person() {
    let mut run = run();
    run.until(NAVIGATE, 2);
    let order = run.core.orders()[0].order().id().as_uuid();
    assert_eq!(run.core.quarantine_order(order).0, 1);
    let change = ask(&mut run, "P-ALT", "r-1").expect("taken");
    assert_eq!((change.changed, change.went_on), (true, None));
    run.on = None;
    for _ in 0..5 {
        assert!(run.tick().dispatches.is_empty(), "it stands");
    }
    let mission = run.mission();
    run.core.resume_held(mission).expect("a person says so");
    completes_at(&mut run, "P-ALT");
}

/// The robot of a refused withdrawal waits for a word of where the payload is to go: on its
/// way to the wait node it turns back, and standing there it sets off, to the new place or to
/// the one the order had.
#[test]
fn a_robot_that_waits_for_a_place_goes_there() {
    for stands in [false, true] {
        for to in ["P-ALT", "P-DST"] {
            let mut run = run_of(LadenCancel::RefuseWait, &PICK_AND_DROP);
            run.until(NAVIGATE, 2);
            run.withdraw("m-1");
            if stands {
                run.stands_held_at_the_wait_node();
            } else {
                run.sets_off_to_wait();
                run.tick();
            }
            let change = ask(&mut run, to, "r-1").expect("taken");
            assert_eq!(change.went_on, Some(run.robot));
            assert_eq!(change.changed, to == "P-ALT");
            assert_eq!(cancels(&run.tick()), usize::from(!stands), "{to}");
            completes_at(&mut run, to);
        }
    }
}

/// The robot was to stop and wait and had yet to, picking: it does not any more, with the new
/// place named or the one the order had.
#[test]
fn a_robot_yet_to_stop_for_a_word_does_not_stop() {
    for to in ["P-ALT", "P-DST"] {
        let mut run = run_of(LadenCancel::RefuseWait, &PICK_AND_DROP);
        run.until("pick", 1);
        run.withdraw("m-1");
        assert_eq!(run.core.to_wait.len(), 1);
        ask(&mut run, to, "r-1").expect("taken");
        assert!(run.core.to_wait.is_empty());
        completes_at(&mut run, to);
    }
}

/// Refused again after the change, the robot stops once more, and then goes to the place the
/// change gave.
#[test]
fn a_robot_stopped_after_the_change_goes_to_the_new_place() {
    let mut run = run_of(LadenCancel::RefuseWait, &PICK_AND_DROP);
    run.until(NAVIGATE, 2);
    ask(&mut run, "P-ALT", "r-1").expect("taken");
    run.withdraw("m-1");
    assert!(run.core.to_turn.is_empty(), "nothing of it is out");
    run.stands_held_at_the_wait_node();
    let mission = run.mission();
    assert_eq!(run.core.resume_held(mission), Ok(run.robot));
    completes_at(&mut run, "P-ALT");
}

/// Withdrawn and held, the order is still withdrawn once its payload is at the place the
/// upstream gave, be it the one it had: that is what the upstream was told.
#[test]
fn a_withdrawn_order_ends_withdrawn_at_the_place_given_since() {
    for to in ["P-ALT", "P-DST"] {
        for restarts in [false, true] {
            let mut run = run_of(LadenCancel::AcceptHold, &PICK_AND_DROP);
            run.until(NAVIGATE, 2);
            run.withdraw("m-1");
            assert_eq!(run.core.held().len(), 1);
            assert_eq!(
                ask(&mut run, to, "r-1").expect("taken").went_on,
                Some(run.robot)
            );
            run.tick();
            if restarts {
                restart(&mut run, LadenCancel::AcceptHold);
            }
            assert_eq!(run.core.winding_up.len(), 1);
            let end = ends_at(&mut run, to);
            assert_eq!(end.state, HostOrderState::Cancelled);
            assert_eq!(end.end_reason, Some(HostEndReason::UpstreamCancel));
            assert!(!run.core.remembers_payload(run.robot));
        }
    }
}

/// Its drive there failed: the order is held as withdrawn still, and for the failure, which no
/// word of the upstream's undoes. A person has it go on, and it ends withdrawn at that place.
#[test]
fn a_withdrawn_order_stopped_again_is_held_as_withdrawn() {
    let mut run = run_of(LadenCancel::AcceptHold, &PICK_AND_DROP);
    run.until(NAVIGATE, 2);
    run.withdraw("m-1");
    ask(&mut run, "P-ALT", "r-1").expect("taken");
    run.tick();
    run.tick();
    let (drive, _) = run.on.take().expect("on its way");
    run.fails(drive, "blocked", None);
    run.tick();
    let hold = run.core.held().values().next().expect("held").clone();
    assert_eq!(hold.cause, EndReason::TaskFailed);
    assert!(matches!(hold.outcome, HeldOutcome::Cancelled { .. }));
    assert!(run.core.winding_up.is_empty());
    let again = ask(&mut run, "P-ALT", "r-2").expect("taken");
    assert_eq!((again.changed, again.went_on), (false, None));
    let mission = run.mission();
    assert_eq!(run.core.resume_held(mission), Ok(run.robot));
    let end = ends_at(&mut run, "P-ALT");
    assert_eq!(end.state, HostOrderState::Cancelled);
    assert_eq!(end.end_reason, Some(HostEndReason::UpstreamCancel));
}

/// Its last drop failed there and a person says the payload is at the equipment: it ends
/// withdrawn all the same, not delivered.
#[test]
fn a_withdrawn_order_a_person_says_is_dropped_ends_withdrawn() {
    use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
    let mut run = run_of(LadenCancel::AcceptHold, &PICK_AND_DROP);
    run.until(NAVIGATE, 2);
    run.withdraw("m-1");
    ask(&mut run, "P-ALT", "r-1").expect("taken");
    run.tick();
    run.until("drop", 1);
    let (drop, _) = run.on.take().expect("at it");
    let failed =
        super::super::tests::handshake_report(TransferPhase::During, PayloadHolder::Unknown);
    run.fails(drop, "handshake failed", Some(failed));
    run.tick();
    let mission = run.mission();
    let found = Some(crate::payload_hold::PayloadFound::AtEquipment);
    assert_eq!(run.core.resume_from(mission, found, &[]), Ok(run.robot));
    run.tick();
    let end = run.host.status_of(ORDER).expect("a report");
    assert_eq!(end.state, HostOrderState::Cancelled);
    assert_eq!(end.end_reason, Some(HostEndReason::UpstreamCancel));
    assert!(!run.core.remembers_payload(run.robot));
}

/// A person cancels the work under way to where the upstream sent it: it is held again as it
/// was, not dropped with its payload aboard.
#[test]
fn a_persons_cancel_of_an_overdue_order_on_its_way_holds_it_as_overdue() {
    let mut run = run();
    declare_pallet(&mut run.core, Some(3_600));
    run.until(NAVIGATE, 2);
    run.core.clock.advance(3_600_000).expect("the limit passes");
    run.tick();
    ask(&mut run, "P-ALT", "r-1").expect("taken");
    run.tick();
    let mission = run.mission();
    run.core.cancel_mission(mission).expect("it runs");
    let hold = run.core.held().values().next().expect("held");
    assert_eq!(hold.outcome, HeldOutcome::DeadlineExceeded);
    run.tick();
    let told = run.host.status_of(ORDER).expect("told");
    assert!(!told.state.is_final());
}

/// Held before its robot turned, the order a person then says is delivered is delivered where
/// it was to go by then.
#[test]
fn an_order_held_before_its_robot_turned_goes_to_the_new_place() {
    let mut run = run();
    run.until(NAVIGATE, 2);
    ask(&mut run, "P-ALT", "r-1").expect("taken");
    let mission = run.mission();
    run.core.cancel_mission(mission).expect("it runs");
    let settled = run.core.settle_held(mission, &Settlement::Delivered);
    let target = Some("P-ALT".to_owned());
    assert_eq!(settled, Ok(PayloadPlace::Destination { target }));
}

/// The drop of a withdrawn order fails with the payload taken by the equipment: the order ends
/// withdrawn, not failed.
#[test]
fn a_withdrawn_order_whose_drop_fails_with_nothing_aboard_ends_withdrawn() {
    let mut run = run_of(LadenCancel::AcceptHold, &PICK_AND_DROP);
    run.until(NAVIGATE, 2);
    run.withdraw("m-1");
    ask(&mut run, "P-ALT", "r-1").expect("taken");
    run.until("drop", 1);
    let (drop, _) = run.on.take().expect("the drop");
    let report = handshake_report(TransferPhase::After, PayloadHolder::Equipment);
    run.fails(drop, probe_fleet_interface::HANDSHAKE, Some(report));
    run.tick();
    let end = run.host.status_of(ORDER).expect("told");
    assert_eq!(end.state, HostOrderState::Cancelled);
    assert_eq!(end.end_reason, Some(HostEndReason::UpstreamCancel));
    assert_eq!(end.payload_location, Some(at("P-ALT")));
}

/// A payload held for outstaying its limit goes where the upstream says and is not held for
/// that again; the order ends overdue.
#[test]
fn an_overdue_order_ends_overdue_at_the_place_given_since() {
    let mut run = run();
    declare_pallet(&mut run.core, Some(3_600));
    run.until(NAVIGATE, 2);
    run.core.clock.advance(3_600_000).expect("the limit passes");
    run.tick();
    assert_eq!(run.core.held().len(), 1);
    ask(&mut run, "P-ALT", "r-1").expect("taken");
    let end = ends_at(&mut run, "P-ALT");
    assert_eq!(end.state, HostOrderState::DeadlineExceeded);
    assert_eq!(end.end_reason, Some(HostEndReason::DeadlineExceeded));
}

/// Once the drop is sent to the robot the payload may be put down: from then on the change is
/// refused, whether the robot has answered or not, and once it has begun.
#[test]
fn a_change_after_the_drop_went_out_is_refused() {
    let started = DestinationRefusal::HandoverStarted;
    let mut run = run();
    run.until(NAVIGATE, 2);
    run.does_it();
    let input = run.input();
    let sent = run.core.begin_tick(&[input]).dispatches;
    assert_eq!(sent[0].spec.task_type, "drop");
    let awaited = HashMap::from([(sent[0].task_uuid, run.robot)]);
    run.core.set_awaited_answers(awaited);
    assert_eq!(refused(&mut run, "P-ALT"), started);
    // The place it has is no change, whatever it does there.
    assert!(!ask(&mut run, "P-DST", "r-0").expect("taken").changed);
    run.core.confirm_dispatch(sent[0].task_uuid, run.robot);
    assert_eq!(refused(&mut run, "P-ALT"), started);
    run.on = Some((sent[0].task_uuid, "drop".to_owned()));
    run.tick();
    assert_eq!(refused(&mut run, "P-ALT"), started);
    completes_at(&mut run, "P-DST");
    assert_eq!(refused(&mut run, "P-ALT"), DestinationRefusal::Ended);
}

/// A drop that failed and was to go out again may have moved the payload.
#[test]
fn a_change_with_the_drop_to_go_out_again_is_refused() {
    let mut run = run();
    run.until("drop", 1);
    let (drop, _) = run.on.take().expect("the drop");
    let report = handshake_report(TransferPhase::During, PayloadHolder::Unknown);
    run.fails(drop, probe_fleet_interface::HANDSHAKE, Some(report));
    run.tick();
    let mission = run.mission();
    run.core.resume_held(mission).expect("a person says so");
    assert_eq!(
        refused(&mut run, "P-ALT"),
        DestinationRefusal::HandoverStarted
    );
}

/// The orders no change is judged for: none of that name, of another upstream, not in yet, and
/// ending.
#[test]
fn a_change_of_an_order_not_under_way_is_refused() {
    let mut run = run();
    run.until(NAVIGATE, 1);
    let input = as_said(&mut run);
    let robots = std::slice::from_ref(&input);
    let of = |source, external_id: &str| OrderKey::External {
        source,
        external_id: external_id.to_owned(),
    };
    for key in [of(OrderSource::Mes, "none"), of(OrderSource::Wms, ORDER)] {
        let answer = run.core.change_destination(&key, "P-ALT", None, robots);
        assert_eq!(answer, Err(DestinationRefusal::Unknown));
    }

    let not_taken_in = DestinationRefusal::NotTakenIn;
    let snapshot = through_the_ledger(&run.core, robots);
    let mut fresh = wider_core(LadenCancel::RefuseContinue);
    fresh.await_handover();
    fresh.restore(snapshot);
    let answer = fresh.change_destination(&key(), "P-ALT", None, robots);
    assert_eq!(answer, Err(not_taken_in), "its site is not known yet");
    let mut fresh = wider_core(LadenCancel::RefuseContinue);
    let order = HostOrder::new("early", "P-SRC", "P-DST", "pallet").with_order_id(Uuid::new_v4());
    fresh.restored_intake.push((OrderSource::Mes, order));
    let early = of(OrderSource::Mes, "early");
    let answer = fresh.change_destination(&early, "P-ALT", None, robots);
    assert_eq!(answer, Err(not_taken_in));

    // Withdrawn with nothing aboard, it ends once its robot has let go.
    run.host.cancel_request(ORDER, "m-1");
    let input = as_said(&mut run);
    tick(&mut run.core, &[input]);
    assert_eq!(refused(&mut run, "P-ALT"), DestinationRefusal::Ending);
}

/// Each way a place can be no destination, as admission judges one, and that no way leads to
/// one that is: before a robot has the order, with one on its way, and with one held.
#[test]
fn a_place_a_new_order_could_not_go_to_is_refused() {
    let unavailable = DestinationRefusal::Unavailable;
    for stage in ["comes", "carries", "held"] {
        let mut run = run();
        run.until(NAVIGATE, if stage == "comes" { 1 } else { 2 });
        if stage == "held" {
            let (drive, _) = run.on.take().expect("the drive");
            run.fails(drive, "blocked", None);
            run.tick();
        }
        for (place, why) in [
            ("nowhere", unavailable),
            ("P-OFF", unavailable),
            ("P-GIVES", unavailable),
            ("P-RF", unavailable),
            ("P-FAR", DestinationRefusal::NoRoute),
        ] {
            assert_eq!(refused(&mut run, place), why, "{stage}: {place}");
        }
        ask(&mut run, "P-ALT", "refused").expect("a request refused is judged again");
        if stage == "held" {
            let mission = run.mission();
            run.core.resume_held(mission).expect("a person says so");
        }
        completes_at(&mut run, "P-ALT");
    }
    // With no robot on it, one that is there must be able to.
    let mut run = run();
    let mut busy = as_said(&mut run);
    busy.available = false;
    tick(&mut run.core, &[busy]);
    assert_eq!(refused(&mut run, "P-RF"), unavailable);
    assert_eq!(refused(&mut run, "P-FAR"), DestinationRefusal::NoRoute);
}

/// What a new order is refused for its destination by, the change is refused for as well.
#[test]
fn a_new_order_is_refused_the_same_places() {
    for place in ["nowhere", "P-OFF", "P-GIVES", "P-RF", "P-FAR"] {
        let mut run = run_of(
            LadenCancel::RefuseContinue,
            &[(Pick, "P-SRC"), (Drop, place)],
        );
        run.tick();
        let told = run.host.status_of(ORDER).expect("judged");
        assert_eq!(told.state, HostOrderState::Rejected, "{place}");
    }
}

/// Where what is left is not one payload to put down at one place, nobody can tell which place
/// is meant.
#[test]
fn work_that_is_not_one_drop_is_refused() {
    let not_one = DestinationRefusal::NotOneDrop;
    let shapes: [&[(HostStepKind, &str)]; 4] = [
        &[
            (Pick, "P-SRC"),
            (Drop, "P-DST"),
            (Pick, "P-DST"),
            (Drop, "P-SRC"),
        ],
        &[(Pick, "P-SRC"), (Drop, "P-DST"), (Move, "A")],
        &[(Pick, "P-SRC"), (WorkInstruction, "P-SRC"), (Drop, "P-DST")],
        &[(Move, "P-SRC"), (Move, "P-DST")],
    ];
    for steps in shapes {
        let mut run = run_of(LadenCancel::RefuseContinue, steps);
        let mut able = run.input();
        able.capabilities
            .add(probe_fleet_interface::capability::WORK_INSTRUCTION_EXECUTION);
        able.available = false;
        tick(&mut run.core, &[able]);
        assert_eq!(run.core.missions().len(), 1, "taken in: {steps:?}");
        assert_eq!(refused(&mut run, "P-ALT"), not_one, "{steps:?}");
    }
    // The last payload left is one again.
    let mut run = run_of(LadenCancel::RefuseContinue, shapes[0]);
    run.until("pick", 2);
    ask(&mut run, "P-ALT", "r-1").expect("one drop is left");
    completes_at(&mut run, "P-ALT");
}

/// Orders that carry nothing have no payload to send elsewhere.
#[test]
fn a_move_is_refused() {
    let mut run = run();
    run.until(NAVIGATE, 1);
    let order = HostOrder::moving("go", "A").with_steps(vec![HostOrderStep::new(Move, "A")]);
    run.host.submit(order);
    run.tick();
    let input = as_said(&mut run);
    let go = OrderKey::External {
        source: OrderSource::Mes,
        external_id: "go".to_owned(),
    };
    let answer = run
        .core
        .change_destination(&go, "C", None, std::slice::from_ref(&input));
    assert_eq!(answer, Err(DestinationRefusal::NotOneDrop));
}

/// Where a person sent the payload is where it goes: the upstream's word does not undo it, and
/// the order ends as a person's redirect ends it.
#[test]
fn a_payload_a_person_sent_on_is_left_to_them() {
    let mut run = run_of(LadenCancel::RefuseWait, &[]);
    run.until(NAVIGATE, 2);
    run.withdraw("m-1");
    let mission = run.mission();
    assert_eq!(
        run.core.redirect_held(mission, "A", None, &[]),
        Ok(run.robot)
    );
    run.tick();
    assert_eq!(refused(&mut run, "P-ALT"), DestinationRefusal::NotOneDrop);
    let end = run.runs_to_its_end();
    assert_eq!(end.state, HostOrderState::Cancelled);
    let place = "A".to_owned();
    assert_eq!(
        end.payload_location,
        Some(HostPayloadLocation::Named { place })
    );
}

/// The same request again, its answer lost, undoes nothing asked for since; a new one is
/// carried out. Naming the place the order has changes nothing.
#[test]
fn a_request_is_carried_out_once() {
    let mut run = run();
    run.until(NAVIGATE, 1);
    assert!(ask(&mut run, "P-ALT", "r-1").expect("taken").changed);
    let once = stands(&mut run);
    let again = ask(&mut run, "P-ALT", "r-1").expect("answered as before");
    assert!(!again.changed);
    assert_eq!(stands(&mut run), once);

    assert!(ask(&mut run, "P-DST", "r-2").expect("taken").changed);
    let late = ask(&mut run, "P-ALT", "r-1").expect("answered as before");
    assert_eq!((late.changed, &*late.to), (false, "P-DST"));
    // Told by the request alone, whatever it names now.
    assert!(ask(&mut run, "nowhere", "r-1").is_ok());
    assert!(!ask(&mut run, "P-DST", "r-3").expect("taken").changed);
    let order = &run.core.orders()[0];
    assert_eq!(order.destination_changed_from(), Some("P-ALT"));
    completes_at(&mut run, "P-DST");
}

/// There and back again: before the robot has turned it goes on as it did, and after that it
/// turns once more.
#[test]
fn an_order_changed_twice_goes_to_the_last_place() {
    let mut run = run();
    run.until(NAVIGATE, 2);
    let drive = run.on.clone();
    ask(&mut run, "P-ALT", "r-1").expect("taken");
    ask(&mut run, "P-DST", "r-2").expect("taken");
    assert_eq!(cancels(&run.tick()), 0, "it is on its way there");
    assert!(run.core.to_turn.is_empty());
    assert_eq!(run.on, drive);

    ask(&mut run, "P-ALT", "r-3").expect("taken");
    assert_eq!(cancels(&run.tick()), 1);
    // Told to let go, and not heard to have: it goes where the last word says.
    ask(&mut run, "P-DST", "r-4").expect("taken");
    assert_eq!(drives_to(&run.tick().dispatches), ["B"]);
    run.tick();
    ask(&mut run, "P-ALT", "r-5").expect("taken");
    completes_at(&mut run, "P-ALT");
}

/// A place is named as in an order: by its id, or its label where the site has that.
#[test]
fn a_place_is_named_as_in_an_order() {
    for (naming, answer) in [
        (TargetNaming::Auto, Ok("P-ALT")),
        (TargetNaming::Id, Err(DestinationRefusal::Unavailable)),
    ] {
        let mut run = run();
        run.core.site.order_targets = naming;
        run.until(NAVIGATE, 1);
        let change = ask(&mut run, "Buffer 1", "r-1").map(|c| c.to);
        assert_eq!(change.as_deref().map_err(|e| *e), answer);
    }
}

/// A restart at any moment after the change was taken: the payload goes to the new place, and
/// none of it to the old.
#[test]
fn a_change_outlives_the_fleet_that_took_it() {
    for stage in [NAVIGATE, "pick"] {
        for ticks in 0..4 {
            let mut run = run();
            run.until(stage, if stage == NAVIGATE { 2 } else { 1 });
            ask(&mut run, "P-ALT", "r-1").expect("taken");
            for _ in 0..ticks {
                run.tick();
            }
            restart(&mut run, LadenCancel::RefuseContinue);
            run.tick();
            let again = ask(&mut run, "P-ALT", "r-1").expect("answered as before");
            assert!(!again.changed, "{stage} {ticks}");
            completes_at(&mut run, "P-ALT");
            let order = &run.core.orders()[0];
            assert_eq!(order.destination_changed_from(), Some("P-DST"));
        }
    }
}

/// So does one that had a held robot go on.
#[test]
fn a_held_order_that_went_on_by_a_change_outlives_the_fleet() {
    for ticks in 0..3 {
        let mut run = run_of(LadenCancel::RefuseWait, &PICK_AND_DROP);
        run.until(NAVIGATE, 2);
        run.withdraw("m-1");
        run.stands_held_at_the_wait_node();
        ask(&mut run, "P-ALT", "r-1").expect("taken");
        for _ in 0..ticks {
            run.tick();
        }
        restart(&mut run, LadenCancel::RefuseWait);
        run.tick();
        completes_at(&mut run, "P-ALT");
    }
}

/// The robot let drive on when it was held says late that it came to the old place, in the list
/// of what it finished: that says nothing of the drive to the new one.
#[test]
fn a_late_word_of_the_old_drive_is_not_taken_for_the_new_one() {
    for on_cancel in ALL {
        let mut run = run_of(on_cancel, &PICK_AND_DROP);
        run.until(NAVIGATE, 2);
        let (old, _) = run.on.clone().expect("the drive");
        if on_cancel == LadenCancel::RefuseContinue {
            ask(&mut run, "P-ALT", "r-1").expect("taken");
            run.tick();
        } else {
            run.withdraw("m-1");
            ask(&mut run, "P-ALT", "r-1").expect("taken");
        }
        let mut said = run.input();
        said.available = false;
        said.reported_completed = vec![old];
        said.task_events = vec![RobotTaskEvent::TaskCompleted {
            robot_id: run.robot,
            task_id: old,
        }];
        let sent = tick(&mut run.core, &[said]);
        assert!(sent.dispatches.iter().all(|d| d.spec.task_type != "drop"));
        let open = states(&run)
            .into_iter()
            .filter(|(.., s)| *s != TaskState::Completed)
            .map(|(kind, to, _)| (kind, to.unwrap_or_default()))
            .collect::<Vec<_>>();
        let to = |kind: &str, place: &str| (kind.to_owned(), place.to_owned());
        assert_eq!(open, [to(NAVIGATE, "C"), to("drop", "P-ALT")]);
    }
}

/// The drive to the old place is among the tasks a restart reads of the order once that is
/// done: a robot that names it then is told to stop, and is no stranger.
#[test]
fn the_old_drive_is_ended_work_once_the_order_is_done() {
    let mut run = run_of(LadenCancel::RefuseContinue, &PICK_AND_DROP);
    run.until(NAVIGATE, 2);
    let (old, _) = run.on.clone().expect("the drive");
    ask(&mut run, "P-ALT", "r-1").expect("taken");
    completes_at(&mut run, "P-ALT");
    let rows = run.core.order_ledger_rows(&[]);
    let missions = run.core.missions().iter();
    let mut now = missions.flat_map(|m| m.dag().tasks());
    assert!(
        now.all(|t| t.id().as_uuid() != old),
        "another took its place"
    );
    let ended = crate::linked_bench::tasks_of(&rows[0].missions);
    assert!(ended.contains(&old), "{old} of {ended:?}");
}

/// A robot that lists the drives it finished, as ours do, stops short of its drop to wait: the
/// one that brought it there is still on its list as it is to come back.
#[test]
fn a_robot_that_waited_comes_back_though_it_lists_its_way_there_as_done() {
    let mut run = run_of(LadenCancel::RefuseWait, &PICK_AND_DROP);
    run.until(NAVIGATE, 2);
    let (came, _) = run.on.clone().expect("the drive");
    run.does_it();
    run.withdraw("m-1");
    run.stands_held_at_the_wait_node();
    let mission = run.mission();
    run.core.resume_held(mission).expect("a person says so");
    let mut said = run.input();
    said.reported_completed = vec![came];
    let sent = tick(&mut run.core, &[said]);
    assert_eq!(drives_to(&sent.dispatches), ["B"], "before it drops");
}

/// How a held order goes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GoesOn {
    ByAPerson,
    ToTheSamePlace,
    ToAnother,
    SentOnByAPerson,
    ToTheSamePlaceWithdrawn,
}

impl GoesOn {
    /// Whether the site takes the withdrawal, and the robot stands where it stopped.
    const fn is_withdrawn(self) -> bool {
        matches!(self, Self::SentOnByAPerson | Self::ToTheSamePlaceWithdrawn)
    }

    /// Has the order go on. Returns the node its robot is to drive to.
    fn goes_on(self, run: &mut Run) -> &'static str {
        let mission = run.mission();
        match self {
            Self::ByAPerson => {
                run.core.resume_held(mission).expect("resumes");
                "B"
            }
            Self::SentOnByAPerson => {
                run.core
                    .redirect_held(mission, "A", None, &[])
                    .expect("goes");
                "A"
            }
            Self::ToAnother => {
                ask(run, "P-ALT", "r-1").expect("taken");
                "C"
            }
            Self::ToTheSamePlace | Self::ToTheSamePlaceWithdrawn => {
                ask(run, "P-DST", "r-1").expect("taken");
                "B"
            }
        }
    }
}

/// The robot's word that it came to the end of its drive crosses the cancel of that, and it
/// lists the drive as done from then on. However the order goes on, the robot drives there
/// again: the end of the drive before says nothing of where it is by now.
#[test]
fn a_drive_that_ended_as_it_was_cancelled_is_driven_again() {
    use GoesOn::{ByAPerson, SentOnByAPerson, ToAnother, ToTheSamePlace, ToTheSamePlaceWithdrawn};
    let mut early = Vec::new();
    for (steps, how) in [
        (&[][..], ByAPerson),
        (&[], ToTheSamePlace),
        (&[], ToAnother),
        (&[], SentOnByAPerson),
        (&[], ToTheSamePlaceWithdrawn),
        (&PICK_AND_DROP, ByAPerson),
        (&PICK_AND_DROP, ToTheSamePlace),
        (&PICK_AND_DROP, ToAnother),
        (&PICK_AND_DROP, ToTheSamePlaceWithdrawn),
    ] {
        for restarts in [false, true] {
            let what = format!("{how:?}, {} steps, restarts: {restarts}", steps.len());
            let on_cancel = if how.is_withdrawn() {
                LadenCancel::AcceptHold
            } else {
                LadenCancel::RefuseWait
            };
            let mut run = run_of(on_cancel, steps);
            run.until(NAVIGATE, 2);
            let (came, _) = run.on.clone().expect("the drive");
            run.withdraw("m-1");
            run.says.clear();
            run.on = None;
            run.at = (20.0, 0.0);
            run.says.push(RobotTaskEvent::TaskCompleted {
                robot_id: run.robot,
                task_id: came,
            });
            if how.is_withdrawn() {
                run.tick();
                run.at = (10.0, 0.0);
            } else {
                run.stands_held_at_the_wait_node();
            }
            let to = how.goes_on(&mut run);
            if restarts {
                restart(&mut run, on_cancel);
            }
            let mut sent = Vec::new();
            for _ in 0..4 {
                let mut said = run.input();
                said.reported_completed = vec![came];
                for out in tick(&mut run.core, &[said]).dispatches {
                    run.core.confirm_dispatch(out.task_uuid, run.robot);
                    let target = out.spec.target.as_ref().expect("a place").place();
                    sent.push(format!("{} {target}", out.spec.task_type));
                    run.on = Some((out.task_uuid, out.spec.task_type));
                }
            }
            let told = run.host.status_of(ORDER).expect("told");
            if sent != [format!("{NAVIGATE} {to}")] || told.state.is_final() {
                early.push(format!("{what}: sent {sent:?}, told {:?}", told.state));
                continue;
            }
            if how == SentOnByAPerson {
                let end = run.runs_to_its_end();
                let place = "A".to_owned();
                let named = HostPayloadLocation::Named { place };
                assert_eq!(end.payload_location, Some(named), "{what}");
                continue;
            }
            let place = match (how, steps.is_empty()) {
                (ToAnother, true) => "C",
                (ToAnother, false) => "P-ALT",
                (_, true) => "B",
                (_, false) => "P-DST",
            };
            ends_at(&mut run, place);
        }
    }
    assert!(early.is_empty(), "{early:#?}");
}

/// What a person, a stop or a fault held an order for is not the upstream's to undo: the order
/// takes the new place and stands with its alarm, and goes there once a person has it go on.
/// Told of the place it has, it stands as well.
#[test]
fn an_order_held_for_anything_but_the_upstream_takes_the_new_place_and_stands() {
    let mut went = Vec::new();
    for held_for in [
        EndReason::TaskFailed,
        EndReason::EmergencyStop,
        EndReason::CircuitBreaker,
        EndReason::RestoredUnclaimed,
        EndReason::SolutionStop,
        EndReason::RestartSuspect,
        EndReason::OperatorCancel,
        EndReason::WorldSwap,
    ] {
        for restarts in [false, true] {
            let mut run = run();
            run.until(NAVIGATE, 2);
            let mission = run.mission();
            run.core.cancel_mission(mission).expect("it runs");
            let taken_away = matches!(held_for, EndReason::OperatorCancel | EndReason::WorldSwap);
            let hold = run.core.held.values_mut().next().expect("held");
            hold.cause = held_for;
            if !taken_away {
                hold.outcome = HeldOutcome::MissionFailed;
            }
            run.on = None;
            run.tick();
            let same = ask(&mut run, "P-DST", "r-0").expect("taken");
            assert_eq!((same.changed, same.went_on), (false, None), "{held_for:?}");
            let change = ask(&mut run, "P-ALT", "r-1").map(|c| (c.changed, c.went_on));
            if change != Ok((true, None)) {
                went.push(format!("{held_for:?}: {change:?}"));
                continue;
            }
            if restarts {
                restart(&mut run, LadenCancel::RefuseContinue);
            }
            for _ in 0..5 {
                assert!(run.tick().dispatches.is_empty(), "{held_for:?}");
            }
            let hold = run.core.held().values().next().expect("held still");
            assert_eq!(hold.cause, held_for);
            assert!(order_alarm_on(&run.core, order_alarm::HELD_CODE, mission).is_some());
            assert!(run.core.held_missions()[0].can_resume, "{held_for:?}");
            assert_eq!(run.core.resume_held(mission), Ok(run.robot));
            let end = ends_at(&mut run, "P-ALT");
            let ends = if taken_away {
                HostOrderState::Cancelled
            } else {
                HostOrderState::Completed
            };
            assert_eq!(end.state, ends, "{held_for:?}");
        }
    }
    assert!(went.is_empty(), "{went:#?}");
}

/// The payload outstayed its limit as its robot waited for a word of where it is to go: it
/// goes where the upstream says all the same, and the order ends overdue.
#[test]
fn an_order_that_became_overdue_as_it_waited_goes_where_the_upstream_says() {
    for to in ["P-ALT", "P-DST"] {
        let mut run = run_of(LadenCancel::RefuseWait, &PICK_AND_DROP);
        declare_pallet(&mut run.core, Some(3_600));
        run.until(NAVIGATE, 2);
        run.withdraw("m-1");
        run.stands_held_at_the_wait_node();
        run.core.clock.advance(3_600_000).expect("the limit passes");
        run.tick();
        let change = ask(&mut run, to, "r-1").expect("taken");
        assert_eq!(change.went_on, Some(run.robot));
        for _ in 0..3 {
            run.tick();
            assert!(run.core.held().is_empty(), "{to}: it is held again");
        }
        let end = ends_at(&mut run, to);
        assert_eq!(end.state, HostOrderState::DeadlineExceeded);
        assert_eq!(end.end_reason, Some(HostEndReason::DeadlineExceeded));
    }
}

/// With work after its drop, or another drop, no word tells where else the payload is to go.
/// That it is to go where it was does, and has the robot that waits go on.
#[test]
fn an_order_of_several_steps_that_waits_goes_on_to_where_it_was_going() {
    let shapes: [&[(HostStepKind, &str)]; 2] = [
        &[(Pick, "P-SRC"), (Drop, "P-DST"), (Move, "A")],
        &[
            (Pick, "P-SRC"),
            (Drop, "P-UP"),
            (Pick, "P-SRC"),
            (Drop, "P-DST"),
        ],
    ];
    for steps in shapes {
        for stands in [false, true] {
            let mut run = run_of(LadenCancel::RefuseWait, steps);
            if stands {
                run.until(NAVIGATE, 2);
            } else {
                run.until("pick", 1);
            }
            run.withdraw("m-1");
            if stands {
                run.stands_held_at_the_wait_node();
            }
            assert_eq!(refused(&mut run, "P-ALT"), DestinationRefusal::NotOneDrop);
            let change = ask(&mut run, "P-DST", "r-1").expect("taken");
            assert!(!change.changed);
            assert_eq!(change.went_on, stands.then_some(run.robot));
            let end = run.runs_to_its_end();
            assert_eq!(end.state, HostOrderState::Completed, "{steps:?} {stands}");
        }
    }
}

/// Whether the robot that has the payload can work at the new place, and get there, only what
/// is known of the robot tells. With no word from it since a restart, the change is to be
/// asked for again.
#[test]
fn a_change_waits_for_the_word_of_the_robot_that_has_the_payload() {
    let mut run = run();
    run.until(NAVIGATE, 2);
    let mut unheard = as_said(&mut run);
    unheard.heard = false;
    for inputs in [&[][..], &[unheard]] {
        for place in ["P-RF", "P-ALT"] {
            let answer = run
                .core
                .change_destination(&key(), place, Some("r-1"), inputs);
            assert_eq!(answer, Err(DestinationRefusal::NotTakenIn), "{place}");
        }
        // Nothing of this hangs on the robot.
        let nowhere = run.core.change_destination(&key(), "nowhere", None, inputs);
        assert_eq!(nowhere, Err(DestinationRefusal::Unavailable));
        let same = run.core.change_destination(&key(), "P-DST", None, inputs);
        assert!(!same.expect("no change").changed);
    }
    // Not heard for now, it is what it was.
    let mut silent = as_said(&mut run);
    silent.silent = true;
    let silent = [silent];
    let answer = run.core.change_destination(&key(), "P-RF", None, &silent);
    assert_eq!(answer, Err(DestinationRefusal::Unavailable));
    ask(&mut run, "P-ALT", "r-1").expect("heard, it is judged");
    completes_at(&mut run, "P-ALT");
}

/// Withdrawn once more since the upstream said where its payload goes, the order waits for
/// another word of that: a person does not have it go on to the place said before.
#[test]
fn an_order_withdrawn_again_waits_for_another_word() {
    let mut run = run_of(LadenCancel::AcceptHold, &PICK_AND_DROP);
    run.until(NAVIGATE, 2);
    run.withdraw("m-1");
    ask(&mut run, "P-ALT", "r-1").expect("taken");
    run.tick();
    run.tick();
    let (drive, _) = run.on.take().expect("on its way");
    run.fails(drive, "blocked", None);
    run.tick();
    let mission = run.mission();
    assert!(run.core.held_missions()[0].can_resume);
    run.withdraw("m-2");
    assert!(!run.core.held_missions()[0].can_resume);
    assert_eq!(run.core.resume_held(mission), Err(HoldError::NotResumable));
    let same = ask(&mut run, "P-ALT", "r-2").expect("taken");
    assert_eq!((same.changed, same.went_on), (false, None));
    assert_eq!(run.core.resume_held(mission), Ok(run.robot));
    let end = ends_at(&mut run, "P-ALT");
    assert_eq!(end.state, HostOrderState::Cancelled);
}

/// A pick its robot was told to stop, and ends after a person has had the order go on, is done:
/// unlike the end of a drive, it holds whenever the robot says it. The payload is not picked
/// up twice.
#[test]
fn a_pick_ended_after_the_order_went_on_is_not_done_again() {
    let mut run = run();
    run.until("pick", 1);
    let order = run.core.orders()[0].order().id().as_uuid();
    assert_eq!(run.core.quarantine_order(order).0, 1);
    let mission = run.mission();
    run.core.resume_held(mission).expect("a person says so");
    assert!(run.tick().dispatches.is_empty(), "it is on it still");
    run.does_it();
    assert_eq!(drives_to(&run.tick().dispatches), ["B"]);
    completes_at(&mut run, "P-DST");
}

/// Where a ledger is to hold the change first, the robot drives on until it does: handed over is
/// not written, and written before that is not the change.
#[test]
fn a_robot_turns_off_once_the_ledger_holds_the_change() {
    let mut run = run();
    run.until(NAVIGATE, 2);
    let order = ask(&mut run, "P-ALT", "r-1").expect("taken").order;
    run.core.turn_once_written(order);
    let holds = |_| true;
    run.core.note_turns_written(holds);
    assert_eq!(cancels(&run.tick()), 0, "it was not handed over");
    run.core.note_turns_handed_over();
    run.core.note_turns_written(|id| id != order);
    assert_eq!(cancels(&run.tick()), 0, "it is not written");
    run.core.note_turns_written(holds);
    assert_eq!(cancels(&run.tick()), 1);
    completes_at(&mut run, "P-ALT");
    assert!(run.core.turns_unwritten.is_empty());
}

/// The solution stops at once, and its robots are to stand: an order held for the upstream takes
/// the new place and stands as well. It goes on by the upstream's word once the fleet serves
/// again.
#[test]
fn a_word_of_the_upstreams_moves_no_robot_of_a_stopped_solution() {
    for on_cancel in [LadenCancel::RefuseWait, LadenCancel::AcceptHold] {
        let mut run = run_of(on_cancel, &PICK_AND_DROP);
        run.until(NAVIGATE, 2);
        run.withdraw("m-1");
        run.tick();
        run.core.begin_stop(true);
        let change = ask(&mut run, "P-ALT", "r-1").expect("taken");
        assert_eq!((change.changed, change.went_on), (true, None));
        for _ in 0..3 {
            assert!(run.tick().dispatches.is_empty(), "{on_cancel:?}");
        }
        assert_eq!(run.core.held().len(), 1);
        run.core.resume_service();
        let again = ask(&mut run, "P-ALT", "r-2").expect("taken");
        assert_eq!((again.changed, again.went_on), (false, Some(run.robot)));
        ends_at(&mut run, "P-ALT");
    }
}

/// The payload outstayed its limit as its order stood for a person. Once that one has it go
/// on, it goes to the end, where the upstream said meanwhile or where it was going, and ends
/// overdue: the limit does not hold it once more, nor after a restart, nor where its robot
/// stops again on the way.
#[test]
fn an_order_that_became_overdue_as_it_stood_for_a_person_goes_on_to_the_end() {
    let mut wrong = Vec::new();
    for held_for in [
        EndReason::CircuitBreaker,
        EndReason::TaskFailed,
        EndReason::UpstreamCancel,
    ] {
        for to in [Some("P-ALT"), Some("P-DST"), None] {
            for (before, after) in [(false, false), (true, false), (false, true)] {
                let what = format!("{held_for:?} {to:?} {before} {after}");
                let mut run = run();
                declare_pallet(&mut run.core, Some(3_600));
                run.until(NAVIGATE, 2);
                let mission = run.mission();
                run.core.cancel_mission(mission).expect("it runs");
                let hold = run.core.held.values_mut().next().expect("held");
                hold.cause = held_for;
                hold.outcome = HeldOutcome::MissionFailed;
                run.on = None;
                run.tick();
                // To one that waits for the upstream, its word is what has it go on.
                if let Some(to) = to.filter(|_| held_for != EndReason::UpstreamCancel) {
                    let change = ask(&mut run, to, "r-1").expect("taken");
                    assert_eq!(change.went_on, None, "{what}");
                }
                run.core.clock.advance(3_600_000).expect("the limit passes");
                run.tick();
                if before {
                    restart(&mut run, LadenCancel::RefuseContinue);
                    // Its clock starts over, with the limit as far ahead as when it was set.
                    run.core.clock.advance(3_600_000).expect("the limit passes");
                    run.tick();
                }
                assert!(run.core.held_missions()[0].can_resume, "{what}");
                assert_eq!(run.core.resume_held(mission), Ok(run.robot), "{what}");
                run.tick();
                if after {
                    restart(&mut run, LadenCancel::RefuseContinue);
                    // Its clock starts over, with the limit as far ahead as when it was set.
                    run.core.clock.advance(3_600_000).expect("the limit passes");
                    run.tick();
                }
                if let Some(hold) = run.core.held().values().next().cloned() {
                    let again = run.core.resume_held(mission);
                    wrong.push(format!(
                        "{what}: held again for {:?}: {again:?}",
                        hold.cause
                    ));
                    continue;
                }
                let place = match to {
                    Some("P-ALT") if held_for != EndReason::UpstreamCancel => "P-ALT",
                    _ => "P-DST",
                };
                let end = ends_at(&mut run, place);
                assert_eq!(end.state, HostOrderState::DeadlineExceeded, "{what}");
                let reason = Some(HostEndReason::DeadlineExceeded);
                assert_eq!(end.end_reason, reason, "{what}");
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Sent on past its limit by a person and stopped again, the order may be sent on again, and
/// ends overdue all the same. That the limit passed is told once, as it is sent on.
#[test]
fn an_overdue_order_a_person_sent_on_may_be_sent_on_again() {
    let mut run = run();
    declare_pallet(&mut run.core, Some(3_600));
    run.until(NAVIGATE, 2);
    let mission = run.mission();
    let (drive, _) = run.on.take().expect("on its way");
    run.fails(drive, "blocked", None);
    run.tick();
    run.core.clock.advance(3_600_000).expect("the limit passes");
    run.tick();
    assert_eq!(run.core.resume_held(mission), Ok(run.robot));
    run.tick();
    run.tick();
    let (drive, _) = run.on.take().expect("on its way again");
    run.fails(drive, "blocked", None);
    run.tick();
    let hold = run.core.held().values().next().expect("held").clone();
    assert_eq!(hold.cause, EndReason::TaskFailed);
    assert_eq!(hold.outcome, HeldOutcome::DeadlineExceeded);
    assert!(order_alarm_on(&run.core, order_alarm::DEADLINE_CODE, mission).is_some());
    assert_eq!(run.core.resume_held(mission), Ok(run.robot));
    let end = ends_at(&mut run, "P-DST");
    assert_eq!(end.state, HostOrderState::DeadlineExceeded);
    let told = run.core.event_log().events().iter().filter(|event| {
        matches!(event, ProbeEvent::AlarmRaised { alarm_code, standing: false, .. }
            if alarm_code == order_alarm::DEADLINE_CODE)
    });
    assert_eq!(told.count(), 1);
}

/// With nothing aboard there is no payload to take to its end: an order whose limit passed as
/// it stood for a person ends overdue once that one has it go on.
#[test]
fn an_overdue_order_with_nothing_aboard_ends_as_a_person_has_it_go_on() {
    let mut run = run();
    declare_pallet(&mut run.core, Some(3_600));
    run.until(NAVIGATE, 1);
    let mission = run.mission();
    let order = run.core.order_of_mission(mission).expect("an order");
    assert_eq!(run.core.quarantine_order(order).0, 1);
    run.on = None;
    run.tick();
    run.core.clock.advance(3_600_000).expect("the limit passes");
    run.tick();
    run.core.resume_held(mission).expect("a person says so");
    run.tick();
    let end = run.host.status_of(ORDER).expect("told");
    assert_eq!(end.state, HostOrderState::DeadlineExceeded);
}
