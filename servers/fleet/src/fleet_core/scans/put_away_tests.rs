//! A payload that is not its order's is put away at the site's port where the site, or the
//! payload's type, has it so. Where it cannot be, the robot waits with it and says why. One
//! nobody could read is carried on where its type has it so, and told to be unread.

use probe_alarm::{AlarmCode, AlarmGrade};
use probe_fleet_interface::equipment::{PayloadHolder, TransferPhase};
use probe_fleet_interface::handover::features::PAYLOAD_SLOTS;
use probe_fleet_interface::{ScanSource, SlotLoad};
use probe_host_interface::HostStepKind::{self, Drop, Pick};
use probe_host_interface::{HostIdentityState, HostOrderState};

use super::super::refused_cancels::tests::{ORDER, Run};
use super::super::tests::tick;
use super::super::{
    DestinationRefusal, EndReason, ExceptionReport, FleetCore, HoldError, LadenCancel, OrderKey,
    PayloadJudgement, ProbeEvent, RobotFaultState, RobotInput, SentToPutAway, SitePolicy,
};
use super::stop_tests::{
    NAMED, WRONG, hold, identity, picks_and_reads, reading, redirects, sends_to, standing,
};
use super::word_tests::{core, ends_wrong_at, fails_at, on_the_pick, read_on_try, restarted};
use super::{PAYLOAD_ID_MISMATCH_CODE, PAYLOAD_ID_UNREAD_CODE};
use crate::deck::{DeclaredSlot, load_of_all};
use crate::order::OrderSource;
use crate::overrides::Overrides;
use crate::payload_fit::{Carrier, DeclaredPayload, PayloadFacts};
use crate::payload_moves::{MoveKind, MovePlace};
use crate::site_policy::{EvidenceGrade, HeldOnStop, OnMismatch};

const PICK_AND_DROP: [(HostStepKind, &str); 2] = [(Pick, "P-SRC"), (Drop, "P-DST")];

/// A site that puts wrong payloads away at `P-NEW`.
fn puts_away() -> SitePolicy {
    puts_away_at(Some("P-NEW"))
}

fn puts_away_at(port: Option<&str>) -> SitePolicy {
    SitePolicy {
        on_mismatch: OnMismatch::PutAway,
        put_away_at: port.map(str::to_owned),
        ..SitePolicy::default()
    }
}

fn running_at(site: SitePolicy, steps: &[(HostStepKind, &str)]) -> Run {
    let mut core = core();
    core.set_site_policy(site);
    Run::naming(core, steps, NAMED)
}

fn running(site: SitePolicy) -> Run {
    running_at(site, &PICK_AND_DROP)
}

/// Declares the payload the orders carry, its identifier read, with what it says itself.
fn declare(core: &mut FleetCore, on_mismatch: Option<OnMismatch>, carry_unread: bool) {
    let pallet = DeclaredPayload {
        scan_by: Some(ScanSource::Barcode),
        on_mismatch,
        carry_unread,
        ..DeclaredPayload::default()
    };
    core.set_payload_facts(PayloadFacts {
        declared: Some([("pallet".to_owned(), pallet)].into()),
        ..PayloadFacts::default()
    });
}

fn variant(run: &Run, code: &str) -> Option<String> {
    let params = standing(run, code)?;
    params.get("variant").cloned()
}

fn grade(run: &Run, code: &str) -> Option<AlarmGrade> {
    let order = run.core.orders()[0].order().id().to_string();
    let alarm = run.core.alarms.get(&AlarmCode::new(code), &order);
    alarm.map(|a| a.grade)
}

/// The alarm says that the payload is on its way to `place`, and calls nobody.
fn says_it_is_sent_on(run: &Run, place: &str) {
    let params = standing(run, PAYLOAD_ID_MISMATCH_CODE).expect("it stands");
    assert_eq!(params.get("variant").map(String::as_str), Some("sent_on"));
    assert_eq!(params["goes_to"], place);
    let calls_nobody = grade(run, PAYLOAD_ID_MISMATCH_CODE);
    assert_eq!(calls_nobody, Some(AlarmGrade::Caution));
}

/// Whether the robot takes the payload to `P-NEW` by the site's word and not a person's.
fn is_put_away(run: &Run) -> bool {
    let sent = run.core.redirect_of(run.robot);
    sent.is_some_and(|sent| sent.put_away && sent.by.is_none() && sent.place == "P-NEW")
}

/// The robot, on the pick, reads another payload than the order's as it ends that.
fn picks_wrong(run: &mut Run) {
    let pick = run.on.as_ref().expect("on the pick").0;
    run.reads = Some(reading(pick, WRONG));
    run.does_it();
    run.tick();
}

/// It stands at the wait node with the payload, and the alarm and the row say `why`.
fn waits_and_says(run: &mut Run, why: &str) {
    run.stands_held_at_the_wait_node();
    assert_eq!(hold(run).cause, EndReason::PayloadMismatch, "{why}");
    let told = variant(run, PAYLOAD_ID_MISMATCH_CODE);
    assert_eq!(told.as_deref(), Some(why));
    let row = run.core.held_missions().remove(0);
    assert_eq!(row.not_put_away.as_deref(), Some(why));
    assert_eq!(row.waits_for.as_deref(), Some("destination"));
}

// ── It goes there, and the order fails ──────────────────────────────────

/// Straight from the pick, with no stop at a wait node.
#[test]
fn a_wrong_payload_is_put_away_and_its_order_fails() {
    let mut run = running(puts_away());
    picks_and_reads(&mut run, WRONG);
    assert!(run.core.held().is_empty(), "{:?}", run.core.held());
    assert!(is_put_away(&run));
    let sent = SentToPutAway {
        order: run.core.orders()[0].order().id().as_uuid(),
        mission: run.mission(),
        robot: run.robot,
        place: "P-NEW".to_owned(),
        cause: EndReason::PayloadMismatch,
    };
    assert_eq!(run.core.take_put_aways(), [sent]);

    run.until("drop", 1);
    assert_eq!(run.at, (0.0, 0.0), "at the port's node");
    let params = standing(&run, PAYLOAD_ID_MISMATCH_CODE).expect("it stands");
    assert_eq!(params["variant"], "put_away");
    assert_eq!(params["put_away_at"], "P-NEW");
    ends_wrong_at(&mut run, "P-NEW");
    run.tick();
    assert_eq!(standing(&run, PAYLOAD_ID_MISMATCH_CODE), None);
    assert!(run.core.take_put_aways().is_empty(), "told once");
}

