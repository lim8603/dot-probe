//! The lines about payload instances against a real ledger (ADR-115): written with the
//! order whose work made them or not at all, listed until the Solution takes them, and
//! told once however often the fleet comes to them again.
//!
//! Gated like `ledger_schema.rs`: `TEST_FLEET_DATABASE_URL` (a `_test` database) or
//! skip, and `PROBE_REQUIRE_DB` turns a skip into a failure. Orders use external ids
//! under `t-moves-`.

#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

mod common;

use probe_fleet_server::fleet_core::OrderLedgerRow;
use probe_fleet_server::host_queue::QueuedHost;
use probe_fleet_server::ledger::{Intake, Ledger};
use probe_fleet_server::order::{OrderSource, OrderState};
use probe_fleet_server::payload_moves::{MoveKind, MovePlace, PayloadMove};
use probe_fleet_server::serve::FleetGrpc;
use probe_fleet_server::{ledger_outbox, ledger_retention};
use probe_host_interface::HostSystem;
use probe_proto::fleet::fleet_service_server::FleetService as _;
use probe_proto::fleet::{ListPayloadMovesRequest, ListPayloadMovesResponse};
use tokio::sync::{Mutex, MutexGuard};
use tonic::{Code, Request, Status};
use uuid::Uuid;

use common::db::clean_ledger;
use common::ledger::{external_id, wait_until};

const PREFIX: &str = "t-moves-";
/// The listing holds every line there is, so the tests run one at a time.
static SERIAL: Mutex<()> = Mutex::const_new(());

/// The test ledger with no line in it.
async fn ledger() -> Option<(MutexGuard<'static, ()>, Ledger)> {
    let serial = SERIAL.lock().await;
    let (_, ledger) = clean_ledger(PREFIX).await?;
    sqlx::query("DELETE FROM ledger.payload_moves")
        .execute(ledger.pool())
        .await
        .unwrap();
    Some((serial, ledger))
}

fn queue() -> QueuedHost {
    QueuedHost::new("order-sim", HostSystem::Simulator)
}

fn line(kind: MoveKind, place: MovePlace, at_ms: u64) -> PayloadMove {
    PayloadMove {
        id: kind.line_of(Uuid::new_v4()),
        payload_id: "TOTE-7".to_owned(),
        payload_type: Some("tote".to_owned()),
        kind,
        place,
        robot_id: Some(Uuid::new_v4()),
        solution_id: Some("sol-1".to_owned()),
        at_ms,
        counts: kind == MoveKind::PutDown,
    }
}

fn put_down(at_ms: u64) -> PayloadMove {
    line(MoveKind::PutDown, MovePlace::Port("P-1".to_owned()), at_ms)
}

/// `order_id`'s row in its `turn`th state, with the `moves` its work has made.
fn row(order_id: Uuid, turn: u32, moves: &[PayloadMove]) -> OrderLedgerRow {
    OrderLedgerRow {
        order_id,
        external_id: external_id(PREFIX),
        source: OrderSource::OrderSimulator,
        state: OrderState::Processing,
        cancel_kind: None,
        record: serde_json::json!({ "turn": turn }),
        missions: serde_json::json!([]),
        bindings: serde_json::json!({}),
        moves: moves.to_vec(),
    }
}

async fn written(outbox: &ledger_outbox::OutboxHandle) {
    wait_until("the ledger to hold the tick", || outbox.keeps_up()).await;
}

async fn ask(grpc: &FleetGrpc, taken: &[String]) -> Result<ListPayloadMovesResponse, Status> {
    let request = ListPayloadMovesRequest {
        envelope: None,
        taken: taken.to_vec(),
    };
    let answer = grpc.list_payload_moves(Request::new(request)).await;
    answer.map(tonic::Response::into_inner)
}

fn grpc(intake: Intake) -> FleetGrpc {
    FleetGrpc::new(tokio::sync::mpsc::channel(1).0, None).with_counters(intake)
}

fn ids(answer: &ListPayloadMovesResponse) -> Vec<String> {
    answer.moves.iter().map(|line| line.id.clone()).collect()
}

