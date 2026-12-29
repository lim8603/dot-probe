//! A job template's order, or a move told its steps, has its payload put down at one place
//! as a transport has: the payload is sent elsewhere by a person, by the upstream or to the
//! site's put-away port, and everything told of it names the new place. Where its steps hand
//! over more than one payload, nobody can tell whose place is meant and it goes nowhere else.

use probe_host_interface::HostStepKind::{self, Drop, Pick};
use probe_host_interface::{
    HostOrder, HostOrderState, HostOrderStep, HostPayloadLocation, HostSystem, OrderIntent,
};

use super::super::refused_cancels::tests::{ORDER, Run};
use super::super::{
    DestinationRefusal, HoldError, OrderKey, PayloadPlace, Settlement, SitePolicy, TaskState,
};
use super::PAYLOAD_ID_MISMATCH_CODE;
use super::stop_tests::{NAMED, WRONG, picks_and_reads, reading, redirects, sends_to, standing};
use super::word_tests::{core, ends_wrong_at, on_the_pick, restarted};
use crate::host_queue::QueuedHost;
use crate::order::OrderSource;
use crate::payload_moves::{MoveKind, MovePlace};
use crate::site_policy::OnMismatch;

const PICK_AND_DROP: [(HostStepKind, &str); 2] = [(Pick, "P-SRC"), (Drop, "P-DST")];
const TWICE: [(HostStepKind, &str); 4] = [
    (Pick, "P-SRC"),
    (Drop, "P-DST"),
    (Pick, "P-SRC"),
    (Drop, "P-DST"),
];

fn running(steps: &[(HostStepKind, &str)]) -> Run {
    Run::by_template(core(), steps, NAMED)
}

/// It has read another payload than the order's and stands at the wait node with it.
fn waiting_with_a_wrong_one() -> Run {
    let mut run = running(&PICK_AND_DROP);
    picks_and_reads(&mut run, WRONG);
    run.stands_held_at_the_wait_node();
    run
}

fn puts_away() -> SitePolicy {
    SitePolicy {
        on_mismatch: OnMismatch::PutAway,
        put_away_at: Some("P-NEW".to_owned()),
        ..SitePolicy::default()
    }
}

fn key() -> OrderKey {
    OrderKey::External {
        source: OrderSource::Mes,
        external_id: ORDER.to_owned(),
    }
}

/// The lines say that the payload read was put down at `P-NEW`, and nowhere before.
fn is_on_record_at_the_new_place(run: &mut Run) {
    let robot = MovePlace::Robot(run.robot);
    let input = run.input();
    let rows = run.core.order_ledger_rows(&[input]);
    let lines = rows[0].moves.iter();
    let lines: Vec<_> = lines
        .map(|l| (l.kind, l.payload_id.as_str(), l.place.clone(), l.counts))
        .collect();
    let port = |id: &str| MovePlace::Port(id.to_owned());
    let expected = [
        (MoveKind::Loaded, "C-2", robot, false),
        (MoveKind::Missing, "C-1", port("P-SRC"), false),
        (MoveKind::PutDown, "C-2", port("P-NEW"), true),
    ];
    assert_eq!(lines, expected);
}

/// The order goes to `to` by now, and says still what its template was asked for.
fn goes_by_its_record_to(run: &Run, to: &str) {
    let record = &run.core.orders()[0];
    let spec = record.order().spec();
    assert_eq!(spec.destination(), Some(to));
    assert_eq!(record.destination_changed_from(), Some("P-DST"));
    let asked = OrderIntent::JobTemplate {
        template_id: "JT-01".to_owned(),
        bindings: std::collections::BTreeMap::new(),
    };
    assert_eq!(spec.intent, asked);
}

fn alarm_says_it_goes_to(run: &Run, place: &str) {
    let params = standing(run, PAYLOAD_ID_MISMATCH_CODE).expect("it stands");
    assert_eq!(params.get("variant").map(String::as_str), Some("sent_on"));
    assert_eq!(params["goes_to"], place);
}