/// The lines say it stands at the port it was put away at, and that the one the order named
/// was not where the order said.
#[test]
fn a_payload_put_away_is_on_record_at_that_port() {
    let mut run = running(puts_away());
    picks_and_reads(&mut run, WRONG);
    ends_wrong_at(&mut run, "P-NEW");
    let input = run.input();
    let rows = run.core.order_ledger_rows(&[input]);
    let lines = rows[0].moves.iter();
    let lines: Vec<_> = lines
        .map(|l| (l.kind, l.payload_id.as_str(), l.place.clone(), l.counts))
        .collect();
    let port = |id: &str| MovePlace::Port(id.to_owned());
    let robot = MovePlace::Robot(run.robot);
    let expected = [
        (MoveKind::Loaded, "C-2", robot, false),
        (MoveKind::Missing, "C-1", port("P-SRC"), false),
        (MoveKind::PutDown, "C-2", port("P-NEW"), true),
    ];
    assert_eq!(lines, expected);
}

#[test]
fn a_robot_on_its_way_to_the_destination_turns_off_to_put_it_away() {
    let mut run = running(puts_away());
    let pick = on_the_pick(&mut run);
    run.does_it();
    run.tick();
    run.tick();
    assert!(run.on.is_some(), "driving on");
    run.reads = Some(reading(pick, WRONG));
    run.tick();
    assert!(is_put_away(&run));
    ends_wrong_at(&mut run, "P-NEW");
}

/// Nobody could read it, and a person says it is another: it goes from the wait node.
#[test]
fn a_payload_a_person_finds_wrong_is_put_away() {
    let mut run = running(puts_away());
    picks_and_reads(&mut run, None);
    run.stands_held_at_the_wait_node();
    let mission = run.mission();
    let entered = run.core.confirm_payload_id(mission, "C-2", Some("kim"));
    assert!(!entered.expect("taken").went_on);
    run.tick();
    assert!(is_put_away(&run));
    ends_wrong_at(&mut run, "P-NEW");
}

/// An order that ends with its payload aboard does not leave it to the order that puts it
/// down.
#[test]
fn a_wrong_payload_of_an_order_that_only_picks_is_put_away() {
    let mut run = running_at(puts_away(), &PICK_AND_DROP[..1]);
    picks_and_reads(&mut run, WRONG);
    assert!(is_put_away(&run));
    ends_wrong_at(&mut run, "P-NEW");
}

/// Its withdrawal refused, the order waits for a place. The site has said where a payload
/// that is not the order's goes.
#[test]
fn a_wrong_payload_of_a_withdrawn_order_is_put_away() {
    let mut run = running(SitePolicy {
        on_cancel: LadenCancel::RefuseWait,
        ..puts_away()
    });
    on_the_pick(&mut run);
    run.withdraw("m-1");
    picks_wrong(&mut run);
    assert!(is_put_away(&run));
    ends_wrong_at(&mut run, "P-NEW");
}

/// The upstream hears of the hold, and that the work goes on, as when a person sends it on.
#[test]
fn an_upstream_told_of_holds_hears_of_both() {
    let mut run = running(SitePolicy {
        exception_report: ExceptionReport::Notify,
        ..puts_away()
    });
    on_the_pick(&mut run);
    run.hears();
    picks_wrong(&mut run);
    let told: Vec<_> = run.hears().iter().map(|r| r.state).collect();
    let both = [HostOrderState::Exception, HostOrderState::Processing];
    assert!(told.ends_with(&both), "{told:?}");
}

// ── Whose word it is ────────────────────────────────────────────────────

/// The type's word stands above the site's, whichever way they differ.
#[test]
fn a_payload_types_word_stands_above_the_sites() {
    use OnMismatch::{CarryOn, PutAway, Wait};
    for (site, of_type, does) in [
        (Wait, Some(PutAway), PutAway),
        (CarryOn, Some(PutAway), PutAway),
        (PutAway, Some(Wait), Wait),
        (CarryOn, Some(Wait), Wait),
        (PutAway, Some(CarryOn), CarryOn),
        (Wait, Some(CarryOn), CarryOn),
        (PutAway, None, PutAway),
        (Wait, None, Wait),
    ] {
        let mut run = running(SitePolicy {
            on_mismatch: site,
            ..puts_away()
        });
        declare(&mut run.core, of_type, false);
        picks_and_reads(&mut run, WRONG);
        let case = format!("{site:?} {of_type:?}");
        assert_eq!(run.core.held().is_empty(), does != Wait, "{case}");
        assert_eq!(is_put_away(&run), does == PutAway, "{case}");
        if does == CarryOn {
            assert_eq!(run.runs_to_its_end().state, HostOrderState::Completed);
        }
    }
}

// ── Where it cannot be put away ─────────────────────────────────────────

#[test]
fn a_payload_that_cannot_be_put_away_waits_and_the_alarm_says_why() {
    for (port, why) in [
        (None, "no_port"),
        (Some("NOWHERE"), "unknown_port"),
        // A node is no port.
        (Some("A"), "unknown_port"),
        (Some("P-RF"), "cannot_put_down"),
        (Some("P-FAR"), "no_way"),
    ] {
        let mut run = running(puts_away_at(port));
        picks_and_reads(&mut run, WRONG);
        waits_and_says(&mut run, why);
        assert!(run.core.take_put_aways().is_empty());

        // As where the site has it wait: no plain resume, and a person says where it goes.
        let mission = run.mission();
        let resumed = run.core.resume_held(mission);
        assert_eq!(resumed, Err(HoldError::PayloadMismatched));
        redirects(&mut run, "P-DST").expect("sent on");
        run.tick();
        says_it_is_sent_on(&run, "P-DST");
        ends_wrong_at(&mut run, "P-DST");
    }
}