/// The lines an order's row brings are listed as they were made, and are gone once they
/// are named. Told again by the same fleet or by one started since, a line comes back
/// under its own id at most.
#[tokio::test]
async fn lines_are_written_with_their_order_and_listed_until_taken() {
    let Some((_serial, ledger)) = ledger().await else {
        return;
    };
    let grpc = grpc(Intake::Ledger(ledger.clone()));
    let order = Uuid::new_v4();
    let loaded = PayloadMove {
        place: MovePlace::Robot(Uuid::new_v4()),
        ..line(
            MoveKind::Loaded,
            MovePlace::Unknown(None),
            1_765_000_000_000,
        )
    };
    let dropped = put_down(1_765_000_000_500);
    let (_port, mut outbox) = ledger_outbox::spawn(&ledger, queue());
    outbox.offer(vec![row(order, 1, std::slice::from_ref(&loaded))]);
    let both = [loaded.clone(), dropped.clone()];
    outbox.offer(vec![row(order, 2, &both)]);
    written(&outbox).await;

    let answer = ask(&grpc, &[]).await.unwrap();
    assert_eq!(
        ids(&answer),
        [loaded.id.to_string(), dropped.id.to_string()]
    );
    assert!(!answer.more);
    let told = &answer.moves[1];
    assert_eq!(told.payload_id, "TOTE-7");
    assert_eq!(told.payload_type, "tote");
    assert_eq!(told.kind, "put_down");
    assert_eq!((&*told.place_kind, &*told.place_id), ("port", "P-1"));
    assert_eq!(told.robot_id, dropped.robot_id.unwrap().to_string());
    assert_eq!(told.order_id, order.to_string());
    assert_eq!(told.solution_id, "sol-1");
    assert_eq!(told.at_ms, 1_765_000_000_500);
    assert!(told.counts && !answer.moves[0].counts);

    let nobodys = Uuid::new_v4().to_string();
    let answer = ask(&grpc, &[loaded.id.to_string(), nobodys]).await.unwrap();
    assert_eq!(ids(&answer), [dropped.id.to_string()]);
    let answer = ask(&grpc, &ids(&answer)).await.unwrap();
    assert!(answer.moves.is_empty());

    // The same run does not tell them again with the order's next change.
    outbox.offer(vec![row(order, 3, &both)]);
    written(&outbox).await;
    assert!(ask(&grpc, &[]).await.unwrap().moves.is_empty());

    // One started since does, under the same ids, each once.
    let (_port, mut again) = ledger_outbox::spawn(&ledger, queue());
    again.offer(vec![row(order, 4, &both)]);
    again.offer(vec![row(order, 5, &both)]);
    written(&again).await;
    let answer = ask(&grpc, &[]).await.unwrap();
    assert_eq!(
        ids(&answer),
        [loaded.id.to_string(), dropped.id.to_string()]
    );
}

/// Several ticks that commit together keep every line of each.
#[tokio::test]
async fn ticks_written_in_one_go_lose_no_line() {
    let Some((_serial, ledger)) = ledger().await else {
        return;
    };
    let (reached, held) = tokio::sync::watch::channel(None);
    let (_port, mut outbox) = ledger_outbox::spawn_when_connected(held, queue());
    let order = Uuid::new_v4();
    let lines: Vec<PayloadMove> = (1..=4).map(put_down).collect();
    for told in 1..=lines.len() {
        let turn = u32::try_from(told).unwrap();
        outbox.offer(vec![row(order, turn, &lines[..told])]);
    }
    reached.send(Some(ledger.clone())).unwrap();
    written(&outbox).await;
    let (kept, _) = ledger.take_and_list_payload_moves(&[], 10).await.unwrap();
    let kept: Vec<Uuid> = kept.iter().map(|line| line.id).collect();
    assert_eq!(kept, lines.iter().map(|line| line.id).collect::<Vec<_>>());
}

