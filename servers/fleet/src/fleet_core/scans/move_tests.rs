//! The lines an order's work makes for the record of payload instances: where each payload
//! whose identity is known came to be, and how often it was used.

use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
use probe_fleet_interface::{HANDSHAKE, ScanReport};
use probe_host_interface::HostStepKind::{self, Drop, Move, Pick};
use probe_host_interface::{HostOrder, HostOrderState, HostOrderStep};

use super::super::refused_cancels::tests::{Run, floor, port};
use super::super::tests::{
    equipment_port, handshake_report, pinned, pinned_steps_order, through_a_ledger_that_kept,
};
use super::super::{ProtocolExecutor, Settlement, Uuid, WorldContext};
use super::stop_tests::{
    NAMED, WRONG, core_with, declare, picks_and_reads, reading, redirects, restarted, run, run_of,
};
use crate::payload_hold::PayloadFound;
use crate::payload_moves::{MovePlace, PayloadMove};
use crate::site_policy::OnMismatch;

/// Every line the ledger is handed, oldest first.
fn lines(run: &Run) -> Vec<PayloadMove> {
    let rows = run.core.order_ledger_rows(&[]);
    rows.into_iter().flat_map(|row| row.moves).collect()
}

/// `lines` as `what payload place`, the robot's own place as `robot`, with a `+` on each that
/// counts as a use.
fn told(run: &Run) -> Vec<String> {
    lines(run)
        .iter()
        .map(|line| {
            let place = match &line.place {
                MovePlace::Robot(robot) => {
                    assert_eq!(*robot, run.robot);
                    "robot".to_owned()
                }
                place => match place.id() {
                    Some(id) => format!("{}:{id}", place.kind()),
                    None => place.kind().to_owned(),
                },
            };
            let uses = if line.counts { " +" } else { "" };
            format!("{} {} {place}{uses}", line.kind.as_str(), line.payload_id)
        })
        .collect()
}

/// A core whose one order carried a payload that was read, and ended.
pub(crate) fn core_with_a_use() -> super::super::FleetCore {
    let mut run = run();
    picks_and_reads(&mut run, NAMED);
    run.runs_to_its_end();
    assert_eq!(uses(&run), 1);
    run.core
}

fn uses(run: &Run) -> usize {
    lines(run).iter().filter(|line| line.counts).count()
}

fn running(steps: &[(HostStepKind, &str)]) -> Run {
    Run::naming(core_with(OnMismatch::Wait, true), steps, NAMED)
}

/// The pick or drop the robot is on stops with its payload anywhere, and the work is held.
fn stops(run: &mut Run) {
    let (step, _) = run.on.take().expect("on a pick or drop");
    let report = handshake_report(TransferPhase::During, PayloadHolder::Unknown);
    run.fails(step, HANDSHAKE, Some(report));
    run.tick();
    assert_eq!(run.core.held().len(), 1);
}

fn found(run: &mut Run, found: PayloadFound) {
    let mission = run.mission();
    let resumed = run.core.resume_from(mission, Some(found), &[]);
    resumed.expect("it goes on");
}

#[test]
fn a_payload_carried_once_is_used_once() {
    let mut run = run();
    assert_eq!(told(&run), [""; 0]);
    picks_and_reads(&mut run, NAMED);
    assert_eq!(told(&run), ["loaded C-1 robot"]);
    assert_eq!(run.runs_to_its_end().state, HostOrderState::Completed);
    assert_eq!(
        told(&run),
        ["loaded C-1 robot", "put_down C-1 port:P-DST +"]
    );
    let told = lines(&run);
    let order = run.core.orders()[0].order().id().as_uuid();
    for line in &told {
        assert_eq!(line.robot_id, Some(run.robot));
        assert_eq!(line.payload_type.as_deref(), Some("pallet"));
    }
    assert_eq!(run.core.order_ledger_rows(&[])[0].order_id, order);
    // Learned in one instant, the later line still says that it is the later.
    assert!(told[0].at_ms < told[1].at_ms);
    assert_ne!(told[0].id, told[1].id);
}