#[test]
fn a_port_switched_off_takes_no_payload_to_put_away() {
    let mut run = running(puts_away());
    let off = Overrides::from_wire([("port", "P-NEW", false)]);
    run.core.set_overrides(off);
    picks_and_reads(&mut run, WRONG);
    waits_and_says(&mut run, "port_unusable");
}

/// Another payload is to be moved after this one: there is no single drop to send elsewhere.
#[test]
fn a_payload_with_more_work_after_it_waits_and_says_so() {
    let steps = [
        (Pick, "P-SRC"),
        (Drop, "P-DST"),
        (Pick, "P-SRC"),
        (Drop, "P-DST"),
    ];
    let mut run = running_at(puts_away(), &steps);
    picks_and_reads(&mut run, WRONG);
    waits_and_says(&mut run, "not_one_drop");
}

/// A robot that waits is not set off by a word the site gives since: people may have come for
/// the payload by then.
#[test]
fn a_waiting_robot_is_not_set_off_by_a_word_given_since() {
    for site in [puts_away_at(None), SitePolicy::default()] {
        let mut run = running(site);
        picks_and_reads(&mut run, WRONG);
        run.stands_held_at_the_wait_node();
        run.core.set_site_policy(puts_away());
        for _ in 0..3 {
            run.tick();
        }
        assert_eq!(run.core.held().len(), 1);
        assert!(run.on.is_none());
    }
}

/// Stopped by a failure, the robot moves for nobody but the person who has it go on.
#[test]
fn a_robot_held_for_a_failure_does_not_put_it_away() {
    let mut run = running(puts_away());
    let pick = on_the_pick(&mut run);
    run.does_it();
    run.tick();
    let drive = run.on.take().expect("driving on").0;
    run.fails(drive, "blocked", None);
    run.tick();
    run.reads = Some(reading(pick, WRONG));
    for _ in 0..6 {
        assert!(run.tick().dispatches.is_empty());
    }
    assert!(hold(&run).is_wrong());
    assert_eq!(hold(&run).cause, EndReason::TaskFailed);
    stands_and_says(&mut run, "held_otherwise");
}

// ── What the upstream says ──────────────────────────────────────────────

/// Read while the robot is still at the pick, which it ends before it sets off: nobody is asked
/// where a payload goes that is about to be put away, and people are where it will not be.
#[test]
fn a_wrong_payload_calls_nobody_while_the_robot_ends_its_pick() {
    let twice = [
        (Pick, "P-SRC"),
        (Drop, "P-DST"),
        (Pick, "P-SRC"),
        (Drop, "P-DST"),
    ];
    let waits = SitePolicy {
        on_mismatch: OnMismatch::Wait,
        ..puts_away()
    };
    for (name, site, steps, said) in [
        ("put away", puts_away(), &twice[..2], Some("put_away")),
        ("only picked", puts_away(), &twice[..1], Some("put_away")),
        ("more to do", puts_away(), &twice[..], None),
        ("no port", puts_away_at(None), &twice[..2], None),
        (
            "no such port",
            puts_away_at(Some("P-GONE")),
            &twice[..2],
            None,
        ),
        ("waits", waits, &twice[..2], None),
    ] {
        let mut run = running_at(site, steps);
        let pick = on_the_pick(&mut run);
        run.reads = Some(reading(pick, WRONG));
        run.tick();
        assert!(run.on.is_some(), "{name}: still at the pick");
        assert!(standing(&run, PAYLOAD_ID_MISMATCH_CODE).is_some(), "{name}");
        let told = variant(&run, PAYLOAD_ID_MISMATCH_CODE);
        assert_eq!(told.as_deref(), said, "{name}");
    }
    let mut run = running(puts_away());
    let pick = on_the_pick(&mut run);
    run.reads = Some(reading(pick, WRONG));
    run.tick();
    sends_to(&mut run, "P-DST");
    run.tick();
    says_it_is_sent_on(&run, "P-DST");
}

/// With where the payload goes decided, the alarm says so and calls nobody, for as long as it
/// is on its way: carried on as the site has it, or sent on by the upstream or a person.
/// Stopped on that way it asks again.
#[test]
fn a_wrong_payload_whose_way_is_decided_calls_nobody() {
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum By {
        Site,
        Upstream,
        Person,
    }
    for by in [By::Site, By::Upstream, By::Person] {
        let mut run = running(SitePolicy {
            on_mismatch: if by == By::Site {
                OnMismatch::CarryOn
            } else {
                OnMismatch::Wait
            },
            ..SitePolicy::default()
        });
        picks_and_reads(&mut run, WRONG);
        if by != By::Site {
            run.stands_held_at_the_wait_node();
            assert_eq!(variant(&run, PAYLOAD_ID_MISMATCH_CODE), None, "{by:?}");
            let asks = grade(&run, PAYLOAD_ID_MISMATCH_CODE);
            assert_eq!(asks, Some(AlarmGrade::Warning), "{by:?}");
            if by == By::Upstream {
                sends_to(&mut run, "P-NEW");
            } else {
                redirects(&mut run, "P-NEW").expect("sent on");
            }
        }
        for on in ["navigate", "drop"] {
            run.until(on, 1);
            if by == By::Site {
                let params = standing(&run, PAYLOAD_ID_MISMATCH_CODE).expect("it stands");
                assert_eq!(params["variant"], "carried_on", "{on}");
                let calls_nobody = grade(&run, PAYLOAD_ID_MISMATCH_CODE);
                assert_eq!(calls_nobody, Some(AlarmGrade::Caution));
            } else {
                says_it_is_sent_on(&run, "P-NEW");
            }
            if on == "navigate" {
                run.does_it();
            }
        }
        fails_at(&mut run, TransferPhase::Before, PayloadHolder::Robot);
        run.tick();
        assert_eq!(variant(&run, PAYLOAD_ID_MISMATCH_CODE), None, "{by:?}");
        let asks = grade(&run, PAYLOAD_ID_MISMATCH_CODE);
        assert_eq!(asks, Some(AlarmGrade::Warning), "{by:?}");
    }
}

