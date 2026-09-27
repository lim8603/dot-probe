//! Two fleets of different versions on one ledger (TASK-193 §18 · ADR-077
//! Amendment 1): the ledger stays readable one version back, and a fleet that
//! cannot read it says so instead of taking over.
//!
//! Each test gets a database of its own beside `TEST_FLEET_DATABASE_URL`, so a
//! ledger made newer or unreadable here never reaches the shared suites.

#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use probe_fleet_server::ledger::Ledger;
use sqlx::postgres::PgConnectOptions;
use sqlx::{ConnectOptions as _, Connection as _};
use std::str::FromStr as _;
use uuid::Uuid;

/// A fresh database next to the test database, dropped when the test ends.
struct Scratch {
    url: String,
    name: String,
    admin: PgConnectOptions,
}

impl Scratch {
    async fn new() -> Option<Self> {
        let Ok(url) = std::env::var("TEST_FLEET_DATABASE_URL") else {
            assert!(
                std::env::var("PROBE_REQUIRE_DB").is_err(),
                "PROBE_REQUIRE_DB is set but TEST_FLEET_DATABASE_URL is not — this test would \
                 have skipped and reported green"
            );
            eprintln!("skipping: TEST_FLEET_DATABASE_URL is not set");
            return None;
        };
        let admin = PgConnectOptions::from_str(&url).unwrap();
        let name = format!("probe_fleet_versions_{}_test", Uuid::new_v4().simple());
        let mut conn = admin.connect().await.unwrap();
        sqlx::query(&format!("CREATE DATABASE {name}"))
            .execute(&mut conn)
            .await
            .unwrap();
        conn.close().await.unwrap();
        let (base, _) = url.rsplit_once('/').unwrap();
        Some(Self {
            url: format!("{base}/{name}"),
            name,
            admin,
        })
    }

    async fn drop_now(self) {
        let mut conn = self.admin.connect().await.unwrap();
        let _ = sqlx::query(&format!(
            "DROP DATABASE IF EXISTS {} WITH (FORCE)",
            self.name
        ))
        .execute(&mut conn)
        .await;
    }
}

#[tokio::test]
async fn a_fleet_runs_on_a_ledger_a_newer_version_migrated() {
    let Some(scratch) = Scratch::new().await else {
        return;
    };
    let ledger = Ledger::connect(&scratch.url).await.unwrap();
    // A newer fleet applied a migration this build does not have.
    sqlx::query(
        "INSERT INTO _sqlx_migrations \
             (version, description, success, checksum, execution_time) \
         VALUES (99999, 'from a newer fleet', true, '\\x00', 0)",
    )
    .execute(ledger.pool())
    .await
    .unwrap();
    ledger.pool().close().await;

    let again = Ledger::connect(&scratch.url).await;
    scratch.drop_now().await;
    assert!(
        again.is_ok(),
        "an older fleet must still reach a ledger one version ahead: {:?}",
        again.err()
    );
}

/// Terms short enough for a test: the lease lasts one second.
fn quick_terms() -> probe_fleet_server::lease::LeaseTerms {
    probe_fleet_server::lease::LeaseTerms::for_ttl(std::time::Duration::from_secs(1))
}

#[tokio::test]
async fn a_standby_too_old_for_the_ledger_says_so_and_never_takes_over() {
    use probe_fleet_server::lease::{self, StandbyEvent};
    use probe_fleet_server::ledger::Compat;

    let Some(scratch) = Scratch::new().await else {
        return;
    };
    let ledger = Ledger::connect(&scratch.url).await.unwrap();
    // A newer fleet wrote what this build cannot read.
    sqlx::query("UPDATE ledger.compat SET min_reader = 999999")
        .execute(ledger.pool())
        .await
        .unwrap();

    let mut heard = Vec::new();
    let waited = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        lease::wait_for_lease(&ledger, Uuid::new_v4(), "old", quick_terms(), |event| {
            if let StandbyEvent::Compat(compat) = event {
                heard.push(compat);
            }
        }),
    )
    .await;
    let reads = probe_fleet_server::ledger::reads_up_to();
    let taken_while_too_old = waited.is_ok();
    let holder = ledger.lease_holder().await.unwrap();

    // Readable again (the ledger went back, or this build was updated): it takes over.
    sqlx::query("UPDATE ledger.compat SET min_reader = 1")
        .execute(ledger.pool())
        .await
        .unwrap();
    let taken = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        lease::wait_for_lease(&ledger, Uuid::new_v4(), "old", quick_terms(), |_| {}),
    )
    .await;
    ledger.pool().close().await;
    scratch.drop_now().await;

    assert!(
        !taken_while_too_old,
        "a standby that cannot read the ledger took the lease"
    );
    assert_eq!(holder, None, "nothing was written");
    assert_eq!(
        heard,
        [Compat::TooOld {
            needs: 999_999,
            reads
        }],
        "said once"
    );
    assert!(taken.is_ok(), "readable, it takes the free lease");
}

#[tokio::test]
async fn reaching_a_ledger_does_not_migrate_it() {
    let Some(scratch) = Scratch::new().await else {
        return;
    };
    let reached = Ledger::reach(&scratch.url).await.unwrap();
    let blank = reached.is_blank().await.unwrap();
    reached.migrate().await.unwrap();
    let migrated = !reached.is_blank().await.unwrap();
    reached.pool().close().await;
    scratch.drop_now().await;
    assert!(blank, "reaching leaves a new ledger as it was");
    assert!(migrated);
}