/// A row the ledger refuses keeps its lines out with it, and another order's go in.
#[tokio::test]
async fn an_order_the_ledger_refuses_leaves_no_line() {
    let Some((_serial, ledger)) = ledger().await else {
        return;
    };
    let (_port, mut outbox) = ledger_outbox::spawn(&ledger, queue());
    let (refused, taken) = (put_down(1), put_down(2));
    let held = row(Uuid::new_v4(), 1, &[]);
    outbox.offer(vec![held.clone()]);
    written(&outbox).await;
    let mut bad = row(Uuid::new_v4(), 1, std::slice::from_ref(&refused));
    // An upstream has one order of a name.
    bad.external_id = held.external_id;
    let good = row(Uuid::new_v4(), 1, std::slice::from_ref(&taken));
    let good_order = good.order_id;
    outbox.offer(vec![bad, good]);
    wait_until("the other order to be written", || outbox.holds(good_order)).await;
    let (kept, _) = ledger.take_and_list_payload_moves(&[], 10).await.unwrap();
    let kept: Vec<Uuid> = kept.iter().map(|line| line.id).collect();
    assert_eq!(kept, [taken.id]);
}

/// A NUL is no text to the database: the words a person gave for a place, and the names a
/// robot gives its slots, are written without it wherever they are kept.
#[tokio::test]
async fn a_nul_in_a_place_or_a_slot_holds_nothing_back() {
    use probe_host_interface::{
        HostEndReason, HostInterfacePort as _, HostOrderState, HostPayloadLocation,
        OrderStatusReport,
    };
    let Some((_serial, ledger)) = ledger().await else {
        return;
    };
    let (mut port, mut outbox) = ledger_outbox::spawn(&ledger, queue());
    let words = "RACK\0-1".to_owned();
    let mut settled = line(
        MoveKind::Settled,
        MovePlace::Unknown(Some(words.clone())),
        1,
    );
    settled.payload_type = Some("to\0te".to_owned());
    let order = row(Uuid::new_v4(), 1, std::slice::from_ref(&settled));
    port.report_status(
        &OrderStatusReport::new(
            &order.external_id,
            order.order_id,
            HostOrderState::Failed,
            1,
        )
        .with_ending(
            Some(HostEndReason::TaskFailed),
            Some(HostPayloadLocation::Named { place: words }),
        ),
    )
    .unwrap();
    let robot = Uuid::new_v4();
    outbox.payload(ledger_outbox::PayloadRow {
        robot_id: robot,
        aboard: true,
        slots: vec![probe_fleet_server::fleet_core::SlotMark {
            slot: Some("le\0ft".to_owned()),
            aboard: true,
            payload_type: Some("to\0te".to_owned()),
            payload_id: None,
        }],
        order_id: Some(order.order_id),
        actor: None,
        of_slots: false,
        done: None,
    });
    let order_id = order.order_id;
    outbox.offer(vec![order]);
    written(&outbox).await;

    let (kept, _) = ledger.take_and_list_payload_moves(&[], 10).await.unwrap();
    assert_eq!(kept[0].place_id.as_deref(), Some("RACK-1"));
    assert_eq!(kept[0].payload_type.as_deref(), Some("tote"));
    let place: Option<String> = sqlx::query_scalar(
        "SELECT payload_location->>'place' FROM ledger.orders WHERE order_id = $1",
    )
    .bind(order_id)
    .fetch_one(ledger.pool())
    .await
    .unwrap();
    assert_eq!(place.as_deref(), Some("RACK-1"));
    let slots = ledger.slot_payloads().await.unwrap();
    let slot = slots.iter().find(|row| row.robot_id == robot).unwrap();
    assert_eq!(slot.slot.as_deref(), Some("left"));
    assert_eq!(slot.payload_type.as_deref(), Some("tote"));
}

/// A line that an earlier build kept with the blanks around its payload's identifier goes to
/// the Solution without them: by them it would name no payload the Solution has.
#[tokio::test]
async fn a_line_kept_with_blanks_names_its_payload_without_them() {
    let Some((_serial, ledger)) = ledger().await else {
        return;
    };
    sqlx::query(
        "INSERT INTO ledger.payload_moves (id, payload_id, kind, place_kind, order_id, at, counts) \
         VALUES ($1, ' C-1 ', 'put_down', 'port', $1, now(), true)",
    )
    .bind(Uuid::new_v4())
    .execute(ledger.pool())
    .await
    .unwrap();
    let answer = ask(&grpc(Intake::Ledger(ledger)), &[]).await.unwrap();
    assert_eq!(answer.moves[0].payload_id, "C-1");
}