/// Told where the wrong payload goes before the robot is through with the pick, it goes there.
#[test]
fn a_destination_the_upstream_gave_wins() {
    let mut run = running(puts_away());
    let pick = on_the_pick(&mut run);
    run.reads = Some(reading(pick, WRONG));
    run.tick();
    sends_to(&mut run, "P-DST");
    run.does_it();
    run.tick();
    assert!(!is_put_away(&run));
    ends_wrong_at(&mut run, "P-DST");
}

/// One given before the payload was read is of the order's own, and no answer to a wrong one.
#[test]
fn a_destination_given_before_the_reading_does_not_keep_it_from_being_put_away() {
    let mut run = running(puts_away());
    on_the_pick(&mut run);
    sends_to(&mut run, "P-DST");
    picks_wrong(&mut run);
    assert!(is_put_away(&run));
    ends_wrong_at(&mut run, "P-NEW");
}

/// On its way to be put away, the payload is not sent elsewhere, as on a person's way.
#[test]
fn a_destination_given_on_the_way_there_is_refused() {
    let mut run = running(puts_away());
    picks_and_reads(&mut run, WRONG);
    run.tick();
    let says = run.says.clone();
    let inputs = [run.input()];
    run.says = says;
    let key = OrderKey::External {
        source: OrderSource::Mes,
        external_id: ORDER.to_owned(),
    };
    let change = run.core.change_destination(&key, "P-DST", None, &inputs);
    assert_eq!(change, Err(DestinationRefusal::NotOneDrop));
    ends_wrong_at(&mut run, "P-NEW");
}

/// Answered for one payload, and the pick then made over: the next wrong one is put away.
#[test]
fn a_wrong_payload_picked_since_the_answer_is_put_away() {
    let mut run = running(puts_away());
    let pick = on_the_pick(&mut run);
    run.reads = Some(reading(pick, WRONG));
    run.tick();
    sends_to(&mut run, "P-DST");
    run.on = None;
    run.fails(pick, probe_fleet_interface::TAKEN_OVER, None);
    run.until("pick", 1);
    run.reads = Some(read_on_try(pick, 2, WRONG));
    run.does_it();
    run.tick();
    assert!(is_put_away(&run));
    ends_wrong_at(&mut run, "P-NEW");
}

// ── Where the drop there fails ──────────────────────────────────────────

/// It ends as any drop that fails with the payload aboard: held for a person. The robot does
/// not try the port again by itself, also where the order waits for a word of the upstream's.
#[test]
fn a_put_away_that_fails_is_left_to_a_person() {
    for withdrawn in [false, true] {
        let mut run = running(SitePolicy {
            on_cancel: LadenCancel::RefuseWait,
            ..puts_away()
        });
        on_the_pick(&mut run);
        if withdrawn {
            run.withdraw("m-1");
        }
        picks_wrong(&mut run);
        run.until("drop", 1);
        assert_eq!(run.core.take_put_aways().len(), 1);
        fails_at(&mut run, TransferPhase::Before, PayloadHolder::Robot);
        assert_eq!(hold(&run).judgement, PayloadJudgement::Present);
        assert!(hold(&run).is_wrong());
        for _ in 0..8 {
            run.tick();
            if run.on.is_some() {
                assert!(run.goes_to_wait(), "{withdrawn}: nowhere else");
                run.does_it();
            }
        }
        assert!(run.core.take_put_aways().is_empty(), "{withdrawn}");
        stands_and_says(&mut run, "stopped_on_the_way");
        redirects(&mut run, "P-NEW").expect("a person sends it");
        ends_wrong_at(&mut run, "P-NEW");
    }
}

// ── Over a restart, and while the solution stops ────────────────────────

/// Read before the restart and picked after it, or on its way as the fleet ended.
#[test]
fn a_restart_changes_nothing_of_it() {
    for on_its_way in [false, true] {
        let mut run = running(puts_away());
        let pick = on_the_pick(&mut run);
        run.reads = Some(reading(pick, WRONG));
        run.tick();
        if on_its_way {
            run.does_it();
            run.tick();
            run.until("drop", 1);
            assert!(is_put_away(&run));
        }
        restarted(&mut run, puts_away());
        run.tick();
        if on_its_way {
            assert!(is_put_away(&run), "it is known still whose word it was");
        }
        ends_wrong_at(&mut run, "P-NEW");
    }
}

/// Until the handover nobody knows what the site makes of it.
#[test]
fn a_reading_before_the_handover_is_put_away_after_it() {
    let mut run = running(SitePolicy::default());
    let pick = on_the_pick(&mut run);
    restarted(&mut run, SitePolicy::default());
    run.core.await_handover();
    run.reads = Some(reading(pick, WRONG));
    run.does_it();
    for _ in 0..3 {
        assert!(run.tick().dispatches.is_empty());
    }
    run.core.set_site_policy(puts_away());
    run.core.end_handover();
    run.tick();
    assert!(is_put_away(&run));
    ends_wrong_at(&mut run, "P-NEW");
}

/// What keeps a payload that was found wrong from being put away at once.
#[derive(Debug, Clone, Copy)]
enum PutOff {
    /// The robot is not heard as it is held.
    Unheard,
    /// The same, and the fleet ends before it is.
    UnheardOverARestart,
    /// The solution stops, and leaves held work to the next one.
    Stop,
    /// The same, over a restart.
    StopOverARestart,
}

/// A robot of `site` holds a wrong payload that is still to be put away, and by now may be.
fn put_off(why: PutOff, site: &SitePolicy) -> Run {
    let mut run = running(site.clone());
    let pick = on_the_pick(&mut run);
    match why {
        PutOff::Unheard | PutOff::UnheardOverARestart => {
            run.reads = Some(reading(pick, WRONG));
            run.does_it();
            let mut unheard = run.input();
            unheard.heard = false;
            unheard.available = false;
            tick(&mut run.core, &[unheard]);
        }
        PutOff::Stop | PutOff::StopOverARestart => {
            run.core.begin_stop(false);
            picks_wrong(&mut run);
        }
    }
    assert_eq!(run.core.held().len(), 1, "{why:?}");
    assert!(!is_put_away(&run), "{why:?}");
    match why {
        PutOff::UnheardOverARestart | PutOff::StopOverARestart => {
            restarted(&mut run, site.clone());
        }
        PutOff::Stop => run.core.resume_service(),
        PutOff::Unheard => {}
    }
    run
}