#[test]
fn a_wrong_payload_is_on_the_robot_and_the_one_looked_for_is_nowhere_known() {
    let mut run = run();
    picks_and_reads(&mut run, WRONG);
    assert_eq!(told(&run), ["loaded C-2 robot", "missing C-1 port:P-SRC"]);
    run.stands_held_at_the_wait_node();
    redirects(&mut run, "P-NEW").expect("sent on");
    run.runs_to_its_end();
    assert_eq!(
        told(&run)[2..],
        ["put_down C-2 port:P-NEW +"],
        "the work a person sent on is a use, and no settlement"
    );
}

#[test]
fn a_wrong_payload_the_site_has_carried_on_is_used() {
    let mut run = run_of(OnMismatch::CarryOn, true, NAMED);
    picks_and_reads(&mut run, WRONG);
    assert_eq!(run.runs_to_its_end().state, HostOrderState::Completed);
    assert_eq!(told(&run)[2..], ["put_down C-2 port:P-DST +"]);
}

/// A payload nobody could read has no line, wherever it goes, until a person says which it is.
#[test]
fn an_unread_payload_has_lines_only_once_a_person_named_it() {
    let mut run = run();
    picks_and_reads(&mut run, None);
    run.stands_held_at_the_wait_node();
    assert_eq!(told(&run), [""; 0]);
    let mission = run.mission();
    let entered = run.core.confirm_payload_id(mission, "C-1", None);
    entered.expect("taken");
    assert_eq!(told(&run), ["loaded C-1 robot"]);
    run.runs_to_its_end();
    assert_eq!(told(&run)[1..], ["put_down C-1 port:P-DST +"]);

    let mut unnamed = run_of(OnMismatch::Wait, true, NAMED);
    picks_and_reads(&mut unnamed, None);
    unnamed.stands_held_at_the_wait_node();
    redirects(&mut unnamed, "P-NEW").expect("sent on");
    unnamed.runs_to_its_end();
    assert_eq!(told(&unnamed), [""; 0]);
}

/// So has one of a type the fleet does not read: the number a robot gives it is its own.
#[test]
fn a_payload_of_a_type_not_read_has_no_lines() {
    let mut run = run();
    declare(&mut run.core, None, None);
    picks_and_reads(&mut run, WRONG);
    run.runs_to_its_end();
    assert_eq!(told(&run), [""; 0]);
}

/// A person who settles the work says where the payload is, and it was not used.
#[test]
fn a_settled_payload_is_where_the_person_says_and_was_not_used() {
    let words = |place: &str| Settlement::Elsewhere {
        place: place.to_owned(),
    };
    for (settlement, place) in [
        (Settlement::Delivered, "port:P-DST"),
        (Settlement::ReturnedToOrigin, "port:P-SRC"),
        (words("P-NEW"), "port:P-NEW"),
        (words("W"), "node:W"),
        (words("the shelf"), "unknown:the shelf"),
        (Settlement::Unknown, "unknown"),
    ] {
        let mut run = run();
        picks_and_reads(&mut run, WRONG);
        let mission = run.mission();
        run.core
            .settle_held(mission, &settlement)
            .expect("it is held");
        assert_eq!(told(&run)[2..], [format!("settled C-2 {place}")]);
        assert_eq!(uses(&run), 0);
        let at: Vec<u64> = lines(&run).iter().map(|line| line.at_ms).collect();
        assert!(at[2] > at[0]);
    }
    let mut unread = run();
    picks_and_reads(&mut unread, None);
    let mission = unread.mission();
    let settled = unread.core.settle_held(mission, &Settlement::Delivered);
    settled.expect("it is held");
    assert_eq!(told(&unread), [""; 0]);
}

/// The second pick stops before anything is read of its payload: nobody knows which that is,
/// and the word of where it went says nothing of the one put down before.
#[test]
fn a_settlement_of_an_unknown_payload_does_not_move_the_one_before() {
    let mut run = running(&[
        (Pick, "P-SRC"),
        (Drop, "P-DST"),
        (Pick, "P-SRC"),
        (Drop, "P-DST"),
    ]);
    picks_and_reads(&mut run, NAMED);
    run.reads = None;
    run.until("pick", 1);
    let before = ["loaded C-1 robot", "put_down C-1 port:P-DST +"];
    assert_eq!(told(&run), before);
    stops(&mut run);
    let mission = run.mission();
    let place = "P-NEW".to_owned();
    let settled = run
        .core
        .settle_held(mission, &Settlement::Elsewhere { place });
    settled.expect("it is held");
    assert_eq!(told(&run), before);
}