/// A slot's payload that an earlier build named with the blanks around it is read back
/// without them: a robot reads its label so.
#[tokio::test]
async fn a_slots_payload_is_read_back_without_the_blanks_around_it() {
    let Some((_serial, ledger)) = ledger().await else {
        return;
    };
    let (_port, mut outbox) = ledger_outbox::spawn(&ledger, queue());
    let robot = Uuid::new_v4();
    outbox.payload(ledger_outbox::PayloadRow {
        robot_id: robot,
        aboard: true,
        slots: vec![probe_fleet_server::fleet_core::SlotMark {
            slot: Some("left".to_owned()),
            aboard: true,
            payload_type: None,
            payload_id: Some(" C-1 ".to_owned()),
        }],
        order_id: None,
        actor: None,
        of_slots: false,
        done: None,
    });
    outbox.offer(Vec::new());
    written(&outbox).await;
    let slots = ledger.slot_payloads().await.unwrap();
    let slot = slots.iter().find(|row| row.robot_id == robot).unwrap();
    assert_eq!(slot.payload_id.as_deref(), Some("C-1"));
}

/// The oldest come first, a page at a time.
#[tokio::test]
async fn more_lines_than_a_page_are_read_page_by_page() {
    let Some((_serial, ledger)) = ledger().await else {
        return;
    };
    // Later lines carry an earlier clock: what was written first comes first.
    let lines: Vec<PayloadMove> = (0..5).map(|n| put_down(10_000 - n)).collect();
    let (_port, mut outbox) = ledger_outbox::spawn(&ledger, queue());
    outbox.offer(vec![row(Uuid::new_v4(), 1, &lines)]);
    written(&outbox).await;
    let mut read = Vec::new();
    let mut named: Vec<Uuid> = Vec::new();
    loop {
        let (page, more) = ledger.take_and_list_payload_moves(&named, 2).await.unwrap();
        named = page.iter().map(|line| line.id).collect();
        read.extend(named.clone());
        if !more {
            break;
        }
    }
    assert_eq!(read, lines.iter().map(|line| line.id).collect::<Vec<_>>());
}

#[tokio::test]
async fn a_fleet_with_no_ledger_and_a_bad_id_are_answered() {
    let volatile = ask(&grpc(Intake::Volatile), &[]).await.unwrap();
    assert!(volatile.moves.is_empty() && !volatile.more);
    let unavailable = ask(&grpc(Intake::Unavailable), &[]).await.unwrap_err();
    assert_eq!(unavailable.code(), Code::Unavailable);
    let bad = ask(&grpc(Intake::Volatile), &["seven".to_owned()]).await;
    assert_eq!(bad.unwrap_err().code(), Code::InvalidArgument);
}

/// A line nobody takes is kept for as long as a finished order, and no longer.
#[tokio::test]
async fn a_line_nobody_takes_goes_with_the_retention_period() {
    let Some((_serial, ledger)) = ledger().await else {
        return;
    };
    let ledger = ledger.with_retention_days(30);
    let (old, young) = (put_down(1), put_down(2));
    let (_port, mut outbox) = ledger_outbox::spawn(&ledger, queue());
    outbox.offer(vec![row(Uuid::new_v4(), 1, &[old.clone(), young.clone()])]);
    written(&outbox).await;
    for (id, days) in [(old.id, 31), (young.id, 29)] {
        sqlx::query(
            "UPDATE ledger.payload_moves \
                SET recorded_at = now() - make_interval(days => $2) WHERE id = $1",
        )
        .bind(id)
        .bind(days)
        .execute(ledger.pool())
        .await
        .unwrap();
    }
    ledger_retention::prune(&ledger, &queue()).await.unwrap();
    let (kept, _) = ledger.take_and_list_payload_moves(&[], 10).await.unwrap();
    let kept: Vec<Uuid> = kept.iter().map(|line| line.id).collect();
    assert_eq!(kept, [young.id]);
}
