//! Rejoins a host agent records in the ledger become alarms of the active fleet,
//! once each, against a real ledger: a row is marked only after the fleet loop
//! raised its alarm, so a second pass raises nothing again and a loop that ended
//! first leaves the row to the next pass. The promotion record the other host's
//! agent rewinds against is written once per timeline. See ADR-081 D9.
//!
//! Gated like `ledger_schema.rs`: `TEST_FLEET_DATABASE_URL` (a `_test` database)
//! or skip, and `PROBE_REQUIRE_DB` turns a skip into a failure.

#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::time::Duration;

use probe_fleet_server::ledger::Ledger;
use probe_fleet_server::replication::{self, DB_REJOINED_CODE};
use probe_fleet_server::serve::ServerCommand;
use tokio::sync::mpsc;
use uuid::Uuid;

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
    assert!(url.split('?').next().unwrap_or_default().ends_with("_test"));
    Some(url)
}

#[tokio::test]
async fn each_recorded_rejoin_raises_one_alarm() {
    let Some(url) = database_url() else {
        return;
    };
    let ledger = Ledger::connect(&url).await.expect("ledger");
    // Rows other runs left behind are alarmed first, so only this run's remain.
    for old in replication::unalarmed_rejoins(&ledger).await.unwrap() {
        replication::mark_alarmed(&ledger, old.id).await.unwrap();
    }
    let host = format!("rejoin-{}", Uuid::new_v4());
    sqlx::query(
        "INSERT INTO ledger.db_rejoins (host, how, timeline_from, timeline_to, diverged_lsn,
                                        old_end_lsn, discarded_bytes)
         VALUES ($1, 'rewind', 1, 2, '0/3000060', '0/3000160', 256)",
    )
    .bind(&host)
    .execute(ledger.pool())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ledger.db_rejoins (host, how, detail)
         VALUES ($1, 'failed', 'pg_rewind: no common checkpoint')",
    )
    .bind(&host)
    .execute(ledger.pool())
    .await
    .unwrap();

    let unalarmed = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM ledger.db_rejoins WHERE host = $1 AND alarmed_at IS NULL",
        )
        .bind(&host)
        .fetch_one(ledger.pool())
        .await
        .unwrap()
    };

    let (tx, mut rx) = mpsc::channel(8);
    replication::spawn_rejoin_alarms(ledger.clone(), tx, Duration::from_millis(100));
    let mut raised = Vec::new();
    let mut dropped_once = false;
    while raised.len() < 2 {
        let command = tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .expect("an alarm within the period")
            .expect("the task runs");
        let ServerCommand::FleetAlarm {
            alarm: (code, _, params),
            raised: ack,
        } = command
        else {
            continue;
        };
        assert_eq!(code, DB_REJOINED_CODE);
        let ack = ack.expect("a rejoin alarm asks to hear it was raised");
        if params["host"] != host {
            let _ = ack.send(());
            continue;
        }
        // Handed over but not raised yet: the row is not marked.
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(unalarmed().await, 2 - i64::try_from(raised.len()).unwrap());
        if !dropped_once {
            // The loop ended before raising it: the row stays for the next
            // active fleet's pass.
            dropped_once = true;
            drop(ack);
            let (next, next_rx) = mpsc::channel(8);
            replication::spawn_rejoin_alarms(ledger.clone(), next, Duration::from_millis(100));
            rx = next_rx;
            continue;
        }
        let _ = ack.send(());
        raised.push(params);
    }
    assert_eq!(raised[0]["how"], "rewind");
    assert_eq!(raised[0]["bytes"], "256");
    assert!(!raised[0].contains_key("variant"));
    assert_eq!(raised[1]["variant"], "failed");
    assert_eq!(raised[1]["detail"], "pg_rewind: no common checkpoint");

    // Marked once raised: the next passes raise nothing again.
    assert!(
        tokio::time::timeout(Duration::from_millis(500), rx.recv())
            .await
            .is_err(),
        "a rejoin is alarmed once"
    );
    assert_eq!(unalarmed().await, 0);
}

#[tokio::test]
async fn a_promotion_is_recorded_once_per_timeline() {
    let Some(url) = database_url() else {
        return;
    };
    let ledger = Ledger::connect(&url).await.expect("ledger");
    assert!(
        ledger
            .record_promotion("promoted-a", Uuid::new_v4(), 7)
            .await
            .unwrap()
    );
    let row = || async {
        sqlx::query_as::<_, (String, Uuid, i64)>(
            "SELECT host, epoch, generation FROM ledger.db_promotions
              WHERE timeline = ('x' || substr(pg_walfile_name(pg_current_wal_lsn()), 1, 8))::bit(32)::bigint",
        )
        .fetch_one(ledger.pool())
        .await
        .expect("this timeline is recorded")
    };
    let first = row().await;
    assert!(
        ledger
            .record_promotion("promoted-b", Uuid::new_v4(), 8)
            .await
            .unwrap()
    );
    assert_eq!(row().await, first, "the first record of a timeline stays");
}
