//! What is said or done of the robot as a whole, with no word of a slot, beside what the fleet
//! remembers of its slots.

use probe_host_interface::{HostOrder, HostOrderStep, HostSystem, OrderIntent};

use super::super::{InHand, LeftIn};
use super::*;

/// What the screen is told of the robot as a whole.
fn shown(site: &Site) -> Option<PayloadJudgement> {
    let decks = site.core.decks_shown();
    site.core.payloads_shown(&decks).get(&site.robot).copied()
}

/// A slot of `robot` as the ledger holds it, said by a person where it is empty.
fn row(robot: Uuid, slot: Option<&str>, aboard: bool) -> SlotPayloadRow {
    SlotPayloadRow {
        robot_id: robot,
        slot: slot.map(str::to_owned),
        aboard,
        said: !aboard,
        payload_type: None,
        payload_id: aboard.then(|| "OLD".to_owned()),
    }
}

/// What a ledger holds of `robot`, whose slots it has as `rows`, the identifier of a payload
/// left on it included.
fn older_news(robot: Uuid, rows: &[SlotPayloadRow]) -> FleetPersistSnapshot {
    let mut old = Site::of(robot);
    old.core.aboard_ids.insert(robot, "OLD".to_owned());
    FleetPersistSnapshot {
        slots: rows.to_vec(),
        ..through_the_ledger(&old.core, &[])
    }
}

/// `site` restarted on `rows` and what it has written after them.
fn restarted(site: &mut Site, mut rows: Vec<SlotPayloadRow>) -> Site {
    for newer in Site::kept(&site.core.take_payload_marks()) {
        rows.retain(|row| row.slot != newer.slot);
        rows.push(newer);
    }
    let laden = rows.iter().any(|row| row.aboard).then_some(site.robot);
    let mut again = Site::of(site.robot);
    again.core.restore(FleetPersistSnapshot {
        laden: laden.into_iter().collect(),
        slots: rows,
        ..FleetPersistSnapshot::default()
    });
    again.tick();
    again
}

/// A site whose robot a person has said to be empty, and the rows of its slots by that.
fn said_empty() -> (Site, Vec<SlotPayloadRow>) {
    let mut site = Site::new();
    site.tick();
    site.core.settle_payload(site.robot, false).expect("idle");
    assert_eq!(site.judged(), [Absent, Absent]);
    let rows = ["A1", "A2"].map(|slot| row(site.robot, Some(slot), false));
    (site, rows.to_vec())
}

/// Has the robot do an order of `steps` told no slot, its software put back for as long.
fn runs_untold(site: &mut Site, name: &str, steps: Vec<(HostStepKind, &str)>) {
    site.rolled_back = true;
    site.runs(name, steps, "", None);
    site.rolled_back = false;
    site.tick();
}

/// Has the robot do an order that only puts down a payload, `id` where it names one, through
/// its slot A1.
fn drops_through_a1(site: &mut Site, id: Option<&str>) {
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    site.core.set_host(Box::new(host.clone()));
    let intent = OrderIntent::Move {
        destination: "B".to_owned(),
        robot: Some("R-1".to_owned()),
    };
    let order = HostOrder::from_intent("OFF", intent);
    let mut order = order.with_payload_id(id.map(str::to_owned));
    order.steps = vec![HostOrderStep::new(Drop, "B")];
    host.submit(order);
    site.does("A1", None);
}

/// A pick and a drop done with no slot told leave no slot known to be empty by what was said
/// before them, here and after a restart.
#[test]
fn a_handover_told_no_slot_leaves_no_slot_known_to_be_empty() {
    let (mut site, rows) = said_empty();
    runs_untold(&mut site, "BOTH", vec![(Pick, "M"), (Drop, "B")]);
    assert_eq!(site.judged(), [Unknown, Unknown]);
    assert!(!site.core.is_known_empty(site.robot));
    assert!(!site.core.remembers_payload(site.robot));
    let again = restarted(&mut site, rows);
    assert_eq!(again.judged(), [Unknown, Unknown], "after a restart");
}