#[test]
fn a_person_sends_a_wrong_payload_of_a_template_on() {
    let mut run = waiting_with_a_wrong_one();
    assert!(run.core.held_missions()[0].can_redirect);
    let sent = redirects(&mut run, "P-NEW");
    assert_eq!(sent, Ok(run.robot));
    run.tick();
    alarm_says_it_goes_to(&run, "P-NEW");
    ends_wrong_at(&mut run, "P-NEW");
    is_on_record_at_the_new_place(&mut run);
}

#[test]
fn a_wrong_payload_of_a_template_is_put_away() {
    let mut run = running(&PICK_AND_DROP);
    run.core.set_site_policy(puts_away());
    picks_and_reads(&mut run, WRONG);
    let sent = run.core.redirect_of(run.robot);
    let sent = sent.expect("on its way to be put away");
    assert!(sent.put_away && sent.place == "P-NEW");
    ends_wrong_at(&mut run, "P-NEW");
    is_on_record_at_the_new_place(&mut run);
}

/// A fleet started again meanwhile from what it wrote goes on to the same place.
#[test]
fn the_upstream_sends_a_wrong_payload_of_a_template_on() {
    for restarts in [false, true] {
        let mut run = waiting_with_a_wrong_one();
        let went_on = sends_to(&mut run, "P-NEW");
        assert_eq!(went_on, Some(run.robot), "restarts: {restarts}");
        goes_by_its_record_to(&run, "P-NEW");
        if restarts {
            restarted(&mut run, SitePolicy::default());
            goes_by_its_record_to(&run, "P-NEW");
        }
        run.tick();
        alarm_says_it_goes_to(&run, "P-NEW");
        ends_wrong_at(&mut run, "P-NEW");
        is_on_record_at_the_new_place(&mut run);
    }
}

/// Where the steps hand over more than one payload, no word sends one elsewhere: not the
/// first, and not the last with the others put down already. The row offers no such way.
#[test]
fn a_template_of_several_payloads_goes_nowhere_else() {
    for nth in [1, 2] {
        let mut run = running(&TWICE);
        run.core.set_site_policy(puts_away());
        run.until("pick", nth);
        let pick = run.on.as_ref().expect("on the pick").0;
        run.reads = Some(reading(pick, WRONG));
        run.tick();
        let params = standing(&run, PAYLOAD_ID_MISMATCH_CODE).expect("it stands");
        assert_eq!(params.get("variant"), None, "{nth}: a person is called");
        run.does_it();
        run.tick();
        run.stands_held_at_the_wait_node();
        let row = run.core.held_missions().remove(0);
        assert_eq!(row.not_put_away.as_deref(), Some("not_one_drop"), "{nth}");
        assert!(!row.can_redirect, "{nth}");
        let sent = redirects(&mut run, "P-NEW");
        assert_eq!(sent, Err(HoldError::NotRedirectable), "{nth}");
        let inputs = [run.input()];
        let changed = run.core.change_destination(&key(), "P-NEW", None, &inputs);
        assert_eq!(changed, Err(DestinationRefusal::NotOneDrop), "{nth}");
        let mission = run.mission();
        let settled = run.core.settle_held(mission, &Settlement::Unknown);
        assert_eq!(settled, Ok(PayloadPlace::Unknown), "a person settles it");
    }
}

/// Stopped on the way a person sent it, the work goes to the order's own destination again,
/// and that is where a payload said to be delivered is.
#[test]
fn a_payload_of_a_template_stopped_where_it_was_sent_turns_back() {
    let mut run = waiting_with_a_wrong_one();
    redirects(&mut run, "P-NEW").expect("sent on");
    run.until("drop", 1);
    let mission = run.mission();
    run.core.cancel_mission(mission).expect("taken");
    let (drop, _) = run.on.take().expect("the drop");
    run.fails(drop, probe_fleet_interface::CANCELLED, None);
    let mut loaded = run.input();
    loaded.reported_load = Some(true);
    run.core.begin_tick(&[loaded]);
    run.core.finish_tick();
    let tasks = run.core.missions()[0].dag().tasks().iter();
    let left = tasks.filter(|t| t.state() != TaskState::Completed);
    let left: Vec<_> = left.map(|t| (t.task_type(), t.target())).collect();
    assert_eq!(left, [("navigate", Some("B")), ("drop", Some("P-DST"))]);
    let settled = run.core.settle_held(mission, &Settlement::Delivered);
    let target = Some("P-DST".to_owned());
    assert_eq!(settled, Ok(PayloadPlace::Destination { target }));
}

