//! The active lease of a redundant pair against a real ledger:
//! two runs on one ledger never both hold it, whatever the database's clock does.
//!
//! Gated like `ledger_schema.rs`: `TEST_FLEET_DATABASE_URL` (a `_test`
//! database) or skip, and `PROBE_REQUIRE_DB` turns a skip into a failure. The
//! lease is one row, so the tests here run one at a time and start by clearing it.

#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

mod common;

use std::time::Duration;

use probe_fleet_server::fleet_settings;
use probe_fleet_server::host_queue::QueuedHost;
use probe_fleet_server::lease::{self, HeldLease, LeaseLost, LeaseTerms, LoopBeat};
use probe_fleet_server::ledger::{Admission, Ledger, NOT_THE_HOLDER, Withdrawal};
use probe_fleet_server::ledger_restore;
use probe_host_interface::{HostOrderState, HostSystem, OrderStatusReport};
use tokio::sync::Mutex;
use tokio::time::Instant;
use uuid::Uuid;

use common::db::database_url;

static SERIAL: Mutex<()> = Mutex::const_new(());

/// A ledger with no lease row: no run has ever held the lease.
async fn clean_ledger() -> Option<Ledger> {
    let ledger = Ledger::connect(&database_url()?).await.expect("ledger");
    sqlx::query("DELETE FROM ledger.fleet_lease")
        .execute(ledger.pool())
        .await
        .unwrap();
    Some(ledger)
}

const LONG: Duration = Duration::from_secs(30);

async fn renewals(ledger: &Ledger) -> i64 {
    ledger.lease_holder().await.unwrap().expect("held").renewals
}

#[tokio::test]
async fn one_run_holds_the_lease_until_it_is_released_or_taken_on_a_count_it_read() {
    let _serial = SERIAL.lock().await;
    let Some(ledger) = clean_ledger().await else {
        return;
    };
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());

    assert_eq!(ledger.lease_holder().await.unwrap(), None);
    assert_eq!(
        ledger
            .try_take_lease(a, "host-a", LONG, None)
            .await
            .unwrap(),
        Some(1)
    );
    assert_eq!(
        ledger
            .try_take_lease(b, "host-b", LONG, None)
            .await
            .unwrap(),
        None,
        "someone took it already"
    );
    let read = renewals(&ledger).await;
    assert!(ledger.renew_lease(a, LONG).await.unwrap());
    assert!(!ledger.renew_lease(b, LONG).await.unwrap(), "not b's");
    assert_eq!(
        ledger
            .try_take_lease(b, "host-b", LONG, Some(read))
            .await
            .unwrap(),
        None,
        "a renewed after b read the count"
    );
    let read = renewals(&ledger).await;
    assert_eq!(
        ledger
            .try_take_lease(a, "host-a", LONG, Some(read))
            .await
            .unwrap(),
        Some(1),
        "the holder taking it again keeps its generation"
    );

    ledger.release_lease(b).await.unwrap();
    assert!(
        !ledger.lease_holder().await.unwrap().expect("held").released,
        "b cannot release a's lease"
    );

    ledger.release_lease(a).await.unwrap();
    let let_go = ledger.lease_holder().await.unwrap().expect("held");
    assert!(let_go.released);
    assert_eq!(
        ledger
            .try_take_lease(b, "host-b", LONG, Some(let_go.renewals))
            .await
            .unwrap(),
        Some(2)
    );
    let holder = ledger.lease_holder().await.unwrap().expect("held");
    assert_eq!(
        (
            holder.holder,
            holder.host.as_str(),
            holder.generation,
            holder.released
        ),
        (b, "host-b", 2, false)
    );
    assert!(!ledger.renew_lease(a, LONG).await.unwrap(), "a let it go");
}

#[tokio::test]
async fn of_runs_asking_at_once_exactly_one_takes_the_lease() {
    let _serial = SERIAL.lock().await;
    let Some(ledger) = clean_ledger().await else {
        return;
    };
    ledger
        .try_take_lease(Uuid::new_v4(), "host-x", LONG, None)
        .await
        .unwrap();
    for round in 0..10 {
        let read = renewals(&ledger).await;
        let asks: Vec<_> = (0..4)
            .map(|i| {
                let ledger = ledger.clone();
                tokio::spawn(async move {
                    ledger
                        .try_take_lease(Uuid::new_v4(), &format!("host-{i}"), LONG, Some(read))
                        .await
                        .unwrap()
                })
            })
            .collect();
        let mut won = 0;
        for ask in asks {
            won += usize::from(ask.await.unwrap().is_some());
        }
        assert_eq!(won, 1, "round {round}");
    }
}