/// A drop told no slot is of the one payload the fleet remembers aboard, in whichever slot.
/// With one in each, nobody can say which came off, and neither is forgotten.
#[test]
fn a_drop_told_no_slot_takes_off_the_one_payload_there_is() {
    for (slots, left) in [
        (&["A1"][..], [Unknown, Unknown]),
        (&["A1", "A2"], [Present, Present]),
    ] {
        let mut site = Site::new();
        for slot in slots {
            site.runs(slot, vec![(Pick, "M")], slot, None);
        }
        runs_untold(&mut site, "OFF", vec![(Drop, "B")]);
        assert_eq!(site.judged(), left, "{slots:?}");
        assert_eq!(site.core.remembers_payload(site.robot), slots.len() > 1);
        let again = restarted(&mut site, Vec::new());
        assert_eq!(again.judged(), left, "{slots:?}");
    }
}

/// A payload aboard in no slot anyone could name is off after a drop through A1 where that was
/// shown to be it: the other slot reads empty, or the order names the payload. It is
/// remembered otherwise.
#[test]
fn a_payload_in_no_known_slot_is_forgotten_only_once_it_is_shown_to_be_off() {
    for (two, id, off) in [
        (None, None, false),
        (Some(false), None, true),
        (None, Some("C-1"), true),
        (Some(false), Some("C-2"), false),
    ] {
        let mut site = Site::new();
        site.reads = vec![("A1", None), ("A2", two)];
        site.tick();
        site.core.settle_payload(site.robot, true).expect("idle");
        site.core.aboard_ids.insert(site.robot, "C-1".to_owned());
        drops_through_a1(&mut site, id);
        let remembered = site.core.remembers_payload(site.robot);
        assert_eq!(remembered, !off, "{two:?} {id:?}");
        let unnamed = row(site.robot, None, true);
        let again = restarted(&mut site, vec![unnamed]);
        let remembered = again.core.remembers_payload(site.robot);
        assert_eq!(remembered, !off, "{two:?} {id:?}, after a restart");
    }
}

/// What a person says is aboard, and nobody knows where, ends the word before it that every
/// slot was empty: a drop after it does not bring that back, nor does a restart.
#[test]
fn a_payload_said_to_be_aboard_ends_the_word_that_the_slots_are_empty() {
    let (mut site, mut rows) = said_empty();
    site.core.settle_payload(site.robot, true).expect("idle");
    site.core.aboard_ids.insert(site.robot, "C-1".to_owned());
    rows.push(row(site.robot, None, true));
    drops_through_a1(&mut site, Some("C-1"));
    assert!(!site.core.remembers_payload(site.robot));
    assert_eq!(site.judged(), [Unknown, Unknown]);
    let again = restarted(&mut site, rows);
    assert_eq!(again.judged(), [Unknown, Unknown], "after a restart");
}

/// A payload aboard in no known slot that was put down since, before the fleet knew of it, is
/// not brought back by a ledger reached late, nor by the restart after that.
#[test]
fn a_late_restore_leaves_a_payload_put_down_since() {
    for in_a_row in [true, false] {
        let mut site = Site::new();
        site.tick();
        site.runs("OFF", vec![(Drop, "B")], "", None);
        let unnamed = in_a_row.then(|| row(site.robot, None, true));
        let rows: Vec<_> = unnamed.into_iter().collect();
        site.core.restore(FleetPersistSnapshot {
            laden: vec![site.robot],
            slots: rows.clone(),
            ..FleetPersistSnapshot::default()
        });
        assert!(!site.core.remembers_payload(site.robot), "{in_a_row}");
        let again = restarted(&mut site, rows);
        assert!(!again.core.remembers_payload(site.robot), "{in_a_row}");
    }
}

