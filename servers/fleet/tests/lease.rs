//! The active lease of a redundant pair against a real ledger (TASK-193 R7):
//! two runs on one ledger never both hold it.
//!
//! Gated like `ledger_schema.rs`: `TEST_FLEET_DATABASE_URL` (a `_test`
//! database) or skip, and `PROBE_REQUIRE_DB` turns a skip into a failure. The
//! lease is one row, so the tests here run one at a time and start by clearing it.

#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::time::Duration;

use probe_fleet_server::lease::{self, HeldLease, LeaseLost, LeaseTerms};
use probe_fleet_server::ledger::Ledger;
use tokio::sync::Mutex;
use tokio::time::Instant;
use uuid::Uuid;

static SERIAL: Mutex<()> = Mutex::const_new(());

fn database_url() -> Option<String> {
    let Ok(url) = std::env::var("TEST_FLEET_DATABASE_URL") else {
        assert!(
            std::env::var("PROBE_REQUIRE_DB").is_err(),
            "PROBE_REQUIRE_DB is set but TEST_FLEET_DATABASE_URL is not — this test would \
             have skipped and reported green"
        );
        eprintln!("skipping: TEST_FLEET_DATABASE_URL is not set");
        return None;
    };
    let database = url
        .rsplit('/')
        .next()
        .and_then(|tail| tail.split('?').next())
        .unwrap_or_default();
    assert!(
        database.ends_with("_test"),
        "TEST_FLEET_DATABASE_URL names `{database}`; the suite writes for real, so it must \
         end in `_test`"
    );
    Some(url)
}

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

#[tokio::test]
async fn one_run_holds_the_lease_until_it_lapses_or_is_released() {
    let _serial = SERIAL.lock().await;
    let Some(ledger) = clean_ledger().await else {
        return;
    };
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());

    assert_eq!(ledger.lease_holder().await.unwrap(), None);
    assert_eq!(
        ledger.try_acquire_lease(a, "host-a", LONG).await.unwrap(),
        Some(1)
    );
    assert_eq!(
        ledger.try_acquire_lease(b, "host-b", LONG).await.unwrap(),
        None,
        "held by a"
    );
    assert!(ledger.renew_lease(a, LONG).await.unwrap());
    assert!(!ledger.renew_lease(b, LONG).await.unwrap(), "not b's");
    assert_eq!(
        ledger.try_acquire_lease(a, "host-a", LONG).await.unwrap(),
        Some(1),
        "the holder asking again keeps its generation"
    );

    ledger.release_lease(b).await.unwrap();
    assert_eq!(
        ledger.try_acquire_lease(b, "host-b", LONG).await.unwrap(),
        None,
        "b cannot release a's lease"
    );

    ledger.release_lease(a).await.unwrap();
    assert_eq!(
        ledger.try_acquire_lease(b, "host-b", LONG).await.unwrap(),
        Some(2),
        "released, it passes at once"
    );
    let holder = ledger.lease_holder().await.unwrap().expect("held");
    assert_eq!(
        (
            holder.holder,
            holder.host.as_str(),
            holder.generation,
            holder.expired
        ),
        (b, "host-b", 2, false)
    );
    assert!(!ledger.renew_lease(a, LONG).await.unwrap(), "a let it go");
}

#[tokio::test]
async fn a_lapsed_lease_passes_on_and_is_never_renewed_back() {
    let _serial = SERIAL.lock().await;
    let Some(ledger) = clean_ledger().await else {
        return;
    };
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let short = Duration::from_millis(300);

    assert_eq!(
        ledger.try_acquire_lease(a, "host-a", short).await.unwrap(),
        Some(1)
    );
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(
        ledger.lease_holder().await.unwrap().expect("row").expired,
        "lapsed by the database's clock"
    );
    assert!(
        !ledger.renew_lease(a, LONG).await.unwrap(),
        "a holder that let its lease lapse cannot take it back by renewing"
    );
    assert_eq!(
        ledger.try_acquire_lease(b, "host-b", LONG).await.unwrap(),
        Some(2)
    );
    assert_eq!(
        ledger.try_acquire_lease(a, "host-a", LONG).await.unwrap(),
        None,
        "and a waits now"
    );
}

#[tokio::test]
async fn of_runs_asking_at_once_exactly_one_takes_the_lease() {
    let _serial = SERIAL.lock().await;
    let Some(ledger) = clean_ledger().await else {
        return;
    };
    for round in 0..10 {
        sqlx::query("UPDATE ledger.fleet_lease SET expires_at = now()")
            .execute(ledger.pool())
            .await
            .unwrap();
        let asks: Vec<_> = (0..4)
            .map(|i| {
                let ledger = ledger.clone();
                tokio::spawn(async move {
                    ledger
                        .try_acquire_lease(Uuid::new_v4(), &format!("host-{i}"), LONG)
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
        tokio::spawn(async move { lease::keep_lease(&ledger, a, held, terms).await })
    };

    // Three lease lengths: renewal holds it the whole time.
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(!keeper.is_finished(), "renewing, it keeps the lease");
    assert_eq!(
        ledger.try_acquire_lease(b, "host-b", LONG).await.unwrap(),
        None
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
        tokio::spawn(async move { lease::keep_lease(&own, a, held, terms).await })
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
    let taken = loop {
        if shared
            .try_acquire_lease(b, "host-b", LONG)
            .await
            .unwrap()
            .is_some()
        {
            break Instant::now();
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert!(
        gave_up < taken,
        "the holder gave up {:?} after the cut, the standby took over {:?} after it",
        gave_up - cut,
        taken - cut
    );
}
