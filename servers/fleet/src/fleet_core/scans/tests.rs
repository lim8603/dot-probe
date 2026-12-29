//! What a pick is asked to read, and what becomes of the reading: kept once on its
//! mission, compared with the id the order names and told to the upstream.

use std::collections::BTreeMap;

use probe_fleet_interface::equipment::{HandshakeCause, PayloadHolder, TransferPhase};
use probe_fleet_interface::handover::features::PAYLOAD_SCAN;
use probe_fleet_interface::{
    CONTRACT_VERSION, RobotTaskEvent, ScanMoment, ScanReport, ScanRequest, ScanSource, TaskSpec,
    capability,
};
use probe_host_interface::{
    HostIdentityState, HostOrder, HostOrderState, HostOrderStep, HostPayloadIdentity, HostStepKind,
    HostSystem, OrderStatusReport,
};
use uuid::Uuid;

use super::super::tests::{
    core_with_world, handed_over, handshake_report, loader, through_the_ledger,
};
use super::super::{DispatchIntent, ExceptionReport, FleetCore, RobotInput, SitePolicy};
use crate::host_queue::QueuedHost;
use crate::mission::Mission;
use crate::order::OrderState;
use crate::payload_fit::{DeclaredPayload, PayloadFacts};
use crate::site_policy::OnMismatch;

/// Facts declaring `pallet`, read by `scan_by`.
fn facts(scan_by: Option<ScanSource>) -> PayloadFacts {
    let pallet = DeclaredPayload {
        scan_by,
        ..DeclaredPayload::default()
    };
    PayloadFacts {
        declared: Some(BTreeMap::from([("pallet".to_owned(), pallet)])),
        ..PayloadFacts::default()
    }
}

/// A core on the line world that hears of holds and reads `pallet` by barcode.
fn reading() -> (FleetCore, QueuedHost) {
    let mut core = core_with_world();
    core.set_site_policy(SitePolicy {
        exception_report: ExceptionReport::Notify,
        ..SitePolicy::default()
    });
    core.set_payload_facts(facts(Some(ScanSource::Barcode)));
    let host = QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    (core, host)
}

/// A pick at M and a drop at B of a pallet, naming `payload_id`.
fn submit(host: &QueuedHost, payload_id: Option<&str>) {
    let mut order =
        HostOrder::new("MES-S", "M", "B", "pallet").with_payload_id(payload_id.map(str::to_owned));
    order.steps = vec![
        HostOrderStep::new(HostStepKind::Pick, "M"),
        HostOrderStep::new(HostStepKind::Drop, "B"),
    ];
    host.submit(order);
}

/// A loader at `x` whose software names `features`.
fn robot(robot_id: Uuid, x: f64, features: &[&str]) -> RobotInput {
    let fitted = [capability::NAVIGATION, capability::LOAD_HANDLING];
    let mut input = handed_over(loader(robot_id, x), CONTRACT_VERSION, &fitted);
    if let Some(announce) = input.handover.announce.as_mut() {
        announce.software_features = features.iter().map(|f| (*f).to_owned()).collect();
    }
    input
}

fn reader(robot_id: Uuid, x: f64) -> RobotInput {
    robot(robot_id, x, &[PAYLOAD_SCAN])
}

fn tick(core: &mut FleetCore, input: RobotInput) -> Vec<DispatchIntent> {
    let decision = core.begin_tick(&[input]);
    for d in &decision.dispatches {
        core.confirm_dispatch(d.task_uuid, d.robot_id);
    }
    core.finish_tick();
    decision.dispatches
}

fn done(mut input: RobotInput, task: Uuid) -> RobotInput {
    let robot_id = input.robot_id;
    input.task_events.push(RobotTaskEvent::TaskStarted {
        robot_id,
        task_id: task,
    });
    input.task_events.push(RobotTaskEvent::TaskCompleted {
        robot_id,
        task_id: task,
    });
    input
}

/// Runs the order until its pick is sent to `robot`: the pick's dispatch.
fn pick_sent(core: &mut FleetCore, robot_id: Uuid, features: &[&str]) -> TaskSpec {
    let mut completed = None;
    for _ in 0..6 {
        let mut input = robot(robot_id, 10.0, features);
        if let Some(task) = completed.take() {
            input = done(input, task);
        }
        for d in tick(core, input) {
            if d.spec.task_type == "pick" {
                return d.spec;
            }
            completed = Some(d.task_uuid);
        }
    }
    panic!("no pick was sent");
}