/// A ledger reached late holds older news than what a person said of the robot since: neither
/// a payload in no known slot, nor one in a slot, nor which it was comes back, whether the
/// robot had said by then that it works by slots or not.
#[test]
fn a_late_restore_leaves_a_robot_a_person_said_to_be_empty() {
    let mut brought_back = Vec::new();
    for announced in [true, false] {
        for held in [None, Some(None), Some(Some("A1")), Some(Some("GONE"))] {
            let mut site = Site::new();
            if announced {
                site.tick();
            }
            site.core.settle_payload(site.robot, false).expect("idle");
            let rows: Vec<_> = held
                .map(|slot| row(site.robot, slot, true))
                .into_iter()
                .collect();
            let mut older = older_news(site.robot, &rows);
            older.laden = vec![site.robot];
            site.core.restore(older);
            site.tick();
            let id = site.core.id_aboard(site.robot, None);
            if site.core.remembers_payload(site.robot) || id.is_some() {
                brought_back.push((announced, held));
            }
        }
    }
    assert!(brought_back.is_empty(), "{brought_back:?}");
}

/// Nor does it bring back that a slot was empty, or which payload was aboard, once something
/// was done since with no slot told, and the next restart does not either. A payload it holds
/// in a slot stays.
#[test]
fn a_late_restore_leaves_what_was_done_with_no_slot_told_since() {
    let mut site = Site::new();
    let robot = site.robot;
    runs_untold(&mut site, "BOTH", vec![(Pick, "M"), (Drop, "B")]);
    site.core.take_payload_marks();
    let rows = vec![row(robot, Some("A1"), false), row(robot, Some("A2"), true)];
    site.core.restore(older_news(robot, &rows));
    site.tick();
    assert_eq!(site.judged(), [Unknown, Present]);
    assert_eq!(site.core.id_aboard(robot, None), None);
    let again = restarted(&mut site, rows);
    assert_eq!(again.judged(), [Unknown, Present], "after a restart");
}

/// The older word that the whole robot is empty does not come back for the day it no longer
/// works by slots either, once one of its slots was worked.
#[test]
fn a_late_restore_leaves_a_robot_whose_slot_was_worked_since_not_known_to_be_empty() {
    let mut site = Site::new();
    let steps = vec![(Pick, "M"), (Drop, "B")];
    site.runs("BOTH", steps, "A1", None);
    let rows = ["A1", "A2"].map(|slot| row(site.robot, Some(slot), false));
    site.core.restore(FleetPersistSnapshot {
        confirmed_empty: vec![site.robot],
        slots: rows.to_vec(),
        ..FleetPersistSnapshot::default()
    });
    site.tick();
    assert_eq!(site.judged(), [Unknown, Absent]);
    site.rolled_back = true;
    site.tick();
    assert!(!site.core.is_known_empty(site.robot));
}

/// A payload a person settles before its drop went out is taken out of the slot the fleet
/// remembers it in, by its identifier; with one in each slot, neither is.
#[test]
fn a_hold_settled_before_its_drop_went_out_empties_the_slot_of_its_payload() {
    for (slots, left) in [
        (&["A1"][..], [Unknown, Absent]),
        (&["A1", "A2"], [Present, Present]),
    ] {
        let mut site = Site::new();
        holds_when_withdrawn(&mut site.core);
        for slot in slots {
            site.runs(slot, vec![(Pick, "M")], slot, None);
            let kept = site.core.slots_left.get_mut(&site.robot).expect("kept");
            kept.get_mut(*slot).expect("the slot").payload_id = Some(format!("C-{slot}"));
        }
        let one = slots.len() == 1;
        site.reads = vec![("A2", Some(!one))];
        let (sent, host) = site.runs("OFF", vec![(Drop, "B")], "", Some("navigate"));
        let drive = sent.last().expect("the drive").task_uuid;
        site.core.confirm_dispatch(drive, site.robot);
        host.cancel("OFF");
        site.tick();
        let mission = *site.core.held().keys().next().expect("held");
        let in_hand = site.core.payload_in_hand(mission, site.robot);
        assert_eq!(in_hand, one.then(|| "C-A1".to_owned()), "{slots:?}");
        site.core.take_payload_marks();
        site.core
            .settle_held(mission.as_uuid(), &Settlement::Delivered)
            .expect("settled");
        site.tick();
        assert_eq!(site.judged(), left, "{slots:?}");
        assert_eq!(site.core.remembers_payload(site.robot), !one);
        let marks = site.core.take_payload_marks();
        let told: Vec<_> = marks.iter().map(|m| (m.aboard, m.slots.clone())).collect();
        let emptied = (false, vec![mark("A1", false)]);
        let emptied: Vec<_> = one.then_some(emptied).into_iter().collect();
        assert_eq!(told, emptied, "{slots:?}");
    }
}