const PUT_OFF: [PutOff; 4] = [
    PutOff::Unheard,
    PutOff::UnheardOverARestart,
    PutOff::Stop,
    PutOff::StopOverARestart,
];

/// People may have taken the payload off a robot that stood with it since: without a sensor
/// that reads it aboard, the robot does not set off by itself, and a person says where it goes.
#[test]
fn a_put_away_that_was_put_off_is_left_to_a_person_where_the_payload_may_be_gone() {
    for why in PUT_OFF {
        let mut run = put_off(why, &puts_away());
        run.tick();
        assert!(!is_put_away(&run), "{why:?}: it does not set off");
        waits_and_says(&mut run, "not_aboard");
        redirects(&mut run, "P-NEW").expect("a person sends it");
        ends_wrong_at(&mut run, "P-NEW");
    }
}

/// Read aboard by the robot's own sensor, or taken to be by a site that goes by the progress
/// of the work, it goes as it would have at once.
#[test]
fn a_put_away_that_was_put_off_goes_where_the_payload_is_still_aboard() {
    let by_progress = SitePolicy {
        min_grade: EvidenceGrade::L3,
        ..puts_away()
    };
    for why in PUT_OFF {
        for (site, load) in [(puts_away(), Some(true)), (by_progress.clone(), None)] {
            let mut run = put_off(why, &site);
            run.load = load;
            run.tick();
            assert!(is_put_away(&run), "{why:?} {load:?}: {:?}", run.core.held());
            run.load = None;
            ends_wrong_at(&mut run, "P-NEW");
        }
    }
}

/// A sensor that reads empty says that the payload is gone, wherever the site goes by less.
#[test]
fn a_put_away_that_was_put_off_does_not_go_with_a_payload_read_gone() {
    let by_progress = SitePolicy {
        min_grade: EvidenceGrade::L3,
        ..puts_away()
    };
    for why in PUT_OFF {
        let mut run = put_off(why, &by_progress);
        run.load = Some(false);
        for _ in 0..3 {
            run.tick();
        }
        assert!(!is_put_away(&run), "{why:?}");
        let told = variant(&run, PAYLOAD_ID_MISMATCH_CODE);
        assert_eq!(told.as_deref(), Some("not_aboard"), "{why:?}");
    }
}

/// Found wrong as the pick ends, with a sensor that reads the robot empty by then: it has
/// nothing to put away, and says so instead of setting off.
#[test]
fn a_robot_that_reads_empty_does_not_set_off_to_put_away() {
    let mut run = running(puts_away());
    on_the_pick(&mut run);
    run.load = Some(false);
    picks_wrong(&mut run);
    assert!(!is_put_away(&run));
    stands_and_says(&mut run, "not_aboard");
}

/// While a robot is silent, off automatic, at fault or tripped, nobody sees what becomes of
/// its payload. It does not set off meanwhile, and after that only with the payload aboard.
#[test]
fn a_robot_that_cannot_set_off_is_judged_once_it_can() {
    type Cannot = fn(&mut RobotInput);
    let cannot: [(&str, Cannot); 5] = [
        ("silent", |i| (i.silent, i.available) = (true, false)),
        ("manual", |i| (i.automatic, i.available) = (false, false)),
        ("fault", |i| i.reported_fault = RobotFaultState::Fault),
        ("emergency stop", |i| {
            i.reported_fault = RobotFaultState::EmergencyStop;
        }),
        ("tripped", |i| i.tripped = true),
    ];
    for (why, cannot) in cannot {
        for (load, goes) in [(Some(true), true), (Some(false), false), (None, false)] {
            let mut run = running(puts_away());
            picks_and_reads(&mut run, None);
            run.stands_held_at_the_wait_node();
            let mission = run.mission();
            let entered = run.core.confirm_payload_id(mission, "C-2", Some("kim"));
            entered.expect("taken");
            for _ in 0..3 {
                let mut input = run.input();
                cannot(&mut input);
                tick(&mut run.core, &[input]);
                assert!(!is_put_away(&run), "{why}: it does not set off");
                assert_eq!(
                    hold(&run).not_put_away(),
                    None,
                    "{why}: nothing is said yet"
                );
            }
            run.load = load;
            run.tick();
            assert_eq!(is_put_away(&run), goes, "{why}, {load:?}");
            if goes {
                run.load = None;
                ends_wrong_at(&mut run, "P-NEW");
            } else {
                stands_and_says(&mut run, "not_aboard");
            }
        }
    }
}

/// So with a departure put off for a stop that falls due while the robot is stopped.
#[test]
fn a_put_away_that_was_put_off_waits_for_an_emergency_stop_to_clear() {
    let mut run = put_off(PutOff::Stop, &puts_away());
    run.load = Some(true);
    let mut stopped = run.input();
    stopped.reported_fault = RobotFaultState::EmergencyStop;
    tick(&mut run.core, &[stopped]);
    assert!(!is_put_away(&run));
    run.tick();
    assert!(is_put_away(&run));
}

/// A robot that does not say its mode is not taken to be off automatic.
#[test]
fn a_robot_that_does_not_say_its_mode_sets_off() {
    let mut run = running(puts_away());
    let pick = on_the_pick(&mut run);
    run.reads = Some(reading(pick, WRONG));
    run.does_it();
    let mut unsaid = run.input();
    (unsaid.automatic, unsaid.mode_unsaid) = (false, true);
    tick(&mut run.core, &[unsaid]);
    assert!(is_put_away(&run));
}

/// The report of the robot of `run`, whose model has the slots A1 and A2, with what the
/// sensors of the two read.
fn of_two_slots(run: &mut Run, reads: [bool; 2]) -> RobotInput {
    run.reads_labels = true;
    let mut input = run.input();
    let announce = input.handover.announce.as_mut().expect("announced");
    announce.software_features.push(PAYLOAD_SLOTS.to_owned());
    announce.slots = ["A1", "A2"].map(str::to_owned).to_vec();
    let slots = ["A1", "A2"].iter().zip(reads);
    let slots = slots.map(|(slot, load)| SlotLoad::new(*slot, Some(load)));
    input.reported_slot_loads = slots.collect();
    let announce = input.handover.announce.as_ref();
    input.reported_load = load_of_all(announce, None, &input.reported_slot_loads);
    input
}