fn scan(pick: &TaskSpec, id: Option<&str>) -> ScanReport {
    ScanReport {
        task_id: pick.task_id,
        attempt: pick.attempt,
        slot: None,
        id: id.map(str::to_owned),
        source: Some(ScanSource::Barcode),
        tries: 1,
        moment: ScanMoment::Seated,
    }
}

fn identity(
    expected: Option<&str>,
    scanned: Option<&str>,
    state: Option<HostIdentityState>,
) -> HostPayloadIdentity {
    HostPayloadIdentity {
        expected: expected.map(str::to_owned),
        scanned: scanned.map(str::to_owned),
        state,
    }
}

fn last(host: &QueuedHost) -> OrderStatusReport {
    host.status_of("MES-S").expect("a report")
}

/// Every report heard from now on.
fn heard(updates: &mut tokio::sync::broadcast::Receiver<crate::host_queue::Published>) -> usize {
    std::iter::from_fn(|| updates.try_recv().ok()).count()
}

fn scans_kept(core: &FleetCore) -> Vec<Option<String>> {
    core.missions()
        .iter()
        .flat_map(Mission::scans)
        .map(|s| s.report.id.clone())
        .collect()
}

/// The robot reads only, the type is read and the work is a pick: all three, or
/// the dispatch asks for nothing.
#[test]
fn a_pick_asks_for_a_reading_only_where_the_robot_reads_and_the_type_is_read() {
    let asked = |scan_by, features: &[&str]| {
        let (mut core, host) = reading();
        core.set_payload_facts(facts(scan_by));
        submit(&host, Some("C-1"));
        pick_sent(&mut core, Uuid::new_v4(), features).scan
    };
    assert_eq!(
        asked(Some(ScanSource::Barcode), &[PAYLOAD_SCAN]),
        Some(ScanRequest {
            sources: vec![ScanSource::Barcode],
            tries: 3,
        })
    );
    assert_eq!(asked(Some(ScanSource::Barcode), &[]), None, "no feature");
    assert_eq!(asked(None, &[PAYLOAD_SCAN]), None, "a type not read");

    let (mut core, host) = reading();
    core.set_payload_facts(PayloadFacts {
        declared: Some(BTreeMap::new()),
        ..PayloadFacts::default()
    });
    submit(&host, None);
    core.begin_tick(&[reader(Uuid::new_v4(), 10.0)]);
    core.finish_tick();
    assert_eq!(last(&host).state, HostOrderState::Rejected, "not declared");
}

/// A robot is never told which id to expect, a drive asks for nothing and neither
/// does a drop.
#[test]
fn only_the_pick_asks_and_it_names_no_expected_id() {
    let (mut core, host) = reading();
    submit(&host, Some("C-SECRET"));
    let carrier = Uuid::new_v4();
    let mut completed = None;
    let mut read = None;
    let mut asked = Vec::new();
    for _ in 0..10 {
        let mut input = reader(carrier, 10.0);
        if let Some(task) = completed.take() {
            input = done(input, task);
        }
        input.last_scan.clone_from(&read);
        for d in tick(&mut core, input) {
            completed = Some(d.task_uuid);
            read = (d.spec.scan.is_some()).then(|| scan(&d.spec, Some("C-SECRET")));
            asked.push((d.spec.task_type.clone(), d.spec.scan.is_some()));
            let sent = serde_json::to_string(&d.spec).unwrap();
            assert!(!sent.contains("C-SECRET"), "{sent}");
        }
    }
    assert!(asked.contains(&("drop".to_owned(), false)), "{asked:?}");
    let asking: Vec<_> = asked.iter().filter(|(_, asks)| *asks).collect();
    assert_eq!(asking.len(), 1, "{asked:?}");
    assert_eq!(asking[0].0, "pick");
}