/// Terms short enough for a test: renewed every 200 ms, given up 800 ms after
/// the last renewal began.
fn quick_terms() -> LeaseTerms {
    LeaseTerms::for_ttl(Duration::from_secs(1))
}

async fn take(ledger: &Ledger, holder: Uuid, terms: LeaseTerms) -> HeldLease {
    tokio::time::timeout(
        Duration::from_secs(5),
        lease::wait_for_lease(ledger, holder, "host-a", terms, |_| {}),
    )
    .await
    .expect("the lease is free")
}

#[tokio::test]
async fn a_standby_takes_a_lease_no_one_renews_only_after_a_whole_lease_length() {
    let _serial = SERIAL.lock().await;
    let Some(ledger) = clean_ledger().await else {
        return;
    };
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let terms = quick_terms();
    take(&ledger, a, terms).await;

    let waited = Instant::now();
    let held = tokio::time::timeout(
        Duration::from_secs(5),
        lease::wait_for_lease(&ledger, b, "host-b", terms, |_| {}),
    )
    .await
    .expect("taken once no one renews");
    assert!(
        waited.elapsed() >= terms.ttl,
        "taken after {:?}, sooner than the lease's length",
        waited.elapsed()
    );
    assert_eq!(held.generation, 2);
    assert!(
        !ledger.renew_lease(a, terms.ttl).await.unwrap(),
        "a holder that stopped renewing cannot take it back by renewing"
    );
}

#[tokio::test]
async fn a_holder_keeps_its_lease_while_it_renews_and_hears_when_it_is_taken() {
    let _serial = SERIAL.lock().await;
    let Some(ledger) = clean_ledger().await else {
        return;
    };
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let terms = quick_terms();
    let held = take(&ledger, a, terms).await;
    let keeper = {
        let ledger = ledger.clone();
        tokio::spawn(async move {
            lease::keep_lease(&ledger, a, held, terms, &LoopBeat::default()).await
        })
    };

    // Three lease lengths: renewal holds it the whole time.
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(!keeper.is_finished(), "renewing, it keeps the lease");
    assert_eq!(
        ledger.lease_holder().await.unwrap().expect("held").holder,
        a
    );

    // Taken from it (as a partition that outlasted the lease would leave it).
    sqlx::query("UPDATE ledger.fleet_lease SET holder = $1, host = 'host-b'")
        .bind(b)
        .execute(ledger.pool())
        .await
        .unwrap();
    let lost = tokio::time::timeout(Duration::from_secs(2), keeper)
        .await
        .expect("heard within a renewal")
        .unwrap();
    assert_eq!(lost, LeaseLost::Taken);
}