/// The payload is in A1. What A2 holds does not say that it is still there: neither to a robot
/// that is to put it away, nor to one that would go on by itself.
#[test]
fn a_payload_in_another_slot_does_not_have_a_robot_set_off() {
    for wrong in [true, false] {
        let mut run = running(puts_away());
        let slot = |id: &str| DeclaredSlot {
            id: id.to_owned(),
            enabled: true,
            body_offset: None,
            transfer_mrad: Vec::new(),
            accepts: Vec::new(),
        };
        let carrier = Carrier {
            slots: vec![slot("A1"), slot("A2")],
            ..Carrier::default()
        };
        let pallet = DeclaredPayload {
            scan_by: Some(ScanSource::Barcode),
            ..DeclaredPayload::default()
        };
        run.core.set_payload_facts(PayloadFacts {
            declared: Some([("pallet".to_owned(), pallet)].into()),
            carriers: [(run.robot, carrier)].into(),
        });
        let pick = on_the_pick(&mut run);
        let picks = run.core.find_task_mut(pick).expect("the pick");
        picks.note_slot(Some("A1".to_owned()));
        run.reads = Some(reading(pick, if wrong { WRONG } else { NAMED }));
        run.does_it();
        if !wrong {
            let aboard = of_two_slots(&mut run, [true, true]);
            let sent = tick(&mut run.core, &[aboard]).dispatches.remove(0);
            run.core.confirm_dispatch(sent.task_uuid, run.robot);
            run.fails(sent.task_uuid, "blocked", None);
        }
        for _ in 0..3 {
            let input = of_two_slots(&mut run, [false, true]);
            tick(&mut run.core, &[input]);
        }
        assert_eq!(run.core.held().len(), 1, "wrong: {wrong}");
        assert!(!is_put_away(&run));
    }
}

/// Found wrong by a reading that comes while the robot stands for the identifier, or by a word
/// from before the handover, the payload is put away only where it is still aboard: people may
/// have come for it by then.
#[test]
fn a_waiting_robot_that_learns_the_payload_is_wrong_puts_it_away_if_it_is_aboard() {
    for by_person in [true, false] {
        for (load, goes) in [(Some(true), true), (None, false)] {
            let mut run = running(puts_away());
            run.reads_labels = true;
            let pick = on_the_pick(&mut run);
            run.does_it();
            run.tick();
            run.stands_held_at_the_wait_node();
            assert!(hold(&run).unread);
            if by_person {
                restarted(&mut run, puts_away());
                run.core.await_handover();
                run.tick();
                let mission = run.mission();
                let entered = run.core.confirm_payload_id(mission, "C-2", Some("kim"));
                entered.expect("taken");
                run.core.end_handover();
            } else {
                run.reads = Some(reading(pick, WRONG));
            }
            run.load = load;
            run.tick();
            assert_eq!(
                is_put_away(&run),
                goes,
                "by a person: {by_person}, {load:?}"
            );
            if goes {
                run.load = None;
                ends_wrong_at(&mut run, "P-NEW");
            } else {
                stands_and_says(&mut run, "not_aboard");
            }
        }
    }
}

/// A stop that waits for held work has it put away meanwhile.
#[test]
fn a_stop_that_waits_for_held_work_has_it_put_away() {
    let mut run = running(SitePolicy {
        on_stop: HeldOnStop::Wait,
        ..puts_away()
    });
    on_the_pick(&mut run);
    run.core.begin_stop(false);
    picks_wrong(&mut run);
    assert!(is_put_away(&run));
}

// ── Where the robot stands for something else ───────────────────────────

/// The robot does not set off by itself, and the alarm and the row say that this is why.
fn stands_and_says(run: &mut Run, why: &str) {
    for _ in 0..4 {
        run.tick();
        assert!(!is_put_away(run), "{why}");
    }
    let told = variant(run, PAYLOAD_ID_MISMATCH_CODE);
    assert_eq!(told.as_deref(), Some(why));
    let row = run.core.held_missions().remove(0);
    assert_eq!(row.not_put_away.as_deref(), Some(why));
}

/// Its withdrawal accepted, or its limit passed, while it was picked: the order is not wanted
/// any more, and a person says where its payload goes, wrong or not.
#[test]
fn a_wrong_payload_of_an_order_over_by_then_says_that_the_robot_stands_for_that() {
    for accepted in [true, false] {
        let mut run = running(SitePolicy {
            on_cancel: LadenCancel::AcceptHold,
            ..puts_away()
        });
        if !accepted {
            super::stop_tests::declare(&mut run.core, Some(ScanSource::Barcode), Some(3_600));
        }
        let pick = on_the_pick(&mut run);
        run.reads = Some(reading(pick, WRONG));
        if accepted {
            run.withdraw("m-1");
        } else {
            run.core.clock.advance(3_600_000).expect("the limit passes");
            run.tick();
        }
        if run.on.is_some() {
            run.does_it();
        }
        run.tick();
        assert!(hold(&run).is_wrong());
        stands_and_says(&mut run, "held_otherwise");
    }
}