/// The screen is told of the robot what its slots say: empty only with every slot known to
/// be. What may take work goes by what the fleet knows to be aboard, so that a robot of slots
/// without sensors is not kept from all of it.
#[test]
fn the_screen_is_told_of_a_robot_what_its_slots_say() {
    let mut site = Site::new();
    for (one, two, told) in [
        (Some(false), Some(false), Absent),
        (Some(false), None, Unknown),
        (None, None, Unknown),
    ] {
        site.reads = vec![("A1", one), ("A2", two)];
        site.tick();
        assert_eq!(shown(&site), Some(told), "{one:?} {two:?}");
        assert!(!site.core.carrying_robots().contains(&site.robot));
    }
    site.core.settle_payload(site.robot, true).expect("idle");
    assert_eq!(shown(&site), Some(Present), "in no slot anyone knows");
    site.core.settle_payload(site.robot, false).expect("idle");
    assert_eq!(shown(&site), Some(Absent));
    site.runs("ONE", vec![(Pick, "M")], "A1", None);
    assert_eq!(shown(&site), Some(Present));
}

/// A robot known to be empty has every slot known to be as it comes to its pick too, and is
/// sent to it with that load, as one of one slot is. Sent, the pick leaves its slot unknown.
#[test]
fn a_pick_goes_out_to_a_robot_known_to_be_empty_with_that_load() {
    let (mut site, _) = said_empty();
    let (sent, _) = site.runs("ONE", vec![(Pick, "M")], "A1", Some("pick"));
    let loads: Vec<_> = sent.iter().map(|d| d.spec.load.clone()).collect();
    assert_eq!(loads, [LoadAboard::Empty, LoadAboard::Empty]);
    assert_eq!(site.judged(), [Absent, Absent], "it is not out yet");
    let pick = sent.last().expect("the pick").task_uuid;
    site.core.confirm_dispatch(pick, site.robot);
    assert_eq!(site.judged(), [Unknown, Absent]);
}

/// A robot kept by slot that no longer works by them is known to be empty on what makes one of
/// one slot so: a person's word, which outlives a restart, and a drop the equipment confirmed.
#[test]
fn a_robot_that_no_longer_works_by_slots_is_known_to_be_empty_all_the_same() {
    let mut site = Site::new();
    let robot = site.robot;
    site.runs("ONE", vec![(Pick, "M")], "A1", None);
    site.rolled_back = true;
    site.tick();
    assert!(!site.core.is_known_empty(robot));
    site.core.settle_payload(robot, false).expect("idle");
    let said = site.core.is_known_empty(robot);

    let mut again = Site::of(robot);
    again.rolled_back = true;
    again.core.restore(FleetPersistSnapshot {
        confirmed_empty: vec![robot],
        slots: vec![row(robot, Some("A1"), false)],
        ..FleetPersistSnapshot::default()
    });
    again.tick();
    let read_back = again.core.is_known_empty(robot);

    let steps = || vec![(Pick, "M"), (Drop, "B")];
    site.runs("UNSURE", steps(), "", None);
    assert!(!site.core.is_known_empty(robot));
    site.signalled = true;
    site.runs("SURE", steps(), "", None);
    let confirmed = site.core.is_known_empty(robot);
    assert_eq!((said, read_back, confirmed), (true, true, true));
}