#[test]
fn a_reading_is_compared_with_the_id_the_order_names() {
    use HostIdentityState::{Match, Mismatch, NotScanned, Unreadable};
    let cases = [
        (Some("C-1"), Some("C-1"), Some(Match)),
        (Some("C-1"), Some("C-2"), Some(Mismatch)),
        (Some("C-1"), None, Some(Unreadable)),
        // Nothing to compare with: the reading is told, and no judgement.
        (None, Some("C-9"), None),
        (None, None, Some(Unreadable)),
    ];
    for (expected, read, state) in cases {
        let (mut core, host) = reading();
        submit(&host, expected);
        let carrier = Uuid::new_v4();
        let pick = pick_sent(&mut core, carrier, &[PAYLOAD_SCAN]);
        let before = expected.map(|id| identity(Some(id), None, Some(NotScanned)));
        assert_eq!(last(&host).payload_identity, before, "before the reading");

        let mut input = reader(carrier, 10.0);
        input.last_scan = Some(scan(&pick, read));
        tick(&mut core, input);

        let told = last(&host);
        assert_eq!(told.state, HostOrderState::Processing);
        assert_eq!(
            told.payload_identity,
            Some(identity(expected, read, state)),
            "{expected:?} read as {read:?}"
        );
        assert_eq!(scans_kept(&core), vec![read.map(str::to_owned)]);
    }
}

/// The frames repeat a reading until the robot's next dispatch, and a second one of
/// the same try says nothing new.
#[test]
fn a_reading_is_taken_once_per_task_and_try() {
    let (mut core, host) = reading();
    submit(&host, Some("C-1"));
    let carrier = Uuid::new_v4();
    let pick = pick_sent(&mut core, carrier, &[PAYLOAD_SCAN]);
    let with = |id| {
        let mut input = reader(carrier, 10.0);
        input.last_scan = Some(scan(&pick, Some(id)));
        input
    };
    let mut updates = host.subscribe_status();
    tick(&mut core, with("C-1"));
    assert_eq!(heard(&mut updates), 1);
    tick(&mut core, with("C-1"));
    tick(&mut core, with("C-OTHER"));
    assert_eq!(heard(&mut updates), 0);
    assert_eq!(scans_kept(&core), vec![Some("C-1".to_owned())]);

    // A later try reads anew, in place of the earlier one.
    let mut again = scan(&pick, Some("C-2"));
    again.attempt += 1;
    let mut input = reader(carrier, 10.0);
    input.last_scan = Some(again);
    tick(&mut core, input);
    assert_eq!(scans_kept(&core), vec![Some("C-2".to_owned())]);
}

#[test]
fn a_reading_of_a_task_the_fleet_does_not_hold_is_dropped() {
    let (mut core, host) = reading();
    submit(&host, Some("C-1"));
    let carrier = Uuid::new_v4();
    let pick = pick_sent(&mut core, carrier, &[PAYLOAD_SCAN]);
    let mut stray = scan(&pick, Some("C-1"));
    stray.task_id = Uuid::new_v4();
    let mut updates = host.subscribe_status();
    for _ in 0..2 {
        let mut input = reader(carrier, 10.0);
        input.last_scan = Some(stray.clone());
        tick(&mut core, input);
    }
    assert_eq!(heard(&mut updates), 0);
    assert!(scans_kept(&core).is_empty());
}

/// The reading that comes with the pick's end is in the report that ends the order.
#[test]
fn the_report_that_ends_an_order_says_what_was_read() {
    let (mut core, host) = reading();
    core.set_site_policy(SitePolicy {
        on_mismatch: OnMismatch::CarryOn,
        ..SitePolicy::default()
    });
    submit(&host, Some("C-1"));
    let carrier = Uuid::new_v4();
    let pick = pick_sent(&mut core, carrier, &[PAYLOAD_SCAN]);
    let mut input = done(reader(carrier, 10.0), pick.task_id);
    input.last_scan = Some(scan(&pick, Some("C-2")));
    let mut completed = tick(&mut core, input).first().map(|d| d.task_uuid);
    for _ in 0..6 {
        let mut input = reader(carrier, 20.0);
        if let Some(task) = completed.take() {
            input = done(input, task);
        }
        completed = tick(&mut core, input).first().map(|d| d.task_uuid);
    }
    let told = last(&host);
    assert_eq!(told.state, HostOrderState::Completed);
    let wrong = identity(Some("C-1"), Some("C-2"), Some(HostIdentityState::Mismatch));
    assert_eq!(
        told.payload_identity,
        Some(wrong.clone()),
        "carried on as the site says, the wrong payload completes its order"
    );
    let record = core.orders()[0].clone();
    assert_eq!(core.live_payload_identity(&record), Some(wrong));
    let other = FleetCore::live_payload_identity(&reading().0, &record);
    assert_eq!(
        other, None,
        "its missions gone, nothing is said of a reading"
    );
    assert_eq!(core.orders()[0].order().state(), OrderState::Completed);
}

