use std::collections::HashMap;

use probe_fleet_interface::equipment::EquipmentStep;
use probe_fleet_interface::handover::features::PAYLOAD_SLOTS;
use probe_fleet_interface::{LoadAboard, RobotTaskEvent, SlotLoad};
use probe_host_interface::HostStepKind::{self, Drop, Move, Pick};

use super::super::tests::{
    announcing, core_with_world, holds_when_withdrawn, loader, pinned_steps_order, standing,
    through_the_ledger, with_serial,
};
use super::super::{
    DECK_MISMATCH_CODE, DispatchIntent, FleetCore, FleetPersistSnapshot, PayloadJudgement,
    PayloadMark, RobotInput, Settlement, TaskSpec, Uuid,
};
use super::SlotMark;
use crate::deck::{DeclaredSlot, load_of_all};
use crate::host_queue::QueuedHost;
use crate::payload_fit::{Carrier, PayloadFacts};
use crate::persist::SlotPayloadRow;

use PayloadJudgement::{Absent, Present, Unknown};

/// A model's deck of `slots`, those of `off` switched off.
fn deck(slots: &[&str], off: &[&str]) -> Vec<DeclaredSlot> {
    let slot = |id: &&str| DeclaredSlot {
        id: (*id).to_owned(),
        enabled: !off.contains(id),
        body_offset: None,
        transfer_mrad: Vec::new(),
        accepts: Vec::new(),
    };
    slots.iter().map(slot).collect()
}

/// `spec` as it goes to a robot told to work `slot`.
fn told(spec: &TaskSpec, slot: &str) -> TaskSpec {
    let mut spec = spec.clone();
    spec.equipment = Some(EquipmentStep {
        equipment_id: String::new(),
        port: String::new(),
        contact_node: String::new(),
        level: None,
        contact_offset: None,
        dock_tolerance: None,
        direction: None,
        protocol: None,
        comm_id: None,
        retries: 0,
        slot: Some(slot.to_owned()),
        midway: false,
        already_docked: false,
    });
    spec
}

/// One robot, `R-1`, whose model has the slots A1 and A2, on the line world.
#[allow(
    clippy::struct_excessive_bools,
    reason = "each is a fact of its own about the robot"
)]
struct Site {
    core: FleetCore,
    robot: Uuid,
    /// The slots the robot names.
    names: Vec<&'static str>,
    reads: Vec<(&'static str, Option<bool>)>,
    /// What its load sensor for the whole robot reads.
    load: Option<bool>,
    silent: bool,
    /// It takes no work.
    unfit: bool,
    /// Its software is an older one, which does not say that it works by slots.
    rolled_back: bool,
    /// The equipment confirms each pick and drop.
    signalled: bool,
    pending: Vec<RobotTaskEvent>,
}

impl Site {
    fn new() -> Self {
        Self::of(Uuid::new_v4())
    }

    fn of(robot: Uuid) -> Self {
        let mut site = Self {
            core: core_with_world(),
            robot,
            names: vec!["A1", "A2"],
            reads: Vec::new(),
            load: None,
            silent: false,
            unfit: false,
            rolled_back: false,
            signalled: false,
            pending: Vec::new(),
        };
        site.declare(deck(&["A1", "A2"], &[]));
        site
    }

    fn declare(&mut self, slots: Vec<DeclaredSlot>) {
        let carrier = Carrier {
            slots,
            ..Carrier::default()
        };
        self.core.set_payload_facts(PayloadFacts {
            declared: None,
            carriers: HashMap::from([(self.robot, carrier)]),
        });
    }

    fn input(&self) -> RobotInput {
        let mut input = announcing(with_serial(loader(self.robot, 0.0), "R-1"), "b1");
        input.handover.report.boot_id = Some("b1".into());
        input.handover.report.handover_boot_id = Some("b1".into());
        let announce = input.handover.announce.as_mut().expect("announced");
        announce.software_features = vec![PAYLOAD_SLOTS.to_owned()];
        announce.slots = self.names.iter().map(|name| (*name).to_owned()).collect();
        if self.rolled_back {
            announce.software_features.clear();
            announce.slots.clear();
        }
        let reads = self.reads.iter();
        input.reported_slot_loads = reads.map(|(s, load)| SlotLoad::new(*s, *load)).collect();
        let announce = input.handover.announce.as_ref();
        input.reported_load = load_of_all(announce, self.load, &input.reported_slot_loads);
        input.silent = self.silent;
        input.available &= !self.unfit;
        input
    }