/// The same drop says nothing of the other slots while the robot names others than its model has,
/// or has not said yet what it works by: one of them may hold a payload nobody knows of.
#[test]
fn a_confirmed_drop_does_not_empty_a_robot_whose_slots_are_not_known() {
    for (names, announced) in [(vec!["A1", "A3"], true), (vec!["A1", "A2"], false)] {
        let mut site = Site::new();
        site.runs("ONE", vec![(Pick, "M")], "A1", None);
        site.core.settle_payload(site.robot, false).expect("idle");
        let left = site.core.slots_left.get_mut(&site.robot).expect("kept");
        for left in left.values_mut() {
            left.confirmed = false;
        }
        site.core.confirmed_empty.clear();
        site.names.clone_from(&names);
        let mut input = site.input();
        if !announced {
            input.handover.announce = None;
        }
        site.core.begin_tick(&[input]);
        let hand = InHand {
            told: None,
            moved: true,
            left: LeftIn::Unsure,
        };
        site.core.remember_off(site.robot, hand, None, true);
        assert!(!site.core.is_known_empty(site.robot), "{names:?}");
    }
}

/// A payload taken on with no slot told is written with its own identifier, or none, and not
/// with that of the one before it.
#[test]
fn a_payload_in_no_known_slot_is_written_without_the_id_before_it() {
    let mut site = Site::new();
    site.runs("ONE", vec![(Pick, "M"), (Drop, "B")], "A1", None);
    site.core.aboard_ids.insert(site.robot, "OLD".to_owned());
    site.core.take_payload_marks();
    runs_untold(&mut site, "NEXT", vec![(Pick, "M")]);
    assert_eq!(site.core.id_aboard(site.robot, None), None);
    let marks = site.core.take_payload_marks();
    let slots = marks.iter().flat_map(|mark| &mark.slots);
    let unnamed: Vec<_> = slots.filter(|mark| mark.slot.is_none()).collect();
    assert_eq!(unnamed.len(), 1, "{marks:?}");
    assert_eq!((unnamed[0].aboard, &unnamed[0].payload_id), (true, &None));
}

/// A robot off the roster has no deck, and what was left in its slots is there once it is on
/// it again.
#[test]
fn a_robot_put_back_on_the_roster_has_what_was_in_its_slots() {
    let (mut site, _) = said_empty();
    site.runs("ONE", vec![(Pick, "M")], "A1", None);
    assert_eq!(site.judged(), [Present, Absent]);
    site.core.set_payload_facts(PayloadFacts::default());
    site.core.begin_tick(&[]);
    site.core.finish_tick();
    assert!(site.core.deck_of(site.robot).is_empty());
    assert!(site.core.remembers_payload(site.robot));
    site.declare(deck(&["A1", "A2"], &[]));
    site.tick();
    assert_eq!(site.judged(), [Present, Absent]);
}