/// One to be left aboard has no place of its own to turn back to, whatever was put down
/// before it: stopped on the way a person sent it, it goes nowhere by itself.
#[test]
fn a_last_payload_with_no_drop_stopped_where_it_was_sent_goes_nowhere() {
    for run_by in [Run::by_template, Run::naming] {
        let mut run = run_by(core(), &TWICE[..3], NAMED);
        run.until("pick", 2);
        let pick = run.on.as_ref().expect("on the pick").0;
        run.reads = Some(reading(pick, WRONG));
        run.does_it();
        run.tick();
        run.stands_held_at_the_wait_node();
        redirects(&mut run, "P-NEW").expect("sent on");
        run.until("drop", 1);
        let mission = run.mission();
        run.core.cancel_mission(mission).expect("taken");
        let (drop, _) = run.on.take().expect("the drop");
        run.fails(drop, probe_fleet_interface::CANCELLED, None);
        let mut loaded = run.input();
        loaded.reported_load = Some(true);
        run.core.begin_tick(&[loaded]);
        run.core.finish_tick();
        let tasks = run.core.missions()[0].dag().tasks().iter();
        let left = tasks.filter(|t| t.state() != TaskState::Completed);
        let left: Vec<_> = left.map(|t| (t.task_type(), t.target())).collect();
        assert_eq!(left, [], "by its order it is put down nowhere");
    }
}

/// Told before the payload is aboard, or on the way with the right one, the order completes
/// at the new place. A move told its steps does too, and says where it goes in its own intent.
#[test]
fn the_upstream_changes_where_a_template_or_a_move_goes() {
    for by_template in [true, false] {
        for loaded in [false, true] {
            let mut run = if by_template {
                running(&PICK_AND_DROP)
            } else {
                let steps = PICK_AND_DROP.map(|(kind, at)| HostOrderStep::new(kind, at));
                let host = QueuedHost::new("mes", HostSystem::Mes);
                host.submit(HostOrder::moving(ORDER, "P-DST").with_steps(steps.to_vec()));
                Run::over(core(), host)
            };
            if loaded {
                run.until("navigate", 2);
            } else {
                on_the_pick(&mut run);
            }
            let inputs = [run.input()];
            let change = run.core.change_destination(&key(), "P-NEW", None, &inputs);
            let change = change.expect("taken");
            assert_eq!((&*change.from, &*change.to), ("P-DST", "P-NEW"));
            if by_template {
                goes_by_its_record_to(&run, "P-NEW");
            } else {
                let intent = &run.core.orders()[0].order().spec().intent;
                assert!(
                    matches!(intent, OrderIntent::Move { destination, .. } if destination == "P-NEW")
                );
            }
            let end = run.runs_to_its_end();
            assert_eq!(end.state, HostOrderState::Completed);
            let target = Some("P-NEW".to_owned());
            let there = HostPayloadLocation::Destination { target };
            assert_eq!(end.payload_location, Some(there));
        }
    }
}

/// Its last payload is one to be left aboard: a person has it put down all the same, at a
/// place that is judged as any drop's.
#[test]
fn a_last_payload_with_no_drop_is_put_down_only_where_the_robot_can() {
    for run_by in [Run::by_template, Run::naming] {
        let mut run = run_by(core(), &TWICE[..3], NAMED);
        run.until("pick", 2);
        let pick = run.on.as_ref().expect("on the pick").0;
        run.reads = Some(reading(pick, WRONG));
        run.does_it();
        run.tick();
        run.stands_held_at_the_wait_node();
        let sent = redirects(&mut run, "P-RF");
        assert_eq!(sent, Err(HoldError::CannotPutDownThere));
        redirects(&mut run, "P-NEW").expect("sent on");
        ends_wrong_at(&mut run, "P-NEW");
    }
}