/// A run that reads the work back tells the lines it had again, under the same ids, and the
/// end that comes late is the use.
#[test]
fn a_restart_tells_the_same_lines_and_a_late_end_counts_once() {
    let mut run = run();
    picks_and_reads(&mut run, NAMED);
    let before = lines(&run);
    restarted(&mut run);
    assert_eq!(lines(&run), before);
    run.until("drop", 1);
    let drop = run.on.as_ref().expect("on the drop").0;
    restarted(&mut run);
    run.does_it();
    let mut late = run.input();
    late.reported_completed = vec![drop];
    super::super::tests::tick(&mut run.core, &[late.clone()]);
    let after = lines(&run);
    assert_eq!(after.len(), 2, "{after:?}");
    super::super::tests::tick(&mut run.core, &[late]);
    assert_eq!(lines(&run), after);
    assert_eq!(uses(&run), 1);
}

/// What a build that took identifiers with the blanks around them has left of `run`.
fn from_an_older_build(run: &Run) -> crate::persist::FleetPersistSnapshot {
    through_a_ledger_that_kept(&run.core, &[], |json| {
        json.replace("\"C-1\"", "\" C-1\\r\\n\"")
    })
}

/// An order under way as the fleet is updated names its payload with the blanks an earlier
/// build kept, and so does what was read by then. The payload is the order's all the same, and
/// is told of by the name it has now.
#[test]
fn an_identifier_kept_with_its_blanks_is_read_back_without_them() {
    for read_before in [false, true] {
        let mut run = run();
        run.until("pick", 1);
        if read_before {
            picks_and_reads(&mut run, NAMED);
        }
        let mut core = core_with(OnMismatch::Wait, true);
        core.set_host(Box::new(run.host.clone()));
        core.restore(from_an_older_build(&run));
        run.core = core;
        if !read_before {
            picks_and_reads(&mut run, NAMED);
        }
        assert!(run.core.held().is_empty(), "read before: {read_before}");
        assert_eq!(told(&run), ["loaded C-1 robot"]);
        assert_eq!(run.runs_to_its_end().state, HostOrderState::Completed);
    }
}

/// A drop that comes to its end before the handover is one all the same: the fleet knew as
/// the pick went out that the payload is read.
#[test]
fn a_use_before_the_handover_is_told() {
    let mut run = run();
    run.until("pick", 1);
    let pick = run.on.as_ref().expect("on the pick").0;
    restarted(&mut run);
    run.core
        .set_payload_facts(crate::payload_fit::PayloadFacts::default());
    run.core.await_handover();
    run.reads = Some(reading(pick, NAMED));
    run.does_it();
    run.tick();
    assert_eq!(told(&run), ["loaded C-1 robot"]);
}

/// Said to be aboard, and found at the equipment after all, the payload is picked again: it
/// is on the robot anew and is used once.
#[test]
fn a_pick_done_over_is_still_one_use() {
    let mut run = running(&[(Pick, "P-SRC"), (Drop, "P-DST")]);
    run.until("pick", 1);
    let first = run.on.as_ref().expect("on the pick").0;
    run.reads = Some(reading(first, NAMED));
    stops(&mut run);
    found(&mut run, PayloadFound::OnRobot);
    let before = lines(&run);
    assert_eq!(told(&run), ["loaded C-1 robot"]);
    run.tick();
    let (drive, _) = run.on.take().expect("the drive");
    run.fails(drive, "blocked", None);
    run.tick();
    found(&mut run, PayloadFound::AtEquipment);
    run.tick();
    let again = run.on.as_ref().expect("on the pick again").0;
    assert_ne!(first, again);
    run.reads = Some(ScanReport {
        attempt: 2,
        ..reading(again, NAMED)
    });
    run.does_it();
    run.tick();
    let after = lines(&run);
    assert_eq!(told(&run), ["loaded C-1 robot"]);
    assert_ne!(after[0].id, before[0].id, "a line of its own");
    run.runs_to_its_end();
    assert_eq!(uses(&run), 1);
}