    fn tick(&mut self) -> Vec<DispatchIntent> {
        let mut input = self.input();
        input.task_events = std::mem::take(&mut self.pending);
        let sent = self.core.begin_tick(&[input]).dispatches;
        self.core.finish_tick();
        sent
    }

    /// Takes an order of `steps` for the robot and has it do them as [`does`](Self::does).
    fn runs(
        &mut self,
        name: &str,
        steps: Vec<(HostStepKind, &str)>,
        slot: &str,
        until: Option<&str>,
    ) -> (Vec<DispatchIntent>, QueuedHost) {
        let host = pinned_steps_order(&mut self.core, name, "R-1", steps);
        (self.does(slot, until), host)
    }

    /// Has the robot do its order through `slot`, or told none where that is empty, up to the
    /// step of `until`, which it is sent and does not answer. Returns all it was sent.
    fn does(&mut self, slot: &str, until: Option<&str>) -> Vec<DispatchIntent> {
        let mut all = Vec::new();
        for _ in 0..20 {
            let sent = self.tick();
            let reported = sent.is_empty();
            for intent in sent {
                if !slot.is_empty() {
                    let spec = told(&intent.spec, slot);
                    self.core.note_sent_out(self.robot, &spec);
                }
                let is_last = Some(intent.spec.task_type.as_str()) == until;
                let (robot_id, task_id) = (self.robot, intent.task_uuid);
                all.push(intent);
                if is_last {
                    return all;
                }
                self.core.confirm_dispatch(task_id, robot_id);
                if let Some(task) = self.core.find_task_mut(task_id) {
                    task.note_signalled(self.signalled);
                }
                self.pending = vec![
                    RobotTaskEvent::TaskStarted { robot_id, task_id },
                    RobotTaskEvent::TaskCompleted { robot_id, task_id },
                ];
            }
            if reported && all.iter().any(|d| d.spec.task_type != "navigate") {
                break;
            }
        }
        assert!(until.is_none(), "{until:?} was not sent: {all:?}");
        all
    }

    fn judged(&self) -> [PayloadJudgement; 2] {
        let deck = self.core.deck_of(self.robot);
        assert_eq!(deck.len(), 2, "{deck:?}");
        [deck[0].judgement, deck[1].judgement]
    }