/// A drop through one slot says nothing of a payload remembered in another, or in none, where the
/// robot is not known to work by slots as it ends, as while it names others than its model has:
/// that payload stays, and is not the one that was put down.
#[test]
fn a_drop_through_a_slot_leaves_the_payload_in_another_while_the_deck_is_not_known() {
    for slot in [Some("A1"), None] {
        let mut site = Site::new();
        site.tick();
        let robot_id = site.robot;
        if let Some(slot) = slot {
            site.runs("ONE", vec![(Pick, "M")], slot, None);
            let id = "C-1".to_owned();
            site.core.keep_id_in_slot(robot_id, slot, id, None);
        } else {
            site.core.settle_payload(robot_id, true).expect("idle");
            site.core.aboard_ids.insert(robot_id, "C-1".to_owned());
        }
        let (sent, _host) = site.runs("OFF", vec![(Drop, "B")], "A2", Some("drop"));
        let task_id = sent.last().expect("the drop").task_uuid;
        site.core.confirm_dispatch(task_id, robot_id);
        let drop = site.core.find_task(task_id).expect("the drop");
        assert_eq!(drop.slot(), Some("A2"));
        site.names = vec!["A1"];
        site.pending = vec![
            RobotTaskEvent::TaskStarted { robot_id, task_id },
            RobotTaskEvent::TaskCompleted { robot_id, task_id },
        ];
        site.tick();
        assert!(site.core.deck_of(robot_id).is_empty());
        site.names = vec!["A1", "A2"];
        site.tick();
        let over = site.core.missions().iter();
        assert!(over.into_iter().all(|m| m.state().is_terminal()));
        assert!(site.core.remembers_payload(robot_id), "{slot:?}");
        let id = site.core.id_aboard(robot_id, slot);
        assert_eq!(id.map(String::as_str), Some("C-1"), "{slot:?}");
    }
}

/// A drop the equipment confirmed, done with no slot told, says of a robot of several that one
/// payload is off and not that there is no other: an older one a ledger reached late tells of is
/// aboard still, and the robot is not known to be empty once it no longer works by its slots.
#[test]
fn a_confirmed_drop_told_no_slot_does_not_empty_a_robot_of_several() {
    for restores in [true, false] {
        let mut site = Site::new();
        site.signalled = true;
        site.tick();
        site.runs("BOTH", vec![(Pick, "M"), (Drop, "B")], "", None);
        assert_eq!(site.judged(), [Unknown, Unknown]);
        if restores {
            site.core.restore(FleetPersistSnapshot {
                laden: vec![site.robot],
                slots: vec![row(site.robot, None, true)],
                ..FleetPersistSnapshot::default()
            });
            assert!(site.core.remembers_payload(site.robot), "the older one");
        } else {
            site.rolled_back = true;
            site.tick();
            assert!(!site.core.is_known_empty(site.robot));
        }
    }
}

/// An order that puts down what the robot has is a word that there is a payload, before anything
/// of it went out and while it is held, as it is for a robot of one slot: a sensor that reads none
/// then leaves it unknown. Not where every slot read empty all along, nor where the fleet knows
/// what the robot has.
#[test]
fn the_screen_is_told_of_the_payload_of_a_drop_that_has_not_gone_out() {
    let empty = || vec![("A1", Some(false)), ("A2", Some(false))];
    let waits = |site: &mut Site| {
        site.unfit = true;
        let steps = vec![(Drop, "B")];
        let host = pinned_steps_order(&mut site.core, "OFF", "R-1", steps);
        assert!(site.tick().is_empty());
        host
    };
    let mut site = Site::new();
    site.reads = empty();
    site.tick();
    let _host = waits(&mut site);
    assert_eq!(shown(&site), Some(Absent), "its sensors say so");

    let mut site = Site::new();
    site.runs("ONE", vec![(Pick, "M")], "A1", None);
    site.reads = vec![("A2", Some(false))];
    let _host = waits(&mut site);
    assert_eq!(site.judged(), [Present, Absent], "it is the one in A1");

    let (mut site, _) = said_empty();
    let _host = waits(&mut site);
    assert_eq!(shown(&site), Some(Present), "it waits");
    assert_eq!(site.judged(), [Unknown, Unknown]);
    let mission = site.core.missions()[0].id().as_uuid();
    let held = site.core.hold_by_person(mission, &[site.input()]);
    assert!(held.is_ok(), "{held:?}");
    let judged = |site: &Site| site.core.held().values().next().expect("held").judgement;
    assert_eq!((shown(&site), judged(&site)), (Some(Present), Present));
    site.reads = empty();
    site.tick();
    assert_eq!((shown(&site), judged(&site)), (Some(Unknown), Unknown));
}