/// A drop a person took for done and took back is a use already when it is done over: only
/// its place is told again.
#[test]
fn a_drop_done_over_is_still_one_use() {
    let mut run = running(&[(Pick, "P-SRC"), (Drop, "P-DST"), (Move, "A")]);
    picks_and_reads(&mut run, NAMED);
    run.until("drop", 1);
    stops(&mut run);
    found(&mut run, PayloadFound::AtEquipment);
    assert_eq!(told(&run)[1..], ["put_down C-1 port:P-DST +"]);
    let first = lines(&run)[1].id;
    run.tick();
    let (drive, _) = run.on.take().expect("the drive");
    run.fails(drive, "blocked", None);
    run.tick();
    found(&mut run, PayloadFound::OnRobot);
    run.runs_to_its_end();
    assert_eq!(told(&run)[1..], ["put_down C-1 port:P-DST"]);
    assert_ne!(lines(&run)[1].id, first);
}

/// Where one order picks and another puts down, the second knows which payload that is by
/// the first, a restart between them or not, or an update from a build that kept its blanks.
#[test]
fn a_payload_put_down_by_another_order_is_used() {
    for (restarts, updated) in [(false, false), (true, false), (true, true)] {
        let mut run = running(&[(Pick, "P-SRC")]);
        picks_and_reads(&mut run, NAMED);
        assert_eq!(told(&run), ["loaded C-1 robot"]);
        let mut drop = HostOrder::new("MES-DROP", "P-SRC", "P-DST", "pallet")
            .with_steps(vec![HostOrderStep::new(Drop, "P-DST")]);
        drop.robot = Some("R-1".to_owned());
        if restarts {
            let robot = run.robot;
            let mut snapshot = if updated {
                from_an_older_build(&run)
            } else {
                super::super::tests::through_the_ledger(&run.core, &[])
            };
            snapshot.laden = vec![robot];
            let mut core = core_with(OnMismatch::Wait, true);
            core.set_host(Box::new(run.host.clone()));
            core.restore(snapshot);
            run.core = core;
        }
        run.host.submit(drop);
        for _ in 0..12 {
            run.tick();
            if run.on.is_some() {
                run.does_it();
            }
        }
        let dropped = run.host.status_of("MES-DROP").expect("a report");
        assert_eq!(dropped.state, HostOrderState::Completed);
        let last = told(&run).pop();
        assert_eq!(last.as_deref(), Some("put_down C-1 port:P-DST +"));
        assert_eq!(uses(&run), 1);
        // The next payload it puts down is another, of which nothing is known.
        assert!(!run.core.aboard_ids.contains_key(&run.robot));
    }
}

/// An order that names no payload and a robot to put down what is aboard has its payload where
/// its drop is too, once a person says that it was taken there.
#[test]
fn a_payload_settled_as_delivered_is_at_the_drop_of_whatever_order_had_it() {
    let mut run = running(&[(Pick, "P-SRC")]);
    picks_and_reads(&mut run, NAMED);
    for _ in 0..3 {
        run.tick();
    }
    assert!(run.core.remembers_payload(run.robot), "the pick is over");
    let steps = vec![(Drop, "P-DST")];
    run.host = pinned_steps_order(&mut run.core, "MES-DROP", "R-1", steps);
    run.until("drop", 1);
    stops(&mut run);
    let held = run.core.held().keys().next();
    let mission = held.expect("the drop is held").as_uuid();
    let settled = run.core.settle_held(mission, &Settlement::Delivered);
    settled.expect("it is held");
    let last = told(&run).pop();
    assert_eq!(last.as_deref(), Some("settled C-1 port:P-DST"));
}

