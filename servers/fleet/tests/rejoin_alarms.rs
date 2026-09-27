//! Rejoins a host agent records in the ledger become alarms of the active fleet,
//! once each, against a real ledger: a row is marked only after its alarm went
//! out, so a second pass raises nothing again. See ADR-081 D9.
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

    let (tx, mut rx) = mpsc::channel(8);
    replication::spawn_rejoin_alarms(ledger.clone(), tx, Duration::from_millis(100));
    let mut raised = Vec::new();
    while raised.len() < 2 {
        let command = tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .expect("an alarm within the period")
            .expect("the task runs");
        if let ServerCommand::FleetAlarm((code, _, params)) = command {
            assert_eq!(code, DB_REJOINED_CODE);
            if params["host"] == host {
                raised.push(params);
            }
        }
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
    let left: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ledger.db_rejoins WHERE host = $1 AND alarmed_at IS NULL",
    )
    .bind(&host)
    .fetch_one(ledger.pool())
    .await
    .unwrap();
    assert_eq!(left, 0);
}