    /// What the ledger holds of the slots once `marks` are written, the last of each.
    fn kept(marks: &[PayloadMark]) -> Vec<SlotPayloadRow> {
        let mut rows: Vec<SlotPayloadRow> = Vec::new();
        for (robot_id, slot) in marks
            .iter()
            .flat_map(|m| m.slots.iter().map(|s| (m.robot, s)))
        {
            rows.retain(|row| (row.robot_id, &row.slot) != (robot_id, &slot.slot));
            rows.push(SlotPayloadRow {
                robot_id,
                slot: slot.slot.clone(),
                aboard: slot.aboard,
                said: false,
                payload_type: slot.payload_type.clone(),
                payload_id: slot.payload_id.clone(),
            });
        }
        rows
    }
}

fn mark(slot: &str, aboard: bool) -> SlotMark {
    SlotMark {
        slot: Some(slot.to_owned()),
        aboard,
        ..SlotMark::default()
    }
}

/// A slot emptied says nothing of the one beside it: the robot is laden while either is, and
/// so is its row in the ledger, and a restart brings back which is.
#[test]
fn a_slot_emptied_leaves_the_payload_in_the_other() {
    let mut site = Site::new();
    site.runs("ONE", vec![(Pick, "M")], "A1", None);
    site.runs("TWO", vec![(Pick, "M")], "A2", None);
    assert_eq!(site.judged(), [Present, Present]);
    site.runs("OFF", vec![(Drop, "B")], "A2", None);
    assert_eq!(
        site.judged(),
        [Present, Unknown],
        "no sensor says it is empty"
    );
    assert!(site.core.remembers_payload(site.robot));

    let marks = site.core.take_payload_marks();
    let told: Vec<_> = marks.iter().map(|m| (m.aboard, m.slots.clone())).collect();
    assert_eq!(
        told,
        [
            (true, vec![mark("A1", true)]),
            (true, vec![mark("A2", true)]),
            (true, vec![mark("A2", false)]),
        ]
    );
    assert!(marks.iter().all(|mark| mark.order.is_some()));

    let mut again = Site::of(site.robot);
    again.core.restore(FleetPersistSnapshot {
        laden: vec![site.robot],
        slots: Site::kept(&marks),
        ..FleetPersistSnapshot::default()
    });
    assert!(
        again.core.remembers_payload(site.robot),
        "before it says who it is"
    );
    again.tick();
    assert_eq!(again.judged(), [Present, Unknown]);
    again.runs("LAST", vec![(Drop, "B")], "A1", None);
    assert!(!again.core.remembers_payload(site.robot));
}

/// Nothing remembered in a slot is not a slot known to be empty. Its own sensor says that; a
/// slot without one stays unknown, and with it the robot. A sensor that reads what the fleet
/// knows nothing of leaves its slot unknown, and one that reads nothing where the fleet
/// remembers a payload does not make it forget. See ADR-099.
#[test]
fn a_slot_is_empty_where_its_own_sensor_says_so() {
    for (one, two, judged) in [
        (None, None, [Unknown, Unknown]),
        (Some(false), None, [Absent, Unknown]),
        (Some(false), Some(false), [Absent, Absent]),
        (Some(true), Some(false), [Unknown, Absent]),
    ] {
        let mut site = Site::new();
        site.reads = vec![("A1", one), ("A2", two)];
        site.tick();
        assert_eq!(site.judged(), judged, "{one:?}, {two:?}");
        assert_eq!(
            site.core.is_known_empty(site.robot),
            judged == [Absent, Absent]
        );
    }
    let mut site = Site::new();
    site.runs("ONE", vec![(Pick, "M")], "A1", None);
    site.reads = vec![("A1", Some(false)), ("A2", Some(false))];
    site.tick();
    assert_eq!(site.judged(), [Present, Absent]);
    site.silent = true;
    site.tick();
    assert_eq!(
        site.judged(),
        [Present, Unknown],
        "its last word is not now's"
    );
}

/// A drive starts empty only with every slot known to be.
#[test]
fn a_robot_is_sent_out_empty_only_with_every_slot_empty() {
    let but_two = LoadAboard::of_slots(Vec::new(), vec!["A2".to_owned()]);
    for (two, load) in [(None, but_two), (Some(false), LoadAboard::Empty)] {
        let mut site = Site::new();
        site.reads = vec![("A1", Some(false)), ("A2", two)];
        let (sent, _) = site.runs("GO", vec![(Move, "B")], "A1", Some("navigate"));
        assert_eq!(sent[0].spec.load, load, "{two:?}");
    }
}

/// A slot switched off while it holds a payload holds it still, and so with what its sensor
/// reads: which slots are on is asked where one is chosen.
#[test]
fn a_slot_switched_off_and_on_keeps_what_it_holds() {
    let mut site = Site::new();
    site.reads = vec![("A1", Some(false)), ("A2", Some(false))];
    site.runs("ONE", vec![(Pick, "M")], "A1", None);
    site.reads[0].1 = Some(true);
    let mut told = Vec::new();
    for off in [&[][..], &["A1"], &["A1", "A2"], &[]] {
        site.declare(deck(&["A1", "A2"], off));
        site.tick();
        told.push(site.core.deck_of(site.robot));
        assert!(site.core.remembers_payload(site.robot), "{off:?}");
    }
    assert_eq!(told[0][0].judgement, Present);
    assert_eq!(told[0][0].reads, Some(true));
    assert!(told.iter().all(|deck| *deck == told[0]), "{told:#?}");
    assert_eq!(site.core.take_payload_marks().len(), 1, "the pick's alone");
}

/// A robot that names other slots than its model has is told none and has nothing kept by
/// slot, and an alarm names the slots. So is one that does not say it works by slots, without
/// the alarm.
#[test]
fn a_robot_whose_slots_are_not_its_models_is_one_of_one_slot() {
    for (names, robot_only, model_only) in [
        (vec!["A1", "A3"], "A3", "A2"),
        (vec!["A1"], "-", "A2"),
        (vec![], "-", "A1, A2"),
    ] {
        let mut site = Site::new();
        site.names.clone_from(&names);
        let (sent, _) = site.runs("ONE", vec![(Pick, "M")], "A1", None);
        let pick = sent.last().expect("the pick").task_uuid;
        let pick = site.core.find_task(pick).expect("the pick");
        assert_eq!(pick.slot(), None, "{names:?}");
        assert!(site.core.deck_of(site.robot).is_empty());
        assert!(site.core.remembers_payload(site.robot));
        let marks = site.core.take_payload_marks();
        assert!(marks.iter().all(|mark| mark.slots.is_empty()), "{marks:?}");
        let alarm = standing(&site.core, DECK_MISMATCH_CODE, site.robot);
        let alarm = alarm.expect("the slots do not fit");
        assert_eq!(alarm.params["robot_only"], robot_only, "{names:?}");
        assert_eq!(alarm.params["model_only"], model_only, "{names:?}");

        site.names = vec!["A2", "A1"];
        site.tick();
        assert!(standing(&site.core, DECK_MISMATCH_CODE, site.robot).is_none());
        assert_eq!(site.core.deck_of(site.robot).len(), 2);
    }

    let mut site = Site::new();
    let mut input = site.input();
    let announce = input.handover.announce.as_mut().expect("announced");
    announce.software_features.clear();
    site.core.begin_tick(&[input]);
    assert!(standing(&site.core, DECK_MISMATCH_CODE, site.robot).is_none());
    assert!(site.core.deck_of(site.robot).is_empty());
}

/// A robot with one slot that has a name works by slots all the same: it is told that name
/// with every transfer.
#[test]
fn one_slot_with_a_name_is_worked_by_its_name() {
    let mut site = Site::new();
    site.names = vec!["A1"];
    site.declare(deck(&["A1"], &[]));
    site.runs("ONE", vec![(Pick, "M")], "A1", None);
    let deck = site.core.deck_of(site.robot);
    assert_eq!(deck.len(), 1);
    assert_eq!(deck[0].judgement, Present);
}

/// The slot a pick was sent through goes to the ledger with its order, before the robot has
/// answered: read back unanswered, the slot is not known, though a person had said that it
/// was empty. The other is as it was.
#[test]
fn the_slot_of_a_pick_nobody_answered_for_is_not_known_after_a_restart() {
    let mut site = Site::new();
    site.tick();
    let said = site.core.settle_payload(site.robot, false).expect("idle");
    let named: Vec<_> = said.iter().filter(|m| m.slot.is_some()).cloned().collect();
    assert_eq!(named, [mark("A1", false), mark("A2", false)]);
    assert_eq!(site.judged(), [Absent, Absent], "a person's word");
    site.core.take_payload_marks();

    let before = site.core.order_ledger_stamps(&[]);
    let (sent, _) = site.runs("ONE", vec![(Pick, "M")], "A1", Some("pick"));
    let pick = sent.last().expect("the pick").task_uuid;
    assert_ne!(site.core.order_ledger_stamps(&[]), before);
    site.core.dispatch_unanswered(pick, site.robot);
    assert_eq!(site.judged(), [Unknown, Absent]);

    let mut snapshot = through_the_ledger(&site.core, &[]);
    let row = |slot: SlotMark| SlotPayloadRow {
        robot_id: site.robot,
        slot: slot.slot,
        aboard: slot.aboard,
        said: true,
        payload_type: None,
        payload_id: None,
    };
    snapshot.slots = said.into_iter().map(row).collect();
    let mut again = Site::of(site.robot);
    again.core.restore(snapshot);
    again.silent = true;
    again.tick();
    assert_eq!(
        again.core.find_task(pick).expect("read back").slot(),
        Some("A1")
    );
    assert_eq!(again.judged(), [Unknown, Absent]);
}

/// Settling one payload empties its slot: the one an earlier order left in the other stays.
#[test]
fn a_hold_settled_empties_its_own_slot() {
    let mut site = Site::new();
    holds_when_withdrawn(&mut site.core);
    site.runs("ONE", vec![(Pick, "M")], "A1", None);
    let steps = vec![(Pick, "M"), (Drop, "B")];
    let (sent, host) = site.runs("TWO", steps, "A2", Some("drop"));
    let drop = sent.last().expect("the drop").task_uuid;
    site.core.confirm_dispatch(drop, site.robot);
    assert_eq!(site.judged(), [Present, Unknown], "in the middle of a drop");
    host.cancel("TWO");
    site.tick();
    let mission = *site.core.held().keys().next().expect("held");
    site.core.take_payload_marks();
    let returned = Settlement::ReturnedToOrigin;
    site.core
        .settle_held(mission.as_uuid(), &returned)
        .expect("settled");

    assert_eq!(site.judged(), [Present, Unknown]);
    let marks = site.core.take_payload_marks();
    let last = marks.last().expect("a change");
    assert!(last.aboard, "the robot is laden still");
    assert_eq!(last.slots, [mark("A2", false)]);
}

/// A payload nobody can put in a slot leaves no slot known to be empty, whatever its sensor
/// reads, until a person says that the robot is.
#[test]
fn a_payload_in_no_known_slot_leaves_every_slot_unknown() {
    let mut site = Site::new();
    site.reads = vec![("A1", Some(false)), ("A2", Some(false))];
    site.tick();
    let said = site.core.settle_payload(site.robot, true).expect("idle");
    assert_eq!(
        said,
        [SlotMark {
            aboard: true,
            ..SlotMark::default()
        }]
    );
    assert_eq!(site.judged(), [Unknown, Unknown]);
    assert!(site.core.remembers_payload(site.robot));
    let said = site.core.settle_payload(site.robot, false).expect("idle");
    assert_eq!(said.len(), 3, "each slot, and that there is none beside");
    assert!(said.iter().all(|mark| !mark.aboard));
    assert_eq!(site.judged(), [Absent, Absent]);
}

/// The slots of a model given other names, by the robot too: the payload is aboard still, and
/// no slot of the new names is known to be free of it until a person says so.
#[test]
fn a_payload_in_a_slot_the_model_has_no_more_is_aboard_still() {
    let mut site = Site::new();
    site.runs("ONE", vec![(Pick, "M")], "A1", None);
    site.names = vec!["B1", "B2"];
    site.reads = vec![("B1", Some(false)), ("B2", Some(false))];
    site.declare(deck(&["B1", "B2"], &[]));
    site.tick();
    assert!(site.core.remembers_payload(site.robot));
    assert_eq!(site.judged(), [Unknown, Unknown]);
    site.core.settle_payload(site.robot, false).expect("idle");
    assert!(!site.core.remembers_payload(site.robot));
    assert_eq!(site.judged(), [Absent, Absent]);
}

/// Rows a fleet that knows of no slots has overtaken are not read back: every slot is unknown, a
/// person's word on the whole robot is no evidence of one, and the robot is laden where that
/// fleet left it so.
#[test]
fn slots_overtaken_in_the_ledger_are_not_known() {
    for laden in [true, false] {
        let mut site = Site::new();
        let robots = |is: bool| if is { vec![site.robot] } else { Vec::new() };
        let snapshot = FleetPersistSnapshot {
            laden: robots(laden),
            confirmed_empty: robots(!laden),
            ..FleetPersistSnapshot::default()
        };
        site.core.restore(snapshot);
        site.tick();
        assert_eq!(site.judged(), [Unknown, Unknown], "{laden}");
        assert_eq!(site.core.remembers_payload(site.robot), laden);
        assert!(!site.core.is_known_empty(site.robot));
    }
}

/// A row the ledger refused may be the one of the slot that is full: the robot's own row says
/// that something is aboard, and no slot's does.
#[test]
fn a_robot_laden_in_no_slot_the_ledger_holds_is_laden_all_the_same() {
    let mut site = Site::new();
    let empty = SlotPayloadRow {
        robot_id: site.robot,
        slot: Some("A2".to_owned()),
        aboard: false,
        said: true,
        payload_type: None,
        payload_id: None,
    };
    site.core.restore(FleetPersistSnapshot {
        laden: vec![site.robot],
        slots: vec![empty],
        ..FleetPersistSnapshot::default()
    });
    site.tick();
    assert!(site.core.remembers_payload(site.robot));
    assert_eq!(site.judged(), [Unknown, Unknown]);
}

/// A ledger reached late holds older news of a slot than what was done with it since.
#[test]
fn a_late_restore_leaves_what_was_done_with_a_slot_since() {
    let mut site = Site::new();
    site.runs("ONE", vec![(Pick, "M")], "A1", None);
    let row = |slot: &str, aboard| SlotPayloadRow {
        robot_id: site.robot,
        slot: Some(slot.to_owned()),
        aboard,
        said: !aboard,
        payload_type: None,
        payload_id: Some("OLD".to_owned()),
    };
    let rows = vec![row("A1", false), row("A2", true)];
    site.core.restore(FleetPersistSnapshot {
        slots: rows,
        ..FleetPersistSnapshot::default()
    });
    let deck = site.core.deck_of(site.robot);
    assert_eq!([deck[0].judgement, deck[1].judgement], [Present, Present]);
    let ids = [&deck[0].payload_id, &deck[1].payload_id];
    assert_eq!(ids, [&None, &Some("OLD".to_owned())]);
}

/// The identifier kept for a slot its payload was sent away from goes once the slot reads
/// empty, and the ledger hears of it; that of a payload still there stays.
#[test]
fn an_id_goes_with_the_payload_people_took_out_of_its_slot() {
    let mut site = Site::new();
    site.tick();
    for slot in ["A1", "A2"] {
        let id = format!("C-{slot}");
        site.core.keep_id_in_slot(site.robot, slot, id, None);
    }
    site.core.take_payload_marks();
    site.reads = vec![("A1", Some(false)), ("A2", Some(true))];
    site.tick();
    assert_eq!(site.core.id_aboard(site.robot, Some("A1")), None);
    let kept = site.core.id_aboard(site.robot, Some("A2"));
    assert_eq!(kept.map(String::as_str), Some("C-A2"));
    let marks = site.core.take_payload_marks();
    assert_eq!(marks.len(), 1, "{marks:?}");
    assert_eq!(
        (marks[0].order, &marks[0].slots),
        (None, &vec![mark("A1", false)])
    );
}

/// What a robot reads of something aboard counts wherever it says so. Read by the whole robot
/// while each of its slots reads empty, or in a slot its model has not, that may be in any of
/// them; and a slot it reports twice is empty only where both say so. Where a slot without a
/// sensor may have it, one that reads empty is. See ADR-099.
#[test]
fn a_reading_that_something_is_aboard_is_not_lost() {
    let (yes, no) = (Some(true), Some(false));
    let both = [("A1", no), ("A2", no)];
    let and = |slot, load| vec![both[0], both[1], (slot, load)];
    for (load, reads, judged) in [
        (no, both.to_vec(), [Absent, Absent]),
        (yes, both.to_vec(), [Unknown, Unknown]),
        (None, and("A3", yes), [Unknown, Unknown]),
        (None, and("A3", None), [Unknown, Unknown]),
        (None, and("A3", no), [Absent, Absent]),
        (None, vec![("A1", yes), both[0], both[1]], [Unknown, Absent]),
        (None, and("A1", None), [Unknown, Absent]),
        (yes, vec![("A1", yes), both[1]], [Unknown, Absent]),
        (yes, vec![both[1]], [Unknown, Absent]),
    ] {
        let mut site = Site::new();
        (site.load, site.reads) = (load, reads);
        site.tick();
        let what = (load, &site.reads);
        assert_eq!(site.judged(), judged, "{what:?}");
        let empty = judged == [Absent, Absent];
        assert_eq!(site.core.is_known_empty(site.robot), empty, "{what:?}");
    }
    let mut site = Site::new();
    site.runs("ONE", vec![(Pick, "M")], "A1", None);
    (site.load, site.reads) = (yes, vec![("A2", no)]);
    site.tick();
    assert_eq!(site.judged(), [Present, Absent]);
}

mod apart;
mod beside_another;
mod choose;
#[cfg(feature = "serve")]
mod ledger;
mod load;
mod said;
mod stands;
mod two_aboard;
mod whole_robot;