/// People put the payload of a drop that stopped back on the robot, and one of them says that it
/// is at the equipment while the robot, in the dock still, reads it aboard. The order does not
/// end by that and there is no use of the payload; once the robot reads empty there is one.
#[test]
fn a_payload_read_aboard_is_not_used_by_a_persons_word() {
    let mut run = run();
    picks_and_reads(&mut run, NAMED);
    run.until("drop", 1);
    stops(&mut run);
    let mission = run.mission();
    for (load, taken) in [(true, false), (false, true)] {
        let mut input = run.input();
        input.reported_load = Some(load);
        super::super::tests::tick(&mut run.core, &[input.clone()]);
        let said = PayloadFound::AtEquipment;
        let resumed = run.core.resume_from(mission, Some(said), &[input.clone()]);
        assert_eq!(resumed.is_ok(), taken, "{resumed:?}");
        super::super::tests::tick(&mut run.core, &[input]);
        assert_eq!(run.core.held().is_empty(), taken);
        assert_eq!(uses(&run), usize::from(taken), "{:?}", told(&run));
        assert_eq!(told(&run).len(), 1 + usize::from(taken));
    }
    assert_eq!(run.runs_to_its_end().state, HostOrderState::Completed);
}

// ── A step that never went out ──────────────────────────────────────────

/// The robot stands at the port `id` of `node` with no radio for it, long enough for the work
/// to be held.
fn held_for_want_of_a_radio(run: &mut Run, id: &str, node: &str) {
    let mut asks = equipment_port(ProtocolExecutor::Robot);
    (asks.id, asks.node_id) = (id.to_owned(), node.to_owned());
    let others = [("P-SRC", "M"), ("P-DST", "B")];
    let others = others.iter().filter(|(other, _)| *other != id);
    let mut ports: Vec<_> = others.map(|(id, node)| port(id, node)).collect();
    ports.push(asks);
    let world = WorldContext::with_ports(floor(true), Vec::new(), &ports);
    let world = world.with_protocols(vec![pinned("p-1")]);
    run.core.install_world(world);
    for _ in 0..62 {
        let on = 1_000 - run.core.tick_interval_ms();
        run.core.clock.advance(on).expect("it runs");
        run.tick();
    }
    let rows = run.core.held_missions();
    assert!(rows[0].blocked_by.is_some(), "{rows:?}");
}

/// Put down by hand, the payload is at the port as one a robot put down there.
#[test]
fn a_drop_that_never_went_out_is_one_at_its_port() {
    let mut run = run();
    picks_and_reads(&mut run, NAMED);
    run.does_it();
    held_for_want_of_a_radio(&mut run, "P-DST", "B");
    found(&mut run, PayloadFound::AtEquipment);
    assert_eq!(run.runs_to_its_end().state, HostOrderState::Completed);
    assert_eq!(told(&run)[1..], ["put_down C-1 port:P-DST +"]);
}

/// Put on the robot by hand, nobody has read which payload it is: the work waits for a person
/// to say, as after a reading that failed. One of a type nobody reads goes on.
#[test]
fn a_pick_that_never_went_out_leaves_its_payload_unread() {
    for is_read in [true, false] {
        let mut run = run();
        if !is_read {
            declare(&mut run.core, None, None);
        }
        run.until("navigate", 1);
        run.does_it();
        held_for_want_of_a_radio(&mut run, "P-SRC", "M");
        found(&mut run, PayloadFound::OnRobot);
        if !is_read {
            assert_eq!(run.runs_to_its_end().state, HostOrderState::Completed);
            assert_eq!(told(&run), [""; 0]);
            continue;
        }
        run.stands_held_at_the_wait_node();
        assert_eq!(run.core.held_missions()[0].cause, "payload_unread");
        assert_eq!(told(&run), [""; 0]);
        let mission = run.mission();
        let entered = run.core.confirm_payload_id(mission, "C-1", None);
        assert!(entered.expect("taken").went_on);
        assert_eq!(run.runs_to_its_end().state, HostOrderState::Completed);
        assert_eq!(
            told(&run),
            ["loaded C-1 robot", "put_down C-1 port:P-DST +"]
        );
    }
}