#[tokio::test]
async fn a_ledger_clock_that_jumps_ahead_does_not_hand_a_renewed_lease_to_the_standby() {
    let _serial = SERIAL.lock().await;
    let Some(ledger) = clean_ledger().await else {
        return;
    };
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let terms = quick_terms();
    let held = take(&ledger, a, terms).await;
    let keeper = {
        let ledger = ledger.clone();
        tokio::spawn(async move {
            lease::keep_lease(&ledger, a, held, terms, &LoopBeat::default()).await
        })
    };
    // Between renewals the database's clock reads an hour ahead of the expiry
    // the last renewal wrote.
    let jumps = {
        let ledger = ledger.clone();
        tokio::spawn(async move {
            loop {
                sqlx::query("UPDATE ledger.fleet_lease SET expires_at = now() - interval '1 hour'")
                    .execute(ledger.pool())
                    .await
                    .unwrap();
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
    };
    let standby = tokio::time::timeout(
        Duration::from_secs(3),
        lease::wait_for_lease(&ledger, b, "host-b", terms, |_| {}),
    )
    .await;
    jumps.abort();
    assert!(
        standby.is_err(),
        "the holder renewed throughout, yet the standby took the lease"
    );
    assert!(!keeper.is_finished(), "and the holder still holds it");
    keeper.abort();
}

#[tokio::test]
async fn a_holder_whose_ledger_stops_answering_gives_up_before_the_lease_lapses() {
    let _serial = SERIAL.lock().await;
    let Some(shared) = clean_ledger().await else {
        return;
    };
    // The holder's own connections, closed below as a lost network would.
    let own = Ledger::connect(&database_url().unwrap()).await.unwrap();
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let terms = quick_terms();
    let held = take(&own, a, terms).await;
    let keeper = {
        let own = own.clone();
        tokio::spawn(
            async move { lease::keep_lease(&own, a, held, terms, &LoopBeat::default()).await },
        )
    };
    tokio::time::sleep(Duration::from_millis(500)).await;
    own.pool().close().await;
    let cut = Instant::now();

    let lost = tokio::time::timeout(Duration::from_secs(2), keeper)
        .await
        .expect("gives up within the guard")
        .unwrap();
    let gave_up = Instant::now();
    assert_eq!(lost, LeaseLost::Unconfirmed);

    // The standby takes it only after the holder has given up.
    tokio::time::timeout(
        Duration::from_secs(5),
        lease::wait_for_lease(&shared, b, "host-b", terms, |_| {}),
    )
    .await
    .expect("taken once no one renews");
    let taken = Instant::now();
    assert!(
        gave_up < taken,
        "the holder gave up {:?} after the cut, the standby took over {:?} after it",
        gave_up - cut,
        taken - cut
    );
}

/// Each run reads its lease length from its own environment, so a pair can disagree; the
/// standby must still not take over while the holder's longer guard runs.
#[tokio::test]
async fn a_standby_with_a_shorter_lease_waits_out_the_holders_length() {
    let _serial = SERIAL.lock().await;
    let Some(shared) = clean_ledger().await else {
        return;
    };
    let own = Ledger::connect(&database_url().unwrap()).await.unwrap();
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let long = LeaseTerms::for_ttl(Duration::from_secs(4));
    let short = LeaseTerms::for_ttl(Duration::from_secs(1));
    let held = take(&own, a, long).await;
    let keeper = {
        let own = own.clone();
        tokio::spawn(
            async move { lease::keep_lease(&own, a, held, long, &LoopBeat::default()).await },
        )
    };
    tokio::time::sleep(Duration::from_millis(500)).await;
    own.pool().close().await;

    tokio::time::timeout(
        Duration::from_secs(10),
        lease::wait_for_lease(&shared, b, "host-b", short, |_| {}),
    )
    .await
    .expect("taken once no one renews");
    assert!(
        keeper.is_finished(),
        "the standby took over while the holder still counted the lease as its own"
    );
}

#[tokio::test]
async fn a_holder_whose_fleet_loop_stops_beating_gives_the_lease_up() {
    let _serial = SERIAL.lock().await;
    let Some(ledger) = clean_ledger().await else {
        return;
    };
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let terms = quick_terms();
    let held = take(&ledger, a, terms).await;
    let beat = LoopBeat::default();
    let keeper = {
        let (ledger, beat) = (ledger.clone(), beat.clone());
        tokio::spawn(async move { lease::keep_lease(&ledger, a, held, terms, &beat).await })
    };

    // A loop that beats every 200 ms keeps the lease for three lease lengths.
    for _ in 0..15 {
        beat.beat(Duration::from_millis(200));
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(!keeper.is_finished(), "beating, it keeps the lease");

    // Then the loop hangs.
    let hung = Instant::now();
    let lost = tokio::time::timeout(Duration::from_secs(2), keeper)
        .await
        .expect("gives up within half a lease and a renewal")
        .unwrap();
    assert_eq!(lost, LeaseLost::LoopStalled);
    assert!(
        hung.elapsed() < terms.ttl,
        "gave up {:?} after the hang",
        hung.elapsed()
    );

    tokio::time::timeout(
        Duration::from_secs(5),
        lease::wait_for_lease(&ledger, b, "host-b", terms, |_| {}),
    )
    .await
    .expect("the standby takes the lease no one renews");
}

fn order(tag: &str) -> probe_host_interface::HostOrder {
    probe_host_interface::HostOrder::new(
        format!("t-fence-{tag}-{}", Uuid::new_v4()),
        "A",
        "B",
        "tote",
    )
}

#[tokio::test]
async fn a_fenced_ledger_writes_orders_and_withdrawals_only_under_its_runs_lease() {
    let _serial = SERIAL.lock().await;
    let Some(ledger) = clean_ledger().await else {
        return;
    };
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    assert_eq!(
        ledger
            .try_take_lease(a, "host-a", LONG, None)
            .await
            .unwrap(),
        Some(1)
    );
    let fenced = ledger.clone().fenced_by(a);

    let held = order("held");
    assert!(matches!(
        fenced
            .record_order(&held, "simulator", "order_simulator", None)
            .await
            .unwrap(),
        Admission::Recorded(_)
    ));
    assert_eq!(
        fenced
            .record_withdrawal("simulator", &held.external_id, "")
            .await
            .unwrap(),
        Withdrawal::Recorded
    );

    // Taken on the count `a` last wrote: what `a` would acknowledge is refused.
    let seen = renewals(&ledger).await;
    assert_eq!(
        ledger
            .try_take_lease(b, "host-b", LONG, Some(seen))
            .await
            .unwrap(),
        Some(2)
    );
    let late = order("late");
    let refused = fenced
        .record_order(&late, "simulator", "order_simulator", None)
        .await
        .unwrap_err();
    assert!(refused.to_string().contains(NOT_THE_HOLDER), "{refused}");
    let refused = fenced
        .record_withdrawal("simulator", &held.external_id, "")
        .await
        .unwrap_err();
    assert!(refused.to_string().contains(NOT_THE_HOLDER), "{refused}");
    let written: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ledger.orders WHERE external_id = $1")
            .bind(&late.external_id)
            .fetch_one(ledger.pool())
            .await
            .unwrap();
    assert_eq!(written, 0, "nothing of the refused order is written");

    // The new holder's own fence admits it; an unfenced ledger is not asked.
    let next = order("next");
    assert!(matches!(
        ledger
            .clone()
            .fenced_by(b)
            .record_order(&next, "simulator", "order_simulator", None)
            .await
            .unwrap(),
        Admission::Recorded(_)
    ));
    assert!(matches!(
        ledger
            .record_order(&late, "simulator", "order_simulator", None)
            .await
            .unwrap(),
        Admission::Recorded(_)
    ));
}

/// The rest a restart goes by: the settings, the holds a boot puts on orders, and which
/// reports the upstream is still owed.
#[tokio::test]
async fn a_run_that_lost_the_lease_changes_nothing_a_restart_reads() {
    const KEY: &str = "t-fence";
    const SEED: &str = "t-fence-seed";
    let _serial = SERIAL.lock().await;
    let Some(ledger) = clean_ledger().await else {
        return;
    };
    let clear = async || {
        for statement in [
            "DELETE FROM ledger.fleet_settings WHERE key LIKE 't-fence%'",
            "DELETE FROM ledger.orders WHERE external_id LIKE 't-fence-restart-%'",
        ] {
            sqlx::query(statement).execute(ledger.pool()).await.unwrap();
        }
    };
    clear().await;
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    ledger
        .try_take_lease(a, "host-a", LONG, None)
        .await
        .unwrap();
    let fenced = ledger.clone().fenced_by(a);
    let held = order("restart");
    let Admission::Recorded(order_id) = fenced
        .record_order(&held, "simulator", "order_simulator", None)
        .await
        .unwrap()
    else {
        panic!("a new order")
    };
    let row = |record: &str| probe_fleet_server::fleet_core::OrderLedgerRow {
        order_id,
        external_id: held.external_id.clone(),
        source: probe_fleet_server::order::OrderSource::OrderSimulator,
        state: probe_fleet_server::order::OrderState::Processing,
        cancel_kind: None,
        record: serde_json::json!(record),
        missions: serde_json::json!([]),
        bindings: serde_json::json!({}),
        moves: Vec::new(),
    };
    fleet_settings::save(&fenced, KEY, &1).await.unwrap();
    fenced.save_snapshots(&[row("held")]).await.unwrap();
    // Its last report, which the upstream was not sent yet.
    let report = OrderStatusReport::new(&held.external_id, order_id, HostOrderState::Completed, 1);
    sqlx::query("INSERT INTO ledger.order_events (order_id, kind, body) VALUES ($1, $2, $3)")
        .bind(order_id)
        .bind(probe_fleet_server::ledger::EVENT_ORDER_STATUS)
        .bind(serde_json::to_value(&report).unwrap())
        .execute(ledger.pool())
        .await
        .unwrap();
    let owed = async || -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM ledger.order_events \
              WHERE order_id = $1 AND upstream_sent_at IS NULL",
        )
        .bind(order_id)
        .fetch_one(ledger.pool())
        .await
        .unwrap()
    };

    let seen = renewals(&ledger).await;
    ledger
        .try_take_lease(b, "host-b", LONG, Some(seen))
        .await
        .unwrap();
    let refused = [
        fleet_settings::save(&fenced, KEY, &2).await,
        fleet_settings::save_if_absent(&fenced, SEED, &2)
            .await
            .map(drop),
        fenced.save_snapshots(&[row("stale")]).await,
    ];
    for refused in refused {
        let refused = refused.expect_err("written under another's lease");
        assert!(refused.to_string().contains(NOT_THE_HOLDER), "{refused}");
    }
    let mut host = QueuedHost::new("order-sim", HostSystem::Simulator);
    ledger_restore::announce(&fenced, &mut host).await.unwrap();

    let saved: Option<i32> = fleet_settings::load(&ledger, KEY).await.unwrap();
    assert_eq!(saved, Some(1));
    let seeded: Option<i32> = fleet_settings::load(&ledger, SEED).await.unwrap();
    assert_eq!(seeded, None);
    let record: serde_json::Value =
        sqlx::query_scalar("SELECT record FROM ledger.orders WHERE order_id = $1")
            .bind(order_id)
            .fetch_one(ledger.pool())
            .await
            .unwrap();
    assert_eq!(record, serde_json::json!("held"));
    assert_eq!(owed().await, 1, "the new holder still sends it");

    let holder = ledger.clone().fenced_by(b);
    fleet_settings::save(&holder, KEY, &3).await.unwrap();
    ledger_restore::announce(&holder, &mut host).await.unwrap();
    assert_eq!(owed().await, 0);
    clear().await;
}

#[tokio::test]
async fn taking_the_lease_waits_for_a_fenced_write_under_way() {
    let _serial = SERIAL.lock().await;
    let Some(ledger) = clean_ledger().await else {
        return;
    };
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    ledger
        .try_take_lease(a, "host-a", LONG, None)
        .await
        .unwrap();
    let seen = renewals(&ledger).await;

    // The fence's hold on the row, as a write of `a` takes it.
    let mut write = ledger.pool().begin().await.unwrap();
    sqlx::query("SELECT 1 FROM ledger.fleet_lease WHERE id = 1 AND holder = $1 FOR SHARE")
        .bind(a)
        .fetch_one(&mut *write)
        .await
        .unwrap();
    let take = {
        let ledger = ledger.clone();
        tokio::spawn(async move { ledger.try_take_lease(b, "host-b", LONG, Some(seen)).await })
    };
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!take.is_finished(), "the new holder waits for the write");
    write.commit().await.unwrap();
    let taken = tokio::time::timeout(Duration::from_secs(5), take)
        .await
        .expect("taken once the write commits")
        .unwrap()
        .unwrap();
    assert_eq!(taken, Some(2));
}

/// A ledger with a lease held by the run it returns, and that run's fenced one.
async fn held_ledger() -> Option<(Ledger, Ledger, Uuid)> {
    let ledger = clean_ledger().await?;
    let a = Uuid::new_v4();
    ledger
        .try_take_lease(a, "host-a", LONG, None)
        .await
        .unwrap();
    let fenced = ledger.clone().with_retention_days(1).fenced_by(a);
    Some((ledger, fenced, a))
}

/// Another run takes the lease from the one that holds it. Returns that run.
async fn taken_over(ledger: &Ledger) -> Uuid {
    let (b, seen) = (Uuid::new_v4(), renewals(ledger).await);
    let taken = ledger.try_take_lease(b, "host-b", LONG, Some(seen)).await;
    assert_eq!(taken.unwrap(), Some(2));
    b
}

fn assert_refused(what: &str, answer: Result<(), sqlx::Error>) {
    let refused = answer.expect_err(what).to_string();
    assert!(refused.contains(NOT_THE_HOLDER), "{what}: {refused}");
}

async fn count(ledger: &Ledger, statement: &str, id: Uuid) -> i64 {
    sqlx::query_scalar(statement)
        .bind(id)
        .fetch_one(ledger.pool())
        .await
        .unwrap()
}

async fn run_for(ledger: &Ledger, statement: &str, id: Uuid) {
    sqlx::query(statement)
        .bind(id)
        .execute(ledger.pool())
        .await
        .unwrap();
}

/// What a sweep deletes is gone for good, by a retention period the new holder may have
/// raised since.
#[tokio::test]
async fn a_run_that_lost_the_lease_deletes_nothing_past_its_keep() {
    let _serial = SERIAL.lock().await;
    let Some((ledger, fenced, _)) = held_ledger().await else {
        return;
    };
    let admission = fenced
        .record_order(&order("swept"), "simulator", "order_simulator", None)
        .await
        .unwrap();
    let Admission::Recorded(id) = admission else {
        panic!("a new order")
    };
    for statement in [
        "UPDATE ledger.orders SET state = 'completed', finished_at = now() - interval '2 days' \
          WHERE order_id = $1",
        "INSERT INTO ledger.payload_moves \
             (id, payload_id, kind, place_kind, order_id, at, counts, recorded_at) \
         VALUES ($1, 'C-1', 'put_down', 'port', $1, now(), true, now() - interval '2 days')",
        "INSERT INTO ledger.link_drops \
             (robot_id, started_at, duration_ms, from_x, from_y, to_x, to_y) \
         VALUES ($1, now() - interval '2 days', 1, 0, 0, 0, 0)",
    ] {
        run_for(&ledger, statement, id).await;
    }

    taken_over(&ledger).await;
    let orders = fenced.prune_finished(1_000).await;
    assert_refused("orders", orders.map(drop));
    let lines = fenced.prune_payload_moves().await;
    assert_refused("lines", lines.map(drop));
    let signal = fenced.prune_signal(1).await;
    assert_refused("the signal map", signal.map(drop));

    for (table, key) in [
        ("orders", "order_id"),
        ("payload_moves", "id"),
        ("link_drops", "robot_id"),
    ] {
        let held = format!("SELECT count(*) FROM ledger.{table} WHERE {key} = $1");
        assert_eq!(count(&ledger, &held, id).await, 1, "{table}");
        let clear = format!("DELETE FROM ledger.{table} WHERE {key} = $1");
        run_for(&ledger, &clear, id).await;
    }
}

/// What a run notes of itself tells the next boot who ran last, and how that ended.
#[tokio::test]
async fn a_run_that_lost_the_lease_notes_no_run() {
    let _serial = SERIAL.lock().await;
    let Some((ledger, fenced, a)) = held_ledger().await else {
        return;
    };
    fenced.begin_run(a, "host-a", "0.0.0").await.unwrap();
    assert!(fenced.beat(a).await.unwrap(), "the holder notes itself");

    taken_over(&ledger).await;
    let late = Uuid::new_v4();
    let note = probe_fleet_server::ledger::ServiceNote {
        serving_solution: Some("sol-1".to_owned()),
        stop_state: None,
        world_hash: None,
        applied_policy: None,
    };
    let begun = fenced.begin_run(late, "host-a", "0.0.0").await;
    assert_refused("a run", begun.map(drop));
    let noted = fenced.note_service(a, &note).await;
    assert_refused("a service", noted.map(drop));
    assert_refused("a clean end", fenced.end_run(a).await);
    assert!(!fenced.beat(a).await.unwrap(), "nor is it noted alive");

    let begun = "SELECT count(*) FROM ledger.fleet_runs WHERE epoch = $1";
    assert_eq!(count(&ledger, begun, late).await, 0);
    let as_it_was = "SELECT count(*) FROM ledger.fleet_runs WHERE epoch = $1 AND NOT clean \
                        AND stopped_at IS NULL AND serving_solution IS NULL";
    assert_eq!(count(&ledger, as_it_was, a).await, 1);
    run_for(&ledger, "DELETE FROM ledger.fleet_runs WHERE epoch = $1", a).await;
}

/// Each fleet of a pair may copy to a stream of its own: a row marked as copied by the one
/// that lost the lease would never reach those who follow the other.
#[tokio::test]
async fn a_run_that_lost_the_lease_copies_no_event_to_its_stream() {
    let _serial = SERIAL.lock().await;
    let Some(ledger) = clean_ledger().await else {
        return;
    };
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    ledger
        .try_take_lease(a, "host-a", LONG, None)
        .await
        .unwrap();
    let fenced = ledger.clone().fenced_by(a);
    let stream = std::sync::Arc::new(probe_event_stream::MemoryStream::default());
    let copied = |id: Uuid| {
        let id = id.to_string();
        stream.snapshot().iter().any(|e| e.payload.contains(&id))
    };
    let taken_in = async |ledger: &Ledger, tag: &str| {
        let admission = ledger
            .record_order(&order(tag), "simulator", "order_simulator", None)
            .await
            .unwrap();
        let Admission::Recorded(id) = admission else {
            panic!("a new order")
        };
        id
    };
    let _lag = probe_fleet_server::ledger_stream::spawn(
        tokio::sync::watch::channel(Some(fenced.clone())).1,
        stream.clone(),
        LONG,
    );
    // Another suite's relay may take the row first, so more than one is tried.
    let until_copied = async {
        loop {
            let taken = taken_in(&fenced, "copied").await;
            tokio::time::sleep(Duration::from_secs(1)).await;
            if copied(taken) {
                break;
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(20), until_copied)
        .await
        .expect("the holder copies");

    let seen = renewals(&ledger).await;
    ledger
        .try_take_lease(b, "host-b", LONG, Some(seen))
        .await
        .unwrap();
    // A round that read its rows before the lease went may still publish them.
    tokio::time::sleep(probe_fleet_server::ledger_stream::POLL * 2).await;
    let later = taken_in(&ledger.clone().fenced_by(b), "later").await;
    tokio::time::sleep(probe_fleet_server::ledger_stream::POLL * 5).await;
    assert!(!copied(later), "copied under another's lease");
}

/// A withdrawal, or an order sent again, waits for the batch that has its row. The lease's
/// renewal is not to wait with it: the lease would run out for that.
#[tokio::test]
async fn a_write_that_waits_for_a_row_does_not_hold_the_lease_up() {
    let _serial = SERIAL.lock().await;
    let Some(ledger) = clean_ledger().await else {
        return;
    };
    let a = Uuid::new_v4();
    ledger
        .try_take_lease(a, "host-a", LONG, None)
        .await
        .unwrap();
    let fenced = ledger.clone().fenced_by(a);
    let held = order("busy");
    fenced
        .record_order(&held, "simulator", "order_simulator", None)
        .await
        .unwrap();
    let mut batch = ledger.pool().begin().await.unwrap();
    sqlx::query("DELETE FROM ledger.orders WHERE external_id = $1")
        .bind(&held.external_id)
        .execute(&mut *batch)
        .await
        .unwrap();
    let withdrawn = {
        let (fenced, id) = (fenced.clone(), held.external_id.clone());
        tokio::spawn(async move { fenced.record_withdrawal("simulator", &id, "").await })
    };
    let sent_again = {
        let (fenced, held) = (fenced.clone(), held.clone());
        tokio::spawn(async move {
            fenced
                .record_order(&held, "simulator", "order_simulator", None)
                .await
        })
    };
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!withdrawn.is_finished() && !sent_again.is_finished());
    let renewed = tokio::time::timeout(Duration::from_secs(2), ledger.renew_lease(a, LONG)).await;
    batch.rollback().await.unwrap();
    assert!(
        renewed.expect("the lease is renewed meanwhile").unwrap(),
        "still a's"
    );
    assert_eq!(withdrawn.await.unwrap().unwrap(), Withdrawal::Recorded);
    assert!(matches!(
        sent_again.await.unwrap().unwrap(),
        Admission::Resubmitted { .. }
    ));
}

/// An order sent again that waited for its row while the lease went to another run is that
/// run's to answer: taken for one held here, it would be run by both.
#[tokio::test]
async fn an_order_sent_again_is_not_answered_once_the_lease_is_anothers() {
    let _serial = SERIAL.lock().await;
    let Some(ledger) = clean_ledger().await else {
        return;
    };
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let taken = ledger.try_take_lease(a, "host-a", LONG, None).await;
    assert!(taken.unwrap().is_some());
    let fenced = ledger.clone().fenced_by(a);
    let held = order("busy");
    let first = fenced.record_order(&held, "simulator", "order_simulator", None);
    first.await.unwrap();
    let mut other = held.clone();
    other.payload_id = Some("P-2".to_owned());

    let mut batch = ledger.pool().begin().await.unwrap();
    sqlx::query("DELETE FROM ledger.orders WHERE external_id = $1")
        .bind(&held.external_id)
        .execute(&mut *batch)
        .await
        .unwrap();
    let sent_again = [held, other].map(|order| {
        let fenced = fenced.clone();
        tokio::spawn(async move {
            let again = fenced.record_order(&order, "simulator", "order_simulator", None);
            again.await
        })
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(sent_again.iter().all(|again| !again.is_finished()));
    let seen = renewals(&ledger).await;
    let taken = ledger.try_take_lease(b, "host-b", LONG, Some(seen)).await;
    assert!(taken.unwrap().is_some());
    batch.rollback().await.unwrap();
    for again in sent_again {
        let answer = again.await.unwrap();
        let refused = answer.expect_err("the lease is another's");
        assert!(
            probe_fleet_server::ledger::not_the_holder(&refused),
            "{refused}"
        );
    }
}

/// A standby whose ledger takes no write cannot take a lease that lapsed: it says so
/// once, and again that it stands by once the lease is renewed after all.
#[tokio::test]
async fn a_standby_on_a_ledger_that_takes_no_write_says_it_cannot_take_over() {
    let _serial = SERIAL.lock().await;
    let Some(ledger) = clean_ledger().await else {
        return;
    };
    let url = database_url().expect("url");
    let sep = if url.contains('?') { '&' } else { '?' };
    let read_only = Ledger::reach(&format!(
        "{url}{sep}options=-c%20default_transaction_read_only%3Don"
    ))
    .await
    .expect("read-only connection");
    let active = Uuid::new_v4();
    let terms = quick_terms();
    take(&ledger, active, terms).await;

    let (said, mut heard) = tokio::sync::mpsc::unbounded_channel();
    let standby = tokio::spawn(async move {
        lease::wait_for_lease(&read_only, Uuid::new_v4(), "host-b", terms, |event| {
            let word = match event {
                lease::StandbyEvent::LedgerReadOnly => "cannot",
                lease::StandbyEvent::Compat(_) => "stands by",
                _ => return,
            };
            let _ = said.send(word);
        })
        .await
    });
    let mut next = async || {
        tokio::time::timeout(Duration::from_secs(5), heard.recv())
            .await
            .expect("an event in time")
            .expect("the standby waits")
    };
    assert_eq!(next().await, "stands by");
    assert_eq!(next().await, "cannot");
    assert!(ledger.renew_lease(active, terms.ttl).await.unwrap());
    assert_eq!(next().await, "stands by");
    standby.abort();
}

/// A fleet is told of another run that is alive on its ledger, and that it is gone; a run
/// that ended before it is none.
#[tokio::test]
async fn a_second_run_alive_on_the_ledger_is_raised_and_cleared() {
    use probe_fleet_server::other_run;
    use probe_fleet_server::serve::ServerCommand;

    let _serial = SERIAL.lock().await;
    let Some(ledger) = clean_ledger().await else {
        return;
    };
    let (ended, mine, other) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    ledger.begin_run(ended, "host-a", "0").await.unwrap();
    ledger.begin_run(mine, "host-a", "0").await.unwrap();
    let (commands, mut told) = tokio::sync::mpsc::channel(8);
    let every = Duration::from_millis(100);
    other_run::spawn(
        tokio::sync::watch::channel(Some(ledger.clone())).1,
        mine,
        "host-a".to_owned(),
        every,
        commands,
    );
    assert!(
        tokio::time::timeout(every * 10, told.recv()).await.is_err(),
        "nobody else runs"
    );

    ledger.begin_run(other, "host-b", "0").await.unwrap();
    let beats = {
        let ledger = ledger.clone();
        tokio::spawn(async move {
            loop {
                ledger.beat(other).await.unwrap();
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
    };
    let mut next = async || match tokio::time::timeout(LONG, told.recv()).await {
        Ok(Some(ServerCommand::FleetCondition { code, text })) => (code, text),
        _ => panic!("no condition was told"),
    };
    let (code, text) = next().await;
    assert_eq!(code, other_run::LEDGER_SHARED_CODE);
    let (_, params) = text.expect("raised");
    assert_eq!(params.get("other_host").map(String::as_str), Some("host-b"));

    beats.abort();
    let (code, text) = next().await;
    assert_eq!((code, text), (other_run::LEDGER_SHARED_CODE, None));
}