/// Nor is it once the order is over, however late the payload is found wrong, or falls due to
/// be put away.
#[test]
fn a_payload_found_wrong_after_its_order_was_over_is_not_put_away() {
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Over {
        Withdrawn,
        PastItsLimit,
        WithdrawnWhilePutOff,
    }
    for over in [
        Over::Withdrawn,
        Over::PastItsLimit,
        Over::WithdrawnWhilePutOff,
    ] {
        let site = SitePolicy {
            on_cancel: LadenCancel::AcceptHold,
            ..puts_away()
        };
        let mut run = running(site.clone());
        if over == Over::WithdrawnWhilePutOff {
            run = put_off(PutOff::Unheard, &site);
            let mut unheard = run.input();
            (unheard.heard, unheard.available) = (false, false);
            run.host.cancel_request(ORDER, "m-1");
            tick(&mut run.core, &[unheard]);
            run.load = Some(true);
        } else {
            if over == Over::Withdrawn {
                picks_and_reads(&mut run, None);
                run.withdraw("m-1");
            } else {
                // Held as the limit passed, and had go on since by a person.
                super::stop_tests::declare(&mut run.core, Some(ScanSource::Barcode), Some(3_600));
                let pick = on_the_pick(&mut run);
                fails_at(&mut run, TransferPhase::During, PayloadHolder::Unknown);
                run.core.clock.advance(3_600_000).expect("the limit passes");
                run.tick();
                let mission = run.mission();
                run.core.resume_held(mission).expect("a person says so");
                run.until("pick", 1);
                run.reads = Some(read_on_try(pick, 2, None));
                run.does_it();
                run.tick();
            }
            let row = run.core.held_missions().remove(0);
            assert_eq!(row.on_mismatch.as_deref(), Some("wait"), "{over:?}");
            let mission = run.mission();
            let entered = run.core.confirm_payload_id(mission, "C-2", Some("kim"));
            assert!(!entered.expect("taken").went_on);
        }
        assert!(hold(&run).is_wrong(), "{over:?}");
        run.tick();
        assert!(!is_put_away(&run), "{over:?}: the robot stays");
        stands_and_says(&mut run, "held_otherwise");
    }
}

/// Stopped on its way there by what stops any drive, it is not set off again by itself.
#[test]
fn a_put_away_stopped_on_its_way_says_so() {
    #[derive(Debug, Clone, Copy)]
    enum Stopped {
        Failure,
        EmergencyStop,
        Person,
        Withdrawal,
    }
    for by in [
        Stopped::Failure,
        Stopped::EmergencyStop,
        Stopped::Person,
        Stopped::Withdrawal,
    ] {
        let mut run = running(SitePolicy {
            on_cancel: LadenCancel::AcceptHold,
            ..puts_away()
        });
        picks_and_reads(&mut run, WRONG);
        run.tick();
        assert!(is_put_away(&run) && run.on.is_some(), "{by:?}");
        match by {
            Stopped::Failure => {
                let drive = run.on.take().expect("on its way").0;
                run.fails(drive, "blocked", None);
            }
            Stopped::EmergencyStop => {
                let drive = run.on.take().expect("on its way").0;
                run.fails(drive, "emergency stop", None);
                let mut stopped = run.input();
                stopped.reported_fault = RobotFaultState::EmergencyStop;
                stopped.available = false;
                tick(&mut run.core, &[stopped]);
                assert_eq!(hold(&run).cause, EndReason::EmergencyStop);
            }
            Stopped::Person => {
                let mission = run.mission();
                run.core.cancel_mission(mission).expect("taken");
            }
            Stopped::Withdrawal => {
                run.withdraw("m-1");
            }
        }
        run.tick();
        let params = standing(&run, PAYLOAD_ID_MISMATCH_CODE).expect("it stands");
        assert_eq!(params["put_away_at"], "P-NEW", "{by:?}");
        stands_and_says(&mut run, "stopped_on_the_way");
    }
}

/// A withdrawal that is refused, and a limit that passes, change nothing of its way.
#[test]
fn a_put_away_under_way_goes_on_through_a_refused_withdrawal_and_a_limit() {
    for withdrawn in [true, false] {
        let mut run = running(SitePolicy {
            on_cancel: LadenCancel::RefuseWait,
            ..puts_away()
        });
        super::stop_tests::declare(&mut run.core, Some(ScanSource::Barcode), Some(3_600));
        picks_and_reads(&mut run, WRONG);
        run.tick();
        if withdrawn {
            run.withdraw("m-1");
        } else {
            run.core.clock.advance(3_600_000).expect("the limit passes");
        }
        run.tick();
        assert!(is_put_away(&run), "{withdrawn}");
        ends_wrong_at(&mut run, "P-NEW");
    }
}

/// The alarm says the port the payload was to go to as that was judged, whatever the site
/// names since.
#[test]
fn a_reason_is_told_with_the_port_it_was_found_for() {
    for (port, why) in [(None, "no_port"), (Some("P-FAR"), "no_way")] {
        let mut run = running(puts_away_at(port));
        picks_and_reads(&mut run, WRONG);
        run.core.set_site_policy(puts_away());
        run.tick();
        let params = standing(&run, PAYLOAD_ID_MISMATCH_CODE).expect("it stands");
        assert_eq!(params["variant"], why);
        assert_eq!(params["put_away_at"], port.unwrap_or_default());
    }
}

/// The timeline says that the payload was put away, and names no person. Where a person sent
/// it there it is as before.
#[test]
fn the_end_of_a_put_away_names_no_person() {
    let ends = |run: &mut Run| {
        run.core.take_events();
        ends_wrong_at(run, "P-NEW");
        let events = run.core.take_events();
        let failed = events.into_iter().find_map(|event| match event {
            ProbeEvent::MissionFailed {
                error, end_reason, ..
            } => Some((error, end_reason)),
            _ => None,
        });
        failed.expect("the mission failed")
    };
    let mismatch = || Some("payload_mismatch".to_owned());
    let mut run = running(puts_away());
    picks_and_reads(&mut run, WRONG);
    let put_away = "put away at the site's port";
    assert_eq!(ends(&mut run), (put_away.to_owned(), mismatch()));

    // Told to stop as it puts the payload down, the robot ends that there all the same.
    let mut run = running(puts_away());
    picks_and_reads(&mut run, WRONG);
    run.until("drop", 1);
    let mission = run.mission();
    run.core.cancel_mission(mission).expect("taken");
    assert_eq!(ends(&mut run), (put_away.to_owned(), mismatch()));

    let mut run = running(SitePolicy::default());
    picks_and_reads(&mut run, WRONG);
    redirects(&mut run, "P-NEW").expect("sent on");
    let by_person = "settled by a person".to_owned();
    assert_eq!(ends(&mut run), (by_person, mismatch()));
}