/// Found at the equipment after all, that pick is to be done over, and does not go out again
/// either: put on the robot by hand once more, its payload is as little known.
#[test]
fn a_pick_done_over_that_never_went_out_leaves_its_payload_unread() {
    let mut run = run();
    run.until("pick", 1);
    stops(&mut run);
    let mission = run.mission();
    run.reads = None;
    found(&mut run, PayloadFound::OnRobot);
    run.tick();
    let (drive, _) = run.on.take().expect("the drive");
    run.fails(drive, "blocked", None);
    run.tick();
    found(&mut run, PayloadFound::AtEquipment);
    held_for_want_of_a_radio(&mut run, "P-SRC", "M");
    found(&mut run, PayloadFound::OnRobot);
    run.stands_held_at_the_wait_node();
    assert_eq!(run.core.held_missions()[0].cause, "payload_unread");
    let entered = run.core.confirm_payload_id(mission, "C-1", None);
    assert!(entered.expect("taken").went_on);
    assert_eq!(run.runs_to_its_end().state, HostOrderState::Completed);
    assert_eq!(uses(&run), 1);
}

/// Read before a person found it at the equipment after all, and settled before the new pick of
/// it goes out: the payload is the one that was read.
#[test]
fn a_payload_to_be_picked_again_is_settled_as_the_one_that_was_read() {
    let mut run = run();
    run.until("pick", 1);
    let pick = run.on.as_ref().expect("on the pick").0;
    run.reads = Some(reading(pick, NAMED));
    stops(&mut run);
    found(&mut run, PayloadFound::OnRobot);
    run.tick();
    let (drive, _) = run.on.take().expect("the drive");
    run.fails(drive, "blocked", None);
    run.tick();
    found(&mut run, PayloadFound::AtEquipment);
    held_for_want_of_a_radio(&mut run, "P-SRC", "M");
    let mission = run.mission();
    let settled = run.core.settle_held(mission, &Settlement::ReturnedToOrigin);
    settled.expect("it is held");
    assert_eq!(told(&run), ["settled C-1 port:P-SRC"]);
}

// ── Sent on by a person ─────────────────────────────────────────────────

/// Work that ends with its payload aboard is sent elsewhere, and ends there: the robot still
/// has that payload, and the order that puts it down is its use. Read empty with no work of
/// its own, the robot has it no more.
#[test]
fn a_payload_sent_on_and_left_aboard_is_known_at_its_drop() {
    for (load, line) in [
        (None, Some("put_down C-1 port:P-DST +")),
        (Some(true), Some("put_down C-1 port:P-DST +")),
        (Some(false), None),
    ] {
        let mut run = running(&[(Pick, "P-SRC"), (Move, "A")]);
        picks_and_reads(&mut run, NAMED);
        let (drive, _) = run.on.take().expect("on its way");
        run.fails(drive, "blocked", None);
        run.tick();
        redirects(&mut run, "W").expect("sent on");
        run.runs_to_its_end();
        assert_eq!(told(&run), ["loaded C-1 robot"], "it is still there");
        for _ in 0..2 {
            let mut input = run.input();
            input.reported_load = load;
            super::super::tests::tick(&mut run.core, &[input]);
        }
        let mut drop = HostOrder::new("MES-DROP", "P-SRC", "P-DST", "pallet")
            .with_steps(vec![HostOrderStep::new(Drop, "P-DST")]);
        drop.robot = Some("R-1".to_owned());
        run.host.submit(drop);
        for _ in 0..12 {
            run.tick();
            if run.on.is_some() {
                run.does_it();
            }
        }
        let dropped = run.host.status_of("MES-DROP").expect("a report");
        assert_eq!(dropped.state, HostOrderState::Completed);
        let told = told(&run);
        assert_eq!(told.get(1).map(String::as_str), line, "{load:?}");
        assert!(!run.core.aboard_ids.contains_key(&run.robot));
    }
}

#[test]
fn ids_of_lines_are_told_apart_by_what_they_say() {
    use crate::payload_moves::MoveKind::{Loaded, Missing, PutDown, Settled};
    let step = Uuid::new_v4();
    let mut ids: Vec<Uuid> = [Loaded, PutDown, Settled, Missing]
        .into_iter()
        .map(|kind| kind.line_of(step))
        .collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 4);
    assert_eq!(Loaded.line_of(step), Loaded.line_of(step));
}