/// A held order says it too, and a reading that comes while it is held is told with
/// the hold as it stands.
#[test]
fn a_held_order_says_what_was_read() {
    let (mut core, host) = reading();
    submit(&host, Some("C-1"));
    let carrier = Uuid::new_v4();
    let pick = pick_sent(&mut core, carrier, &[PAYLOAD_SCAN]);
    let failed = handshake_report(TransferPhase::After, PayloadHolder::Robot);
    assert_ne!(failed.cause, Some(HandshakeCause::NoSignal));
    let mut input = reader(carrier, 10.0);
    input.task_events = vec![RobotTaskEvent::TaskFailed {
        door: None,
        robot_id: carrier,
        task_id: pick.task_id,
        error: "handshake".into(),
        handshake: Some(failed),
        attempt: pick.attempt,
    }];
    tick(&mut core, input);
    assert_eq!(last(&host).state, HostOrderState::Exception);
    assert_eq!(
        last(&host).payload_identity,
        Some(identity(
            Some("C-1"),
            None,
            Some(HostIdentityState::NotScanned)
        ))
    );
    let held = last(&host);

    let mut input = reader(carrier, 10.0);
    input.last_scan = Some(scan(&pick, Some("C-1")));
    tick(&mut core, input);
    let told = last(&host);
    assert_eq!(told.state, HostOrderState::Exception);
    assert_eq!(told.end_reason, held.end_reason);
    assert_eq!(told.payload_location, held.payload_location);
    assert_eq!(
        told.payload_identity,
        Some(identity(
            Some("C-1"),
            Some("C-1"),
            Some(HostIdentityState::Match)
        ))
    );
}

/// The id and the reading are in the order's ledger rows, so the fleet that takes
/// them back reports them and takes no reading twice.
#[test]
fn the_id_and_the_reading_outlive_a_restart() {
    let (mut before, host) = reading();
    submit(&host, Some("C-1"));
    let carrier = Uuid::new_v4();
    let pick = pick_sent(&mut before, carrier, &[PAYLOAD_SCAN]);
    let mut input = done(reader(carrier, 10.0), pick.task_id);
    input.last_scan = Some(scan(&pick, Some("C-1")));
    let on_its_way = tick(&mut before, input)[0].task_uuid;

    let (mut core, host) = reading();
    core.restore(through_the_ledger(&before, &[]));
    let record = &core.orders()[0];
    assert_eq!(record.order().spec().payload_id.as_deref(), Some("C-1"));
    assert_eq!(scans_kept(&core), vec![Some("C-1".to_owned())]);

    let mut updates = host.subscribe_status();
    let mut input = reader(carrier, 10.0);
    input.last_scan = Some(scan(&pick, Some("C-1")));
    tick(&mut core, input);
    let mut completed = Some(on_its_way);
    for _ in 0..6 {
        let mut input = reader(carrier, 20.0);
        if let Some(task) = completed.take() {
            input = done(input, task);
        }
        completed = tick(&mut core, input).first().map(|d| d.task_uuid);
    }
    let told = last(&host);
    assert_eq!(told.state, HostOrderState::Completed);
    assert_eq!(
        told.payload_identity,
        Some(identity(
            Some("C-1"),
            Some("C-1"),
            Some(HostIdentityState::Match)
        ))
    );
    let all: Vec<_> = std::iter::from_fn(|| updates.try_recv().ok()).collect();
    assert!(
        all.iter()
            .all(|p| p.report.state != HostOrderState::Processing
                || p.report.payload_identity.is_some()),
        "{all:?}"
    );
}

/// Rows and reports written before the fields existed read back without them.
#[test]
fn what_was_written_before_reads_without_the_new_fields() {
    let (mut core, host) = reading();
    submit(&host, None);
    let carrier = Uuid::new_v4();
    pick_sent(&mut core, carrier, &[]);
    let row = &core.order_ledger_rows(&[])[0];
    let record = row.record.to_string();
    let missions = row.missions.to_string();
    assert!(!record.contains("payload_id"), "{record}");
    assert!(!missions.contains("scans"), "{missions}");
    let (mut back, _) = reading();
    back.restore(through_the_ledger(&core, &[]));
    assert_eq!(back.orders()[0].order().spec().payload_id, None);
    assert!(scans_kept(&back).is_empty());
    let report = serde_json::to_string(&last(&host)).unwrap();
    assert!(!report.contains("payload_identity"), "{report}");
    let read: OrderStatusReport = serde_json::from_str(&report).unwrap();
    assert_eq!(read.payload_identity, None);
}