/// A robot that waits for the identifier says what an identifier not the order's has it do: as
/// the type says, or else the site, and as it can.
#[test]
fn a_row_that_waits_for_an_identifier_says_what_another_one_does() {
    use OnMismatch::{CarryOn, PutAway, Wait};
    for (site, port, of_type, says) in [
        (Wait, Some("P-NEW"), None, "wait"),
        (Wait, Some("P-NEW"), Some(PutAway), "put_away"),
        (PutAway, Some("P-NEW"), Some(Wait), "wait"),
        (PutAway, Some("P-NEW"), None, "put_away"),
        (PutAway, None, None, "wait"),
        (PutAway, Some("NOWHERE"), None, "wait"),
        (PutAway, Some("P-NEW"), Some(CarryOn), "carry_on"),
    ] {
        let mut run = running(SitePolicy {
            on_mismatch: site,
            ..puts_away_at(port)
        });
        declare(&mut run.core, of_type, false);
        picks_and_reads(&mut run, None);
        let row = run.core.held_missions().remove(0);
        let case = format!("{site:?} {port:?} {of_type:?}");
        assert_eq!(row.on_mismatch.as_deref(), Some(says), "{case}");
        let mission = run.mission();
        let entered = run.core.confirm_payload_id(mission, "C-2", Some("kim"));
        entered.expect("taken");
        run.tick();
        assert_eq!(is_put_away(&run), says == "put_away", "{case}");
        let waits = !run.core.held().is_empty();
        assert_eq!(waits, says == "wait", "{case}");
        if waits {
            let row = run.core.held_missions().remove(0);
            assert_eq!(row.on_mismatch, None, "it waits for no identifier");
        }
    }
}

/// Where another payload is carried on, the row says so only as long as the identifier is all
/// that the robot waits for.
#[test]
fn a_row_says_that_another_payload_goes_on_only_where_it_does() {
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Beside {
        Nothing,
        Failure,
        Withdrawal,
        RefusedWithdrawal,
        RefusedWithdrawalAnswered,
    }
    for (beside, says) in [
        (Beside::Nothing, Some("carry_on")),
        (Beside::Failure, None),
        (Beside::Withdrawal, None),
        (Beside::RefusedWithdrawal, None),
        (Beside::RefusedWithdrawalAnswered, Some("carry_on")),
    ] {
        let mut run = running(SitePolicy {
            on_mismatch: OnMismatch::CarryOn,
            on_cancel: if beside == Beside::Withdrawal {
                LadenCancel::AcceptHold
            } else {
                LadenCancel::RefuseWait
            },
            ..SitePolicy::default()
        });
        let pick = on_the_pick(&mut run);
        run.does_it();
        if beside == Beside::Failure {
            run.tick();
            let drive = run.on.take().expect("driving on").0;
            run.fails(drive, "blocked", None);
            run.tick();
        }
        run.reads = Some(reading(pick, None));
        run.tick();
        match beside {
            Beside::Nothing | Beside::Failure => {}
            Beside::Withdrawal | Beside::RefusedWithdrawal => {
                run.withdraw("m-1");
            }
            Beside::RefusedWithdrawalAnswered => {
                run.withdraw("m-1");
                sends_to(&mut run, "P-DST");
            }
        }
        let row = run.core.held_missions().remove(0);
        assert_eq!(row.waits_for.as_deref(), Some("payload_id"), "{beside:?}");
        assert_eq!(row.on_mismatch.as_deref(), says, "{beside:?}");
        let mission = run.mission();
        let entered = run.core.confirm_payload_id(mission, "C-2", Some("kim"));
        assert_eq!(
            entered.expect("taken").went_on,
            says.is_some(),
            "{beside:?}"
        );
    }
}

// ── One nobody could read, carried on ───────────────────────────────────

/// It goes where its order says and the order is done, told to be unread. The alarm says so
/// at the grade that asks for nobody, for as long as the payload is aboard, and no line is
/// made of a payload nobody knows.
#[test]
fn a_type_that_carries_unread_payloads_does_not_stop_for_one() {
    for no_reading_came in [false, true] {
        let mut run = running(SitePolicy::default());
        declare(&mut run.core, None, true);
        run.reads_labels = no_reading_came;
        if no_reading_came {
            on_the_pick(&mut run);
            run.does_it();
            run.tick();
        } else {
            picks_and_reads(&mut run, None);
        }
        assert!(run.core.held().is_empty(), "{:?}", run.core.held());
        run.tick();
        let stands = grade(&run, PAYLOAD_ID_UNREAD_CODE);
        assert_eq!(stands, Some(AlarmGrade::Caution));
        let told = variant(&run, PAYLOAD_ID_UNREAD_CODE);
        assert_eq!(told.as_deref(), Some("carried_on"));

        let end = run.runs_to_its_end();
        assert_eq!(
            (end.state, end.end_reason),
            (HostOrderState::Completed, None)
        );
        let unreadable = identity(NAMED, None, HostIdentityState::Unreadable);
        assert_eq!(end.payload_identity, unreadable);
        run.tick();
        assert_eq!(standing(&run, PAYLOAD_ID_UNREAD_CODE), None);
        let input = run.input();
        let rows = run.core.order_ledger_rows(&[input]);
        assert!(rows[0].moves.is_empty(), "{:?}", rows[0].moves);
    }
}

/// Only one nobody could read: one read to be another stops as before.
#[test]
fn a_type_that_carries_unread_payloads_stops_for_a_wrong_one() {
    let mut run = running(SitePolicy::default());
    declare(&mut run.core, None, true);
    picks_and_reads(&mut run, WRONG);
    assert_eq!(hold(&run).cause, EndReason::PayloadMismatch);
    let stands = grade(&run, PAYLOAD_ID_MISMATCH_CODE);
    assert_eq!(stands, Some(AlarmGrade::Warning));
}

/// Held for its identifier by then, a robot waits for a person whatever the type says since,
/// and its alarm calls one.
#[test]
fn a_hold_for_an_identifier_stands_whatever_the_type_says_since() {
    let mut run = running(SitePolicy::default());
    picks_and_reads(&mut run, None);
    run.stands_held_at_the_wait_node();
    declare(&mut run.core, None, true);
    run.tick();
    assert!(hold(&run).unread);
    let stands = grade(&run, PAYLOAD_ID_UNREAD_CODE);
    assert_eq!(stands, Some(AlarmGrade::Warning));
    assert_eq!(variant(&run, PAYLOAD_ID_UNREAD_CODE), None);
}
